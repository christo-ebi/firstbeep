const { test, expect, open, command } = require('../support');

const firstRow = (page) => page.locator('.schedule tbody tr').first();

test('a time-tagged command waits, is released on board and completes', async ({ page }) => {
  await open(page, '/commands');
  await page.click('.form .seg >> text=At a time');
  await page.fill('[aria-label="Release time"]', '+12s');
  await page.click('.form .send');
  await expect(firstRow(page)).toContainText('Waiting');
  await expect(page.locator('.journey .to')).toContainText('Released on board', { timeout: 20_000 });
  await expect(page.locator('.journey .outcome')).toContainText('Completed in');
});

test('a time that has passed is refused', async ({ page }) => {
  await open(page, '/commands');
  await page.click('.form .seg >> text=At a time');
  await page.fill('[aria-label="Release time"]', '2020-01-01T00:00:00');
  await expect(page.locator('.time-row + small')).toContainText('has passed');
  await expect(page.locator('.form .send')).toBeDisabled();
});

test('the schedule can be deleted from, switched off and asked for', async ({ page }) => {
  await open(page, '/commands');
  await page.click('.schedule tbody .link');
  await expect(firstRow(page)).toContainText('Deleted');
  await page.click('.schedule button:has-text("Switch off")');
  await expect(page.locator('.schedule header')).toContainText('Off');
  await page.click('.schedule button:has-text("Ask on board")');
  await expect(page.locator('.schedule')).toBeVisible();
});

test('the command box takes at= and ack=', async ({ page }) => {
  await open(page, '/');
  await page.fill('#cmd', 'EPS.SET_HEATER state=ON at=+30s ack=none');
  await expect(page.locator('.cmd-foot .note')).toContainText('No success reports');
  const waiting = page.locator('.chip.sched');
  await expect(waiting).toHaveText('1 scheduled');
  await page.press('#cmd', 'Enter');
  await expect(waiting).toHaveText('2 scheduled');
  await command(page, 'OBC.DATA.PING');
  await expect(page.locator('.last')).toContainText('Completed in');
});
