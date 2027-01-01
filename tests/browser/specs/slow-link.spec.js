// The screens behind a bad network: what is live comes first, nothing old looks
// live, and the user is told what is wrong.
const base = require('../bench').test;
const { badLink } = require('../bad-link');
const { expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const test = base.extend({
  link: async ({ bench }, use) => {
    const link = await badLink(Number(new URL(bench.address).port));
    await use(link);
    link.close();
  },
});

const banner = (page) => page.locator('.link-banner');
const chip = (page) => page.locator('.link-chip');
const note = (page) => page.locator('#boot-note');
const clockOf = (page) => page.locator('.top time').textContent();
const seconds = (text) => /(\d+):(\d+):(\d+)/.exec(text).slice(1).reduce((sum, n) => sum * 60 + Number(n), 0);

/** Enough records that they do not all come at once. */
async function fillRecording(bench, count) {
  for (let i = 0; i < count; i += 1) {
    bench.telemetry(Buffer.from([0x0F, 0xFF, 0xC0, 0, 0, 0, i % 256]));
    if (i % 40 === 0) await new Promise((resolve) => { setTimeout(resolve, 5); });
  }
}

test('a connection that breaks while loading is opened again', async ({ browser, bench, link }) => {
  link.onData = (connection) => {
    if (connection.path === '/link' && connection.number <= 2 && connection.bytes > 500) connection.cut();
  };
  const page = await browser.newPage({ baseURL: link.address, viewport: PHONE });
  await open(page, '/subsystem/EPS');
  await expect(chip(page)).toContainText('Live');
  await expect(page.locator('.chart-head .hero strong')).toHaveText(/\d/);
  await expect(banner(page)).toHaveCount(0);
  expect(link.connections.filter((c) => c.path === '/link').length).toBe(3);
});

test('late data is not taken for live, and commands are refused', async ({ browser, bench, link }) => {
  const page = await browser.newPage({ baseURL: link.address, viewport: PHONE });
  await open(page, '/subsystem/EPS');
  await expect(chip(page)).toContainText('Live');
  // Falls behind by and by, so that there is never a silence.
  for (let late = 0; late <= 9000; late += 300) {
    link.late = late;
    await page.waitForTimeout(400);
  }
  await expect(banner(page)).toContainText('What you see is old');
  await expect(page.locator('.link-age')).toHaveText(/^\d+ s late$/);
  await expect(chip(page)).toContainText('Too late');
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'true');
  await expectNoSidewaysScroll(page);
  // The clock is still right.
  const now = new Date();
  expect(Math.abs(seconds(await clockOf(page)) - seconds(now.toISOString().slice(11, 19)))).toBeLessThanOrEqual(1);
  await command(page, 'EPS.PING');
  await expect(page.locator('.last')).toContainText('Not sent. The values on this screen are');
  link.late = 0;
  await expect(banner(page)).toHaveCount(0, { timeout: 20_000 });
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'false');
  await command(page, 'EPS.PING');
  await expect(page.locator('.last')).toContainText('Completed in');
  // Late is not lost.
  await expect(page.locator('.app-row').first()).toContainText(', 0 missing');
});

test('a dead connection is replaced, and a slow one is kept', async ({ browser, bench, link }) => {
  const page = await browser.newPage({ baseURL: link.address });
  await open(page, '/subsystem/EPS');
  await expect(chip(page)).toContainText('Live');
  const links = () => link.connections.filter((c) => c.path === '/link');
  // Silent for a while, then it goes on.
  link.isMute = (connection) => connection.path === '/link';
  await expect(banner(page)).toContainText('The network is silent or very slow');
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'true');
  link.isMute = () => false;
  await expect(banner(page)).toHaveCount(0);
  // Silent for good. Another one is opened and used.
  const dead = links().length;
  link.isMute = (connection) => connection.path === '/link' && connection.number <= dead;
  await expect(banner(page)).toContainText('The network is silent or very slow');
  await expect(banner(page)).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('.toast')).toContainText('Connected again after');
  expect(links().length).toBe(dead + 1);
  await expect(page.locator('.app-row').first()).toContainText(', 0 missing');
});

test('live values come first, and the rest is loaded behind them', async ({ browser, bench, link }) => {
  const early = await browser.newPage({ baseURL: bench.address });
  await open(early, '/');
  await command(early, 'EPS.PING');
  await expect(early.locator('.last')).toContainText('Completed in');
  await early.close();
  await fillRecording(bench, 9000);
  const page = await browser.newPage({ baseURL: link.address });
  // The app itself is quick, what follows is not.
  link.onData = (connection) => { if (connection.path === '/link') link.rate = 7_000; };
  await open(page, '/subsystem/EPS');
  await expect(banner(page)).toContainText('Loading earlier data');
  await expect(chip(page)).toContainText(/Live|Slow network/);
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'false');
  // What is sent now must still be known when the whole session is there.
  await command(page, 'EPS.SET_HEATER state=ON');
  await expect(page.locator('.last')).toContainText('Completed in', { timeout: 15_000 });
  link.rate = Infinity;
  await expect(banner(page)).toHaveCount(0, { timeout: 20_000 });
  await expect(page.locator('.last')).toContainText('EPS.SET_HEATER state=ON');
  // The first one is from before this page was opened.
  await page.evaluate(() => document.querySelector('a[href="/commands"]').click());
  await expect(page.locator('.wf-row')).toHaveCount(2);
});

test('the loading screen tells how far it is, and does not hang', async ({ browser, bench, link }) => {
  const page = await browser.newPage({ baseURL: link.address, viewport: PHONE });
  // The app comes slowly at first, then stops halfway without a word.
  let stopped = false;
  link.onData = (connection) => {
    if (connection.path.endsWith('.wasm') && connection.number === 1) {
      link.rate = 1_000_000;
      stopped = stopped || connection.bytes > 2_500_000;
    }
  };
  link.isMute = (connection) => stopped && connection.path.endsWith('.wasm') && connection.number === 1;
  await page.goto('/');
  await expect(note(page)).toHaveText(/Loading FirstBeep, [3-9]\d %/, { timeout: 20_000 });
  await expect(note(page)).toHaveText('The network is slow. Still loading', { timeout: 20_000 });
  link.rate = Infinity;
  await expect(page.locator('.page')).toBeVisible({ timeout: 40_000 });
  await expect(chip(page)).toContainText('Live');
});
