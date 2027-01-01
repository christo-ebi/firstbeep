// The Recordings page with a real server and recorder.
const fs = require('fs');
const path = require('path');
const { test } = require('../bench');
const { expect, open, expectNoSidewaysScroll, PHONE } = require('../support');

const status = (page) => page.locator('.present h2');
const rows = (page) => page.locator('.recordings li');
const dialog = (page) => page.locator('.dialog.ask');
const more = (page, place) => page.locator(place).getByRole('button', { name: /^More for/ }).first();

/** Starts a new recording and waits until the page belongs to it. */
async function startNew(page, name) {
  await page.waitForTimeout(1100); // names have whole seconds
  await page.getByRole('button', { name: 'New recording' }).click();
  await dialog(page).locator('input').fill(name);
  await dialog(page).getByRole('button', { name: 'Start' }).click();
  await expect(page.locator('.present header small')).toHaveText(name, { timeout: 15000 });
}

test('a recording is started, named, opened again and deleted', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/recordings');
  await expect(status(page)).toHaveText('Recording');
  await expect(page.locator('.path')).toHaveText(bench.folder);
  await expect(page.locator('.folder')).toContainText('free');
  await expect(rows(page)).toHaveCount(0);
  await startNew(page, 'Second run');
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page).locator('.chip')).toHaveCount(0);

  await more(page, '.recordings').click();
  await page.locator('.recording-menu').getByRole('button', { name: 'Rename' }).click();
  await dialog(page).locator('input').fill('First run');
  await page.keyboard.press('Enter');
  await expect(rows(page)).toContainText('First run');
  await expect(dialog(page)).toHaveCount(0);

  await rows(page).getByRole('button', { name: 'Open' }).click();
  await page.waitForSelector('#boot', { state: 'detached' });
  await expect(page.locator('.link-banner')).toContainText('Nothing here is live');
  await page.click('text=Back to now');
  await page.waitForSelector('#boot', { state: 'detached' });

  await open(page, '/recordings');
  await more(page, '.recordings').click();
  await page.locator('.recording-menu').getByRole('button', { name: 'Delete' }).click();
  const remove = dialog(page).getByRole('button', { name: /Hold to delete/ });
  await remove.click();
  await page.waitForTimeout(300);
  await expect(rows(page), 'a click is not enough').toHaveCount(1);
  await remove.hover();
  await page.mouse.down();
  await page.waitForTimeout(1100);
  await page.mouse.up();
  await expect(rows(page)).toHaveCount(0);
  expect(fs.readdirSync(bench.folder).filter((name) => name.endsWith('.db'))).toHaveLength(1);
});

test('a stop is seen by everyone, and recording can go on', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(one, '/recordings');
  await open(two, '/');
  await one.getByRole('button', { name: 'Stop', exact: true }).click();
  await dialog(one).getByRole('button', { name: 'Stop recording' }).click();
  await expect(status(one)).toHaveText('Stopped');
  await expect(two.locator('.link-banner')).toContainText('Recording is stopped');
  // Live goes on, also for a page that comes only now.
  await open(two, '/recordings');
  await expect(two.locator('html')).toHaveAttribute('data-stale', 'false');
  await expect(status(two)).toHaveText('Stopped');
  await expectNoSidewaysScroll(two);
  await two.getByRole('button', { name: 'Start recording' }).click();
  await dialog(two).getByRole('button', { name: 'Start' }).click();
  for (const page of [one, two]) {
    await expect(status(page)).toHaveText('Recording', { timeout: 15000 });
    await expect(page.locator('.link-banner')).toHaveCount(0);
    await expect(rows(page)).toHaveCount(1);
  }
});

test('recordings are downloaded and imported', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/recordings');
  await page.waitForTimeout(6000); // the first housekeeping
  const save = async (label) => {
    await more(page, '.present').click();
    const [file] = await Promise.all([page.waitForEvent('download'), page.locator('.recording-menu').getByText(label).click()]);
    const place = path.join(bench.folder, `saved-${file.suggestedFilename()}`);
    await file.saveAs(place);
    return place;
  };
  const copy = await save('Whole recording');
  const table = await save('Values');
  expect(table).toMatch(/Z-values\.csv$/);
  expect(fs.readFileSync(table, 'utf8')).toContain('EPS.BUS_V');
  await page.setInputFiles('.btn.file input', copy);
  await expect(rows(page).filter({ hasText: 'Imported' })).toHaveCount(1);
  // What is no recording is refused, with a reason.
  await page.setInputFiles('.btn.file input', table);
  await expect(page.locator('.earlier .banner')).toContainText('not a FirstBeep recording');
});

test('the folder can be changed, and a wrong one changes nothing', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/recordings');
  await page.waitForTimeout(1100);
  await page.click('text=Change folder');
  await dialog(page).locator('input').fill('somewhere');
  await page.keyboard.press('Enter');
  await expect(dialog(page).locator('.banner')).toContainText('whole path');
  const other = path.join(bench.folder, 'thermal vacuum');
  await dialog(page).locator('input').fill(other);
  await dialog(page).getByRole('button', { name: 'Use this folder' }).click();
  await expect(page.locator('.path')).toHaveText(other, { timeout: 15000 });
  await expect(status(page)).toHaveText('Recording');
  expect(fs.readdirSync(other).some((name) => name.endsWith('.db'))).toBe(true);
});

test('packets that are not in the mission file have a filter', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/packets');
  const filter = (name) => page.locator('.pills').getByRole('button', { name, exact: true });
  await expect(page.locator('.packets tbody tr').first()).toBeVisible();
  await expect(filter('Not in mission file')).toHaveCount(0);
  bench.telemetry(Buffer.from([0x08, 0x7f, 0xc0, 0, 0, 3, 1, 2, 3, 4]));
  await filter('Not in mission file').click();
  await expect(page.locator('.packets tbody tr')).toHaveCount(1);
  await expect(page.locator('.packets tbody tr')).toContainText('APID 0x07F');
  await filter('In mission file').click();
  await expect(page.locator('.packets tbody tr').nth(3)).toBeVisible();
  await expect(page.locator('.packets tbody')).not.toContainText('Not in mission file');
});
