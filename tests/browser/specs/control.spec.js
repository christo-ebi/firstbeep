// One has control, and everyone else looks on until it is handed over.
const { test } = require('../bench');
const { expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const chip = (page) => page.locator('.control-chip');
const menu = (page) => page.locator('#control-menu');
const bar = (page) => page.locator('.control-bar');
const toast = (page, text) => page.locator('.toast', { hasText: text });

/** A page on another device. An address with a name never counts as this computer. */
async function away(browser, bench, name, options = {}) {
  const baseURL = bench.address.replace('127.0.0.1', `${name}.localhost`);
  const context = await browser.newContext({ baseURL, ...options });
  return context.newPage();
}

test('control is asked for on the phone and handed over on the laptop', async ({ browser, bench }) => {
  const laptop = await browser.newPage({ baseURL: bench.address });
  const phone = await away(browser, bench, 'phone', { viewport: PHONE });
  await open(laptop, '/');
  await open(phone, '/commands');
  await expect(chip(laptop)).toHaveText('You have control');
  await expect(chip(phone)).toContainText('FirstBeep computer');
  await expect(phone.locator('.form .send')).toBeDisabled();
  await expectNoSidewaysScroll(phone);

  await phone.locator('.form .view-only').getByRole('button', { name: 'Get control' }).click();
  await expect(menu(phone)).toBeInViewport({ ratio: 1 });
  await expect(menu(phone).getByRole('button', { name: 'Take control' })).toHaveCount(0);
  await menu(phone).getByLabel('Your name').fill('Ben');
  await menu(phone).getByRole('button', { name: 'Ask for control' }).click();
  await expect(chip(phone)).toContainText('Asked');
  await expect(bar(laptop)).toContainText('Ben asks for control');
  await bar(laptop).getByRole('button', { name: 'Keep' }).click();
  await expect(toast(phone, 'FirstBeep computer keeps control')).toBeVisible();
  await expect(bar(laptop)).toHaveCount(0);

  await chip(phone).click();
  await menu(phone).getByRole('button', { name: 'Ask for control' }).click();
  await bar(laptop).getByRole('button', { name: 'Hand over' }).click();
  await expect(toast(phone, 'You have control now')).toBeVisible();
  await expect(chip(phone)).toBeVisible();
  await expect(chip(phone)).toContainText('You');
  await expect(phone.locator('.form .send')).toBeEnabled();
  await expect(chip(laptop)).toHaveText('Ben has control');
  await expect(laptop.locator('.cmdbox')).toContainText('Ben has control');
  await laptop.fill('#cmd', 'EPS.PING');
  await expect(laptop.locator('.cmdbox .send')).toBeDisabled();
  await open(phone, '/');
  await command(phone, 'EPS.PING');
  await expect(phone.locator('.last')).toContainText('Completed in');
  await open(laptop, '/commands');
  await expect(laptop.locator('.grid tbody tr').first()).toContainText('· Ben');

  // The computer of the server can always take it back.
  await chip(laptop).click();
  await menu(laptop).getByRole('button', { name: 'Take control' }).click();
  await expect(chip(laptop)).toHaveText('You have control');
  await expect(phone.locator('.cmdbox')).toContainText('FirstBeep computer has control');
  await open(laptop, '/tests');
  await expect(laptop.locator('main')).toContainText('Control went from FirstBeep computer to Ben');
});

test('a phone keeps control, its name and its question when the server is gone', async ({ browser, bench }) => {
  const laptop = await browser.newPage({ baseURL: bench.address });
  const phone = await away(browser, bench, 'phone', { viewport: PHONE });
  await open(laptop, '/');
  await open(phone, '/');
  await chip(phone).click();
  await menu(phone).getByLabel('Your name').fill('Ben');
  await menu(phone).getByRole('button', { name: 'Ask for control' }).click();
  await expect(bar(laptop)).toContainText('Ben');
  await bench.kill('server');
  await bench.run('server');
  await expect(laptop.locator('.link-banner:not(.control-bar)')).toHaveCount(0, { timeout: 15000 });
  await expect(bar(laptop)).toContainText('Ben asks for control', { timeout: 15000 });
  await expect(toast(phone, 'keeps control')).toHaveCount(0);
  await bar(laptop).getByRole('button', { name: 'Hand over' }).click();
  await expect(chip(phone)).toContainText('You');
  await phone.waitForTimeout(500); // until it is written down
  await bench.kill('server');
  await bench.run('server');
  await expect(phone.locator('.link-banner')).toHaveCount(0, { timeout: 15000 });
  await expect(chip(phone)).toContainText('You');
  await expect(chip(laptop)).toHaveText('Ben has control');
  await phone.close();
  await chip(laptop).click();
  await expect(menu(laptop)).toContainText('Ben has control, but is not connected right now');
});

test('of several, one is chosen, and can give it on', async ({ browser, bench }) => {
  const laptop = await browser.newPage({ baseURL: bench.address });
  const [ben, eva] = [await away(browser, bench, 'ben'), await away(browser, bench, 'eva')];
  for (const [page, name] of [[laptop, 'Ann'], [ben, 'Ben'], [eva, 'Eva']]) {
    await open(page, '/');
    await chip(page).click();
    await menu(page).getByLabel('Your name').fill(name);
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
  }
  await chip(laptop).click();
  await menu(laptop).getByRole('button', { name: 'Eva' }).click();
  await expect(chip(eva)).toHaveText('You have control');
  await expect(chip(ben)).toHaveText('Eva has control');
  await chip(eva).click();
  await menu(eva).getByRole('button', { name: 'Ben' }).click();
  await expect(chip(ben)).toHaveText('You have control');
  await expect(chip(laptop)).toHaveText('Ben has control');
});
