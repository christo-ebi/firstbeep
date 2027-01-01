const { test, expect, open } = require('../support');

// Test scripts are above them, and look much the same.
const part = (page) => page.locator('.split.tests').last();

test('a procedure passes and says why', async ({ page }) => {
  await open(page, '/tests');
  await part(page).locator('.run .send').click();
  await expect(part(page).locator('.run.pass .verdict')).toContainText('met their criteria', { timeout: 45_000 });
});

test('a procedure against a subsystem that is not connected fails', async ({ page }) => {
  await open(page, '/tests');
  await part(page).locator('.proc').nth(2).click();
  await part(page).locator('.run .send').click();
  await expect(part(page).locator('.run.fail')).toBeVisible({ timeout: 30_000 });
});
