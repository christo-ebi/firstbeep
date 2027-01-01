// The public demo: the app as it is, with a pretend server in the browser.
const { test, expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const chip = (page) => page.locator('.top-right .chip.sim');
const line = (page) => page.locator('.demo-line');

/** Opens the panel, the group, and plays. */
async function play(page, group, title) {
  await chip(page).click();
  const details = page.locator('.sim-pop details', { hasText: group });
  if (!(await details.evaluate((e) => e.open))) await details.locator('summary').click();
  await details.getByRole('link', { name: title }).click();
  await expect(line(page)).toContainText(title);
}

test('says on every page that the data is simulated', async ({ page }) => {
  for (const size of [PHONE, { width: 1280, height: 800 }]) {
    await page.setViewportSize(size);
    for (const address of ['/', '/commands', '/recordings', '/interfaces', '/subsystem/EPS']) {
      await open(page, address);
      await expect(chip(page)).toBeInViewport({ ratio: 1 });
      await expectNoSidewaysScroll(page);
    }
  }
});

test('welcomes who comes for the first time, and only them', async ({ browser, baseURL }) => {
  const page = await browser.newPage({ baseURL, viewport: PHONE });
  await open(page, '/');
  await expect(line(page)).toContainText('Welcome to FirstBeep');
  await line(page).getByRole('button', { name: 'Play a scenario' }).click();
  await page.locator('.sim-pop').getByRole('link', { name: 'Send the first command' }).click();
  await expect(page.locator('.page-head h1')).toHaveText('Commands');
  await expect(page.locator('.grid').last()).toContainText('Scenario', { timeout: 15000 });
  await open(page, '/');
  await expect(line(page)).toBeHidden();
  await page.close();
});

test('a scenario plays, says where to look, and can be stopped', async ({ page }) => {
  await open(page, '/');
  await play(page, 'Trouble on board', 'Bus voltage drops');
  await expect(page.locator('.side-col')).toContainText('Bus voltage', { timeout: 15000 });
  await line(page).getByRole('link', { name: 'The line crosses' }).click();
  await expect(page).toHaveURL(/\/subsystem\/EPS\?p=BUS_V/);
  await line(page).getByRole('button', { name: 'Stop' }).click();
  await expect(line(page)).toContainText('Scenario is over');
  await line(page).getByRole('button', { name: 'Close' }).click();
  await expect(line(page)).toBeHidden();
});

test('an address can start a scenario, and trouble on the ground looks as it really would', async ({ page }) => {
  await open(page, '/?play=no-connection');
  const banner = page.locator('.link-banner:not(.control-bar)');
  await expect(banner).toContainText('No connection to the server', { timeout: 15000 });
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'true');
  await expect(banner).toHaveCount(0, { timeout: 30000 });
  await play(page, 'Trouble on the ground', 'The disk is full');
  await expect(banner).toContainText('NOT RECORDING');
  await line(page).getByRole('button', { name: 'Stop' }).click();
  await expect(banner).toHaveCount(0);
});

test('Ben asks for control, uses it, and gives it back', async ({ page }) => {
  await open(page, '/commands');
  await play(page, 'Trouble on the ground', 'A colleague asks for control');
  await page.locator('.control-bar').getByRole('button', { name: 'Hand over' }).click();
  await expect(page.locator('.control-chip')).toContainText('Ben');
  await expect(page.locator('.cmdbox')).toContainText('Ben has control');
  await line(page).getByRole('link', { name: 'While Ben has control' }).click();
  await expect(page.locator('.grid').last()).toContainText('· Ben');
  await expect(page.locator('.control-chip')).toContainText('You have control', { timeout: 30000 });
});

test('a test script runs, and a recording of real flight software can be opened', async ({ page }) => {
  await open(page, '/tests');
  const card = page.locator('.card.run').first();
  await card.getByRole('button', { name: 'Run test' }).click();
  await expect(card.locator('.verdict')).toContainText('Passed in', { timeout: 30000 });

  await open(page, '/recordings');
  await expect(page.locator('.present')).toContainText('Recording');
  const real = page.locator('.recordings li', { hasText: 'A stuck heater' });
  await real.getByRole('button').last().click();
  // Made by the real server, as a file of the page.
  const report = page.locator('.recording-menu a', { hasText: /report/i });
  const text = await (await page.request.get(await report.getAttribute('href'))).text();
  expect(text).toContain('the heater draws current');
  await page.keyboard.press('Escape');
  await real.getByRole('button', { name: 'Open' }).click();
  await expect(page.locator('.link-banner')).toContainText('Nothing here is live');
  await expect(page.locator('.crumbs')).toContainText('cFS with PUS');
  await open(page, '/tests');
  await expect(page.locator('main tbody tr', { hasText: 'Failed' })).toContainText('test_heater_draws_current');
  await expect(page.locator('main')).toContainText('Now the heater is stuck on, on purpose');
  await open(page, '/');
  await page.getByRole('button', { name: 'Back to now' }).click();
  await expect(page.locator('.crumbs')).toContainText('Pip-1');
});

test('another packet standard can be chosen, and what was changed stays', async ({ page }) => {
  await open(page, '/');
  await command(page, 'alert BUS_V < 20');
  await chip(page).click();
  await page.locator('.demo-standard').getByRole('button', { name: 'F´' }).click();
  await expect(page.locator('.demo-standard .on')).toHaveText('F´');
  await open(page, '/events');
  await expect(page.locator('.alert-row')).toHaveCount(0);
  await chip(page).click();
  await page.locator('.demo-standard').getByRole('button', { name: 'PUS' }).click();
  await expect(page.locator('.alert-row')).toHaveCount(1);
});

test('says what only the real one can do', async ({ page }) => {
  await open(page, '/recordings');
  await page.locator('.present [title^="Download"]').click();
  await page.locator('.recording-menu a').first().click();
  await expect(page.locator('.toast')).toContainText('The demo has reports and tables only for its earlier recordings');
});

test('names its licence, and those of what it is made of', async ({ page }) => {
  await open(page, '/');
  await chip(page).click();
  const link = page.locator('.sim-pop').getByRole('link', { name: /free software/ });
  const text = await (await page.request.get(await link.getAttribute('href'))).text();
  expect(text).toContain('GNU Affero General Public License');
  expect(text).toContain('leptos 0.8');
  expect(text).toContain('SIL OPEN FONT LICENSE');
  expect(await (await page.request.get('/LICENSE.txt')).text()).toContain('13. Remote Network Interaction');
});
