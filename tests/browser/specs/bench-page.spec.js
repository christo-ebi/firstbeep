// What the Bench page shows, and choosing it.
const fs = require('fs');
const path = require('path');
const { test: withServer } = require('../bench');
const { test, expect, open, expectNoSidewaysScroll, PHONE } = require('../support');

const tiles = (page) => page.locator('.map .tile');
const group = (page, name) => page.locator('.map-group').filter({ has: page.locator('b', { hasText: name }) });
const choice = (page, path) => page.locator(`[data-param="${path}"]`);
const names = (page, subsystem) => group(page, subsystem).locator('.tile > span').allInnerTexts();

test('says what the spacecraft is', async ({ page }) => {
  await open(page, '/');
  await expect(page.locator('.page-head .about')).toContainText('A small satellite that takes pictures');
  await open(page, '/commands');
  await expect(page.locator('.crumbs a')).toHaveAttribute('title', /A small satellite/);
});

test('parameters are chosen and moved, and stay so', async ({ page }) => {
  await open(page, '/');
  const all = await tiles(page).count();
  await page.getByRole('button', { name: 'Customize' }).click();
  await page.getByRole('button', { name: 'Hide everything' }).click();
  await expect(page.getByRole('button', { name: 'Save' })).toBeDisabled();
  for (const path of ['EPS.BUS_V', 'EPS.BUS_I', 'EPS.HEATER', 'OBC.MODE']) await choice(page, path).click();
  await expect(page.locator('.bench-editor footer')).toContainText(`4 of ${all} parameters shown`);
  await choice(page, 'EPS.HEATER').dragTo(choice(page, 'EPS.BUS_V'));
  await choice(page, 'EPS.BUS_I').press('Shift+ArrowLeft');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(tiles(page)).toHaveCount(4);
  expect(await names(page, 'Electrical Power')).toEqual(['Battery heater', 'Bus current', 'Bus voltage']);
  await expect(page.locator('.page-head')).toContainText(`Showing 4 of ${all}`);
  await open(page, '/');
  await expect(tiles(page)).toHaveCount(4);

  // Nothing out of limits stays hidden.
  await page.click('.chip.sim');
  await page.click('.sim-pop summary >> text=Trouble on board');
  await page.click('.sim-pop >> text=Computer board overheats');
  await page.click('.sidebar a[href="/"]'); // the scenario has opened its subsystem
  await expect(group(page, 'Thermal').locator('.tile')).toContainText(['Computer board'], { timeout: 40000 });

  await page.getByRole('button', { name: 'Customize' }).click();
  await page.getByRole('button', { name: 'Show everything' }).click();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.locator('.page-head')).toContainText(`Showing 4 of ${all}`);
});

test('cards of subsystems are chosen, moved and given another value, and stay so', async ({ page }) => {
  const cards = page.locator('.subsystem-card');
  const card = (key) => page.locator(`[data-card="${key}"]`);
  await open(page, '/');
  await expect(cards).toHaveCount(6);
  await expect(cards.first()).toContainText('Battery temperature');
  await page.getByRole('button', { name: 'Customize' }).click();
  await card('PLD').getByRole('checkbox').click();
  await card('EPS').locator('select').selectOption({ label: 'Bus voltage' });
  await card('COM').dragTo(card('EPS'), { sourcePosition: { x: 5, y: 5 }, targetPosition: { x: 5, y: 5 } });
  await card('THM').getByRole('checkbox').press('Shift+ArrowLeft');
  await expect(card('THM').getByRole('checkbox')).toBeFocused();
  await page.getByRole('button', { name: 'Save' }).click();
  const names = ['Communications', 'Electrical Power', 'On-board Computer', 'Thermal', 'Attitude Control'];
  await expect(cards.locator('.row > b')).toHaveText(names);
  await expect(cards.nth(1)).toContainText('Bus voltage');
  await open(page, '/');
  await expect(cards.locator('.row > b')).toHaveText(names);
  // The tiles are chosen apart from the cards.
  await expect(page.locator('.page-head')).toContainText('Every parameter on the bench');

  await page.getByRole('button', { name: 'Customize' }).click();
  await page.getByRole('button', { name: 'Hide all cards' }).click();
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(tiles(page).first()).toBeVisible();
  await expect(cards).toHaveCount(0);
  await expect(page.locator('.main-col h2')).toHaveCount(0);
  await page.getByRole('button', { name: 'Customize' }).click();
  await page.getByRole('button', { name: 'Reset cards' }).click();
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(cards).toHaveCount(6);
});

test('the choice can be made on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await open(page, '/');
  const all = await tiles(page).count();
  await page.getByRole('button', { name: 'Customize' }).tap();
  await choice(page, 'EPS.BUS_V').tap();
  await expectNoSidewaysScroll(page);
  await page.getByRole('button', { name: 'Save' }).tap();
  await expect(tiles(page)).toHaveCount(all - 1);
  await context.close();
});

withServer('with a server the choice has a file of its own, for every screen', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address });
  await open(one, '/');
  await open(two, '/');
  await two.evaluate(() => { window.isSame = true; });
  const file = path.join(path.dirname(bench.mission), 'bench.kdl');
  const mission = fs.readFileSync(bench.mission, 'utf8');
  await one.getByRole('button', { name: 'Customize' }).click();
  await one.getByRole('button', { name: 'Hide everything' }).click();
  await choice(one, 'EPS.BUS_V').click();
  await one.getByRole('button', { name: 'Save' }).click();
  await expect(tiles(two)).toHaveCount(1);
  expect(await two.evaluate(() => window.isSame), 'without loading the page again').toBe(true);
  expect(fs.readFileSync(file, 'utf8')).toContain('show "EPS" "BUS_V"');
  expect(fs.readFileSync(bench.mission, 'utf8')).toBe(mission);
  // A file that was changed by hand is not written over.
  fs.appendFileSync(file, '// by hand\n');
  await one.getByRole('button', { name: 'Customize' }).click();
  await one.getByRole('button', { name: 'Show everything' }).click();
  await one.getByRole('button', { name: 'Save' }).click();
  await expect(one.locator('.bench-editor .banner')).toContainText('changed by hand');
  expect(fs.readFileSync(file, 'utf8')).toContain('// by hand');
});
