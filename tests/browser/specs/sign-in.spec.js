// Signing in, with a real server.
const { execFileSync } = require('child_process');
const path = require('path');
const { test } = require('../bench');
const { expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const PASSWORD = 'correct horse';
const form = (page) => page.locator('.sign-in form');
const chip = (page) => page.locator('.link-chip');

/** Runs `firstbeep user` on the users file of the bench. */
function user(bench, words, password = '') {
  const program = path.join(process.env.FIRSTBEEP_PROGRAMS, 'firstbeep');
  const file = ['--users', path.join(bench.folder, 'users.kdl')];
  return execFileSync(program, ['user', ...words, ...file], { input: `${password}\n`, encoding: 'utf8' });
}

const add = (bench, name, role) => user(bench, ['add', name, '--role', role], PASSWORD);

/** A browser of its own, so that cookies are not shared. */
async function visit(browser, bench, options = {}) {
  const context = await browser.newContext({ baseURL: bench.address, ...options });
  return context.newPage();
}

async function signIn(page, name, password = PASSWORD) {
  await page.getByLabel('Name').fill(name);
  await page.getByLabel('Password').fill(password);
  await page.keyboard.press('Enter');
}

/** Opens an address and signs in on the way. */
async function enter(page, name, address = '/') {
  await page.goto(address);
  await signIn(page, name);
  await page.waitForSelector('.page');
  await page.waitForSelector('#boot', { state: 'detached' });
}

test('asks who it is, says what is wrong, and goes on where one wanted to go', async ({ browser, bench }) => {
  add(bench, 'otto', 'operator');
  const page = await visit(browser, bench, { viewport: PHONE });
  await page.goto('/commands');
  await expect(form(page)).toBeVisible();
  await expect(page.locator('.app')).toHaveCount(0);
  await expect(page.getByLabel('Name')).toBeFocused();
  await expect(page.getByLabel('Name')).toHaveAttribute('autocomplete', 'username');
  await expect(page.getByLabel('Password')).toHaveAttribute('autocomplete', 'current-password');
  await expect(form(page).getByRole('button', { name: 'Sign in' })).toBeInViewport();
  await expectNoSidewaysScroll(page);
  await signIn(page, 'otto', 'wrong password');
  await expect(form(page).getByRole('alert')).toHaveText('The name or the password is wrong');
  await expect(page.getByLabel('Password')).toBeFocused();
  // What is typed can be looked at, and is hidden again.
  const eye = page.getByRole('button', { name: 'Show what is typed' });
  await eye.click();
  await expect(page.getByLabel('Password')).toHaveAttribute('type', 'text');
  await expect(page.getByLabel('Password')).toHaveValue('wrong password');
  await eye.click();
  await expect(page.getByLabel('Password')).toHaveAttribute('type', 'password');
  await signIn(page, 'otto');
  await expect(page.locator('.page-head h1')).toHaveText('Commands');
  await expect(chip(page)).toContainText('Live');
  await expect(page.locator('.chip.sim')).toHaveCount(0);
  // Loaded again, nobody is asked again.
  await open(page, '/commands');
  await expect(form(page)).toHaveCount(0);
});

test('the menu says who one is, and signs out in every tab', async ({ browser, bench }) => {
  add(bench, 'ada', 'admin');
  const one = await visit(browser, bench);
  await enter(one, 'ada');
  const two = await one.context().newPage();
  await open(two, '/packets');
  await chip(one).click();
  await expect(one.locator('.link-pop')).toContainText('ada, admin');
  await one.getByRole('button', { name: 'Sign out' }).click();
  await expect(form(one)).toContainText('Sign in to go on.');
  await expect(form(two)).toContainText('Your session has ended', { timeout: 15000 });
  await expect(two.locator('.app')).toHaveCount(0);
});

test('a viewer sees everything and changes nothing', async ({ browser, bench }) => {
  add(bench, 'vera', 'viewer');
  const page = await visit(browser, bench);
  await enter(page, 'vera');
  await expect(chip(page)).toContainText('view only');
  // Searching works, sending is grey and says why.
  const box = page.locator('.cmdbox');
  await expect(box.locator('input')).toHaveAttribute('placeholder', 'Search the bench');
  await expect(box).toContainText('View only: your role cannot send');
  await page.fill('#cmd', 'EPS.PING');
  await expect(box.locator('.send')).toBeDisabled();
  await page.press('#cmd', 'Enter');
  await expect(page.locator('.last')).toHaveCount(0);
  await open(page, '/commands');
  await expect(page.locator('.form .send')).toBeDisabled();
  await expect(page.locator('.form .view-only')).toContainText('View only');
  for (const name of ['Add to runsheet', 'Ask on board', 'Switch off']) {
    await expect(page.getByRole('button', { name })).toBeDisabled();
  }
  await open(page, '/runsheets');
  await expect(page.locator('.sheet .send').first()).toBeDisabled();
  await expect(page.locator('.sheet .view-only')).toContainText('View only');
  await open(page, '/recordings');
  await expect(page.locator('.present h2')).toHaveText('Recording');
  await expect(page.getByRole('button', { name: 'New recording' })).toHaveCount(0);
  await open(page, '/tests');
  await expect(page.locator('.card.run').first().getByRole('button', { name: 'Run test' })).toBeDisabled();
});

test('everyone sees who sent a command and wrote a note', async ({ browser, bench }) => {
  add(bench, 'otto', 'operator');
  add(bench, 'vera', 'viewer');
  const otto = await visit(browser, bench);
  const vera = await visit(browser, bench);
  await enter(otto, 'otto');
  await enter(vera, 'vera', '/commands');
  await command(otto, 'EPS.PING');
  await expect(otto.locator('.last')).toContainText('Completed in');
  await expect(vera.locator('.grid tbody tr').first()).toContainText('· otto');
  await command(otto, 'note swapped harness');
  await command(otto, 'EPS.PING; wait 20s');
  await expect(otto.locator('.plan')).toContainText('Started by otto');
  await open(vera, '/tests');
  await expect(vera.locator('.alert-row', { hasText: 'swapped harness' })).toContainText('otto');
  // Nobody had control, so the first command gave it to them.
  await expect(vera.locator('.alert-row', { hasText: 'otto has control' })).toBeVisible();
  // An operator does not manage recordings.
  await open(otto, '/recordings');
  await expect(otto.locator('.present h2')).toHaveText('Recording');
  await expect(otto.getByRole('button', { name: 'New recording' })).toHaveCount(0);
});

test('whoever is removed is out at once, also from a recording', async ({ browser, bench }) => {
  add(bench, 'ada', 'admin');
  add(bench, 'vera', 'viewer');
  const live = await visit(browser, bench);
  const past = await visit(browser, bench);
  await enter(live, 'vera');
  await enter(past, 'vera', '/recordings');
  await past.click('.present [title^="Download"]');
  await past.click('.recording-menu .parts button');
  await expect(past.locator('.link-banner')).toContainText('Nothing here is live');
  user(bench, ['remove', 'vera']);
  for (const page of [live, past]) {
    await expect(form(page)).toContainText('Your session has ended', { timeout: 15000 });
    await expect(page.locator('.chip.sim')).toHaveCount(0);
  }
});

test('the first user closes the door, and a restart of the server opens none', async ({ browser, bench }) => {
  const page = await visit(browser, bench);
  await open(page, '/');
  await expect(chip(page)).toContainText('Live');
  add(bench, 'ada', 'admin');
  await expect(form(page)).toBeVisible({ timeout: 15000 });
  await signIn(page, 'ada');
  await expect(chip(page)).toContainText('Live');
  await bench.kill('server');
  await expect(page.locator('.link-banner')).toContainText('No connection to the server');
  await bench.run('server');
  await expect(page.locator('.link-banner')).toHaveCount(0);
  await expect(form(page)).toHaveCount(0);
});
