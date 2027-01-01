// Runsheets as files in the folder of the mission.
const fs = require('fs');
const path = require('path');
const { test } = require('../bench');
const { expect, open } = require('../support');

const folderOf = (bench) => path.join(path.dirname(bench.mission), 'runsheets');
const files = (bench) => fs.readdirSync(folderOf(bench)).sort();
const text = (bench, name) => fs.readFileSync(path.join(folderOf(bench), name), 'utf8');
const saved = (page) => page.locator('.sheet-head .saved');

async function addLine(page, line) {
  await page.fill('.sheet-add input', line);
  await page.press('.sheet-add input', 'Enter');
}

test('runsheets are read from files, written back and shared', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address });
  const before = files(bench);
  await open(one, '/runsheets');
  await open(two, '/runsheets');
  await expect(one.locator('.sheet-name')).toHaveValue('Heater check');
  await expect(saved(one)).toHaveText('Saved in runsheets/heater-check.txt');
  await one.click('.filters button:has-text("New")');
  await one.fill('.sheet-name', 'My check');
  await addLine(one, 'OBC.PING');
  await expect(saved(one)).toHaveText('Saved in runsheets/my-check.txt');
  expect(text(bench, 'my-check.txt')).toBe('runsheet: My check\nOBC.PING\n');
  expect(files(bench), 'nothing is left from the first name').toEqual([...before, 'my-check.txt'].sort());

  await two.click('.proc:has-text("My check")');
  await addLine(two, 'wait 2s');
  await expect(one.locator('.lines li')).toHaveCount(2);
  expect(text(bench, 'my-check.txt')).toContain('wait 2s');
  await one.click('.sheet-head >> text=Delete');
  await expect(two.locator('.proc:has-text("My check")')).toHaveCount(0);
  await expect.poll(() => files(bench)).toEqual(before);
  await one.click('text=Undo');
  await expect.poll(() => files(bench)).toContain('my-check.txt');
});

test('files made by hand appear, and are not rewritten by looking at them', async ({ browser, bench }) => {
  const odd = '\n# by hand\n\nOBC.PING\n';
  fs.writeFileSync(path.join(folderOf(bench), 'zz by hand.txt'), odd);
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/runsheets');
  await page.click('.proc:has-text("zz by hand")');
  await expect(page.locator('.lines li')).toHaveCount(2);
  await page.waitForTimeout(1500);
  expect(text(bench, 'zz by hand.txt')).toBe(odd);
});

test('without the server changes wait, and are written afterwards', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/runsheets');
  await expect(saved(page)).toContainText('Saved in');
  await bench.kill('server');
  await addLine(page, 'wait 7s');
  await expect(saved(page)).toContainText('Not saved');
  await bench.run('server');
  await expect(saved(page)).toContainText('Saved in', { timeout: 20000 });
  expect(text(bench, 'heater-check.txt')).toContain('wait 7s');
});
