// Reports on tests, from the button to the printed page.
const { test } = require('../bench');
const { expect, open, expectNoSidewaysScroll, PHONE } = require('../support');

/** Clicks a link and returns the page that it opens beside this one. */
async function follow(page, link) {
  const [report] = await Promise.all([page.waitForEvent('popup'), link.click()]);
  await report.waitForLoadState();
  await expect(report.locator('h1')).toBeVisible();
  return report;
}

test('a test has a report that can be printed', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/tests');
  const card = page.locator('.card.run').first();
  await page.waitForTimeout(6000); // the first housekeeping
  await expect(page.getByRole('link', { name: 'Report' })).toHaveCount(0);
  await card.getByRole('button', { name: 'Run test' }).click();
  await expect(card.locator('.verdict')).toContainText('Passed in', { timeout: 30000 });

  const report = await follow(page, card.getByRole('link', { name: 'Report' }));
  expect(report.url()).toMatch(/\/recordings\/.+\.db\/report\.html\?run=\d+$/);
  await expect(report.locator('h1')).toHaveText('EPS-REQ-0121: the heater draws current');
  await expect(report.locator('.overall')).toContainText('Passed');
  await expect(report.locator('.requirements tbody tr')).toHaveCount(1);
  await expect(report.locator('.requirements')).toContainText('Verified');
  await expect(report.locator('.steps')).toContainText('Send EPS.SET_HEATER state=ON');
  await expect(report.locator('.sent tbody tr').first()).toContainText('Completed in');
  await expect(report.locator('.sent tbody tr').first()).toContainText('by test heater.star:test_heater_draws_current');
  // The page beside it is still there, and so is the list with the same link.
  await expect(page).toHaveURL(/\/tests$/);
  await expect(page.locator('table.grid').first().getByRole('link', { name: 'Report' })).toHaveCount(1);
  expect((await report.pdf({ format: 'A4' })).length).toBeGreaterThan(10_000);
  await report.setViewportSize(PHONE);
  expect(await report.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(PHONE.width);
});

test('a recording has a report on everything that was run in it', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(page, '/tests');
  await page.locator('.proc').filter({ hasText: 'Camera aliveness' }).click();
  await page.locator('.card.run').last().locator('.send').click();
  const row = page.locator('table.grid tr').filter({ hasText: 'PLD-REQ-0002' });
  await expect(row).toContainText('Failed', { timeout: 30000 });
  await expectNoSidewaysScroll(page);
  const one = await follow(page, row.getByRole('link', { name: 'Report' }));
  await expect(one.locator('.overall')).toContainText('Failed');

  await open(page, '/recordings');
  await page.locator('.present').getByRole('button', { name: /^More for/ }).click();
  const all = await follow(page, page.locator('.recording-menu').getByText('Test report'));
  await expect(all.locator('.requirements')).toContainText('PLD-REQ-0002');
  await expect(all.locator('.badge.good')).toHaveCount(0);
  await expect(all.locator('.remarks').first()).toContainText('was not closed');
});
