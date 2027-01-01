// What FirstBeep listens on, as the recorder really does it.
const dgram = require('dgram');
const fs = require('fs');
const { test } = require('../bench');
const { expect, open, expectNoSidewaysScroll, PHONE } = require('../support');

const card = (page) => page.locator('.interface');
const count = (page, name) => card(page).locator('.stats div', { hasText: name }).locator('dd');

test('says which port, network and address are in use, and what arrives', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(page, '/');
  await page.locator('.link-chip').click();
  await page.locator('.link-pop').getByRole('link', { name: 'Interfaces' }).click();
  await expect(card(page)).toHaveCount(1);
  await expect(card(page)).toContainText('Receiving');
  await expect(card(page).locator('.way').first()).toContainText(/UDP port \d+only from 127\.0\.0\.1/);
  await expect(card(page).locator('.way').last()).toContainText(/127\.0\.0\.1:\d+through lo/);
  await expect(card(page).locator('.networks li.leading')).toContainText('127.0.0.1');
  await expectNoSidewaysScroll(page);

  // The bench starts the recorder with other ports than the mission file has.
  const before = Number(await count(page, 'received').textContent());
  await expect.poll(async () => Number(await count(page, 'received').textContent())).toBeGreaterThan(before);
  // From another address, which is ignored and counted.
  const port = Number((await card(page).locator('.way strong').first().textContent()).replace(/\D/g, ''));
  const other = dgram.createSocket('udp4');
  await new Promise((done) => other.bind(0, '127.0.0.2', done));
  await new Promise((done) => other.send('hello', port, '127.0.0.1', done));
  other.close();
  await expect(count(page, 'other addresses')).toHaveText('1');

  await bench.kill('simulator');
  await expect(card(page)).toContainText('Silent', { timeout: 15000 });
  await bench.kill('recorder');
  await expect(page.locator('main')).toContainText('The recorder is not running, so nothing is listened on');
});

test('says when the mission file wants something else', async ({ browser, bench }) => {
  const text = fs.readFileSync(bench.mission, 'utf8');
  const link = 'link "udp" ip="10.1.2.3" tm-port=7001 tc-port=7002\n';
  fs.writeFileSync(bench.mission, text.replace(/^(mission "Pip-1"[^{]*\{)/m, `$1\n    ${link}`));
  await bench.kill('server');
  await bench.run('server');
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/interfaces');
  await expect(card(page).locator('.banner')).toContainText('10.1.2.3, telemetry port 7001, command port 7002');
});
