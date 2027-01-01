const { test, expect, open, hold, command } = require('../support');

const status = (page) => page.locator('.sheet-status b');
const start = '.sheet-buttons .send:first-child';
const add = '.sheet-add input';

async function addLine(page, text) {
  await page.fill(add, text);
  await page.press(add, 'Enter');
}

async function newSheet(page) {
  await open(page, '/runsheets');
  await page.click('.filters button:has-text("New")');
}

test('runs to the end, locked meanwhile, and writes a report', async ({ page }) => {
  await open(page, '/runsheets');
  await page.click(start);
  await expect(status(page)).toContainText('line 4', { timeout: 30_000 });
  await expect(page.locator('.lines input').first()).toBeDisabled();
  await page.click('.sidebar a[href="/telemetry"]');
  await page.click('.queue-chip a');
  await expect(status(page)).toContainText('ompleted', { timeout: 30_000 });
  await page.click('.quick summary');
  const report = decodeURIComponent(await page.getAttribute('.save a', 'href'));
  expect(report).toContain('Result: Completed');
});

test('one line runs alone, and its effect shows in the tiles', async ({ page }) => {
  await open(page, '/runsheets');
  await page.click('.proc:has-text("Mode switch")');
  const only = '.lines li:nth-child(2) .line-tools .send';
  await page.click(only); // critical, so a click is not enough
  await expect(page.locator('.sheet-status')).toHaveCount(0);
  await hold(page, only);
  await expect(page.locator('.wtiles .wtile strong').first()).toHaveText('SAFE', { timeout: 10_000 });
  await expect(status(page)).toContainText('ompleted');
  await expect(page.locator('.lines .mark.ok')).toHaveCount(1);
});

test('a runsheet with a critical command starts after a press and hold', async ({ page }) => {
  await open(page, '/runsheets');
  await page.click('.proc:has-text("Mode switch")');
  await page.hover(start);
  const before = await page.locator(start).boundingBox();
  await page.mouse.down();
  await page.waitForTimeout(300);
  const held = await page.locator(start).boundingBox();
  // A button that moves away under the finger lets go.
  expect(Math.abs(held.x - before.x)).toBeLessThan(5);
  await page.waitForTimeout(800);
  await page.mouse.up();
  await expect(status(page)).toContainText('Hold: Tell the team');
});

test('lines can be added, moved, deleted, undone and kept', async ({ page }) => {
  await newSheet(page);
  await page.fill('.sheet-name', 'My check');
  await addLine(page, 'OBC.PING');
  await addLine(page, 'wait 2s');
  await addLine(page, 'nonsense');
  await expect(page.locator('.warn-text').first()).toBeVisible();
  await expect(page.locator(start)).toBeDisabled();
  await page.click('[aria-label="Delete line 3"]');
  await page.click('text=Undo');
  await expect(page.locator('.lines li')).toHaveCount(3);
  await page.click('[aria-label="Delete line 3"]');
  await page.click('[aria-label="Move line 2 up"]');
  await expect(page.locator('.lines input').first()).toHaveValue('wait 2s');
  await page.waitForTimeout(1200); // until it is written
  await page.reload();
  await page.click('.proc:has-text("My check")');
  await expect(page.locator('.lines input').first()).toHaveValue('wait 2s');
});

test('a sheet can be imported from a file', async ({ page }) => {
  await open(page, '/runsheets');
  await page.setInputFiles('.file input', {
    name: 'sheet.txt', mimeType: 'text/plain', buffer: Buffer.from('runsheet: Imported one\nOBC.PING\nwait 2s\n'),
  });
  await expect(page.locator('.sheet-name')).toHaveValue('Imported one');
});

test('telemetry of another subsystem can be watched beside the lines', async ({ page }) => {
  await newSheet(page);
  await addLine(page, 'COM.SET_TX_POWER power=32');
  await page.click('button:has-text("Add telemetry")');
  await page.fill('.picker-pop input', 'bus current');
  await page.click('.picker-pop .pick');
  await page.keyboard.press('Escape');
  await page.click('.lines .send');
  await expect(page.locator('.wtiles .wtile > small').first()).toContainText('changed', { timeout: 15_000 });
});

test('commands and queues can be saved to a sheet', async ({ page }) => {
  await open(page, '/commands');
  await page.click('button:has-text("Add to runsheet")');
  await expect(page.locator('.form footer [role=status]')).toContainText('Added to');
  await open(page, '/');
  await page.fill('#cmd', 'OBC.PING; wait 3s; THM.PING');
  await page.click('text=Save as runsheet');
  await expect(page.locator('.lines li')).toHaveCount(3);
});
