// Queues, runsheets and alerts with a server, which carries them out for everyone.
const fs = require('fs');
const path = require('path');
const { test } = require('../bench');
const { expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const status = (page) => page.locator('.sheet-status b');
const chip = (page) => page.locator('.top .queue-chip');

function writeSheet(bench, text) {
  fs.writeFileSync(path.join(path.dirname(bench.mission), 'runsheets', 'aa-first.txt'), text);
}

test('a runsheet goes on without the page that started it, and anyone can steer it', async ({ browser, bench }) => {
  writeSheet(bench, 'runsheet: First\nOBC.PING\nwait 3s\nhold Look at the harness\nnote Seen\n');
  const one = await browser.newPage({ baseURL: bench.address });
  await open(one, '/runsheets');
  await one.click('.proc:has-text("First")');
  await one.click('.sheet-buttons .send:first-child');
  await expect(status(one)).toContainText('Running line');
  await one.close();
  const two = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(two, '/');
  await expect(chip(two)).toContainText('Hold: Look at the harness', { timeout: 15000 });
  await two.click('.top .queue-chip a');
  await expect(two.locator('.lines .mark.ok')).toHaveCount(2);
  await two.getByRole('button', { name: 'Continue' }).click();
  await expect(status(two)).toContainText('Completed');
  await expectNoSidewaysScroll(two);
  // Still there after loading the page again.
  await two.reload();
  await expect(two.locator('.lines .mark.ok')).toHaveCount(4);
  await expect(two.locator('table, .card').filter({ hasText: 'First' }).first()).toBeVisible();
});

test('a queue is seen by everyone, and only one thing runs at a time', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address });
  await open(one, '/');
  await open(two, '/runsheets');
  await command(one, 'EPS.PING; wait 60s; OBC.PING');
  await expect(chip(two)).toContainText('step 3 of', { timeout: 15000 });
  await expect(two.locator('.sheet-buttons .send:first-child')).toBeDisabled();
  await two.click('.top .queue-chip button');
  await expect(chip(one)).toHaveCount(0);
  await expect(one.locator('.plan')).toContainText('Stopped after');
});

test('an alert reaches every screen, and is kept for the next time', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address });
  await open(one, '/events');
  await open(two, '/');
  await command(two, 'alert EPS.BUS_I > 1.8');
  await expect(one.locator('.alert-row')).toContainText('Bus current above 1.80 A');
  await command(two, 'EPS.SET_HEATER state=ON');
  for (const page of [one, two]) await expect(page.locator('.toast')).toContainText('Bus current above', { timeout: 20000 });
  const file = path.join(path.dirname(bench.mission), 'alerts.txt');
  expect(fs.readFileSync(file, 'utf8')).toBe('EPS.BUS_I > 1.8\n');
  await bench.kill('server');
  await bench.run('server');
  await two.goto('/events');
  await expect(two.locator('.alert-row')).toHaveCount(1);
  await two.click('.alert-row button');
  await expect(one.locator('.alert-row')).toHaveCount(0, { timeout: 15000 });
});
