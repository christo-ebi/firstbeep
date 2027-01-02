// The Telemetry page, and what can be switched on there.
const { test, expect, open } = require('../support');

const menu = (page) => page.locator('#table-menu');
const first = (page) => page.locator('.tm tbody tr b').first();

test('the table is as always until something is chosen, and then stays so', async ({ page }) => {
  await open(page, '/telemetry');
  const heads = page.locator('.tm th');
  await expect(heads).toHaveText([/Parameter/, 'Value', 'Last 2 min', /Limits/, 'State', 'Updated']);
  await expect(first(page)).toHaveText('Bus voltage');
  await expect(page.locator('.went')).toHaveCount(0);
  await page.getByRole('button', { name: 'Options' }).click();
  await menu(page).getByRole('button', { name: '1 h', exact: true }).click();
  await menu(page).getByRole('checkbox', { name: /^Change/ }).click();
  await menu(page).getByRole('checkbox', { name: /Range on the limits/ }).click();
  await page.keyboard.press('Escape');
  await expect(heads.nth(2)).toHaveText('Last 1 h');
  await expect(heads.nth(3)).toHaveText('Change');
  await expect(page.locator('.tm tbody tr').first()).toContainText(/[+−]?\d\.\d\d V/);
  await expect(page.locator('.went').first()).toBeVisible();
  await open(page, '/telemetry');
  await expect(heads.nth(3)).toHaveText('Change');
  await page.getByRole('button', { name: 'Options' }).click();
  await menu(page).getByRole('button', { name: 'As it was' }).click();
  await expect(heads).toHaveCount(6);
});

test('what is nearest to its limit comes first', async ({ page }) => {
  await open(page, '/telemetry');
  await page.getByRole('button', { name: 'Options' }).click();
  await menu(page).getByRole('button', { name: 'Room left' }).click();
  await page.keyboard.press('Escape');
  await expect(first(page)).not.toHaveText('Bus voltage');
  // Nothing is lost by sorting, and a search still works.
  await page.getByPlaceholder('Search parameters').fill('bus');
  await expect(page.locator('.tm tbody tr')).toHaveCount(2);
});

test('a row shows its chart when pointed at, if that is wanted', async ({ page }) => {
  await open(page, '/telemetry');
  const row = page.locator('.tm tbody tr', { hasText: 'Battery temperature' });
  await row.hover();
  await page.waitForTimeout(500);
  await expect(page.locator('.peek')).toHaveCount(0);
  await page.getByRole('button', { name: 'Options' }).click();
  await menu(page).getByRole('checkbox', { name: /Chart when pointing/ }).click();
  await page.keyboard.press('Escape');
  await row.hover();
  await expect(page.locator('.peek')).toContainText('Battery temperature');
  await expect(page.locator('.peek')).toBeInViewport({ ratio: 1 });
  await page.mouse.move(5, 5);
  await expect(page.locator('.peek')).toHaveCount(0);
});

test('a value that is worked out is a value like any other', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=POWER');
  await expect(page.locator('.chart-head')).toContainText('BUS_V * BUS_I');
  await expect(page.locator('.hero strong')).toHaveText(/^3\d\.\d$/);
  await page.fill('#cmd', 'expect POWER > 20 in 5s');
  await page.press('#cmd', 'Enter');
  await expect(page.locator('.cmdbox')).toContainText(/Passed|passed|Completed/i, { timeout: 15000 });
});
