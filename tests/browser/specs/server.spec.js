// The screens with a real server, recorder and link.
const { test } = require('../bench');
const { expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const hero = (page) => page.locator('.chart-head .hero strong');
const banner = (page) => page.locator('.link-banner');

test('two screens show the same link, and each other\'s commands', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(one, '/subsystem/EPS?p=BUS_V');
  await open(two, '/commands');
  await expect(hero(one)).toHaveText(/2[78]\.\d\d/);
  await expect(one.locator('.link-chip')).toContainText('Live');
  await expect(one.locator('.chip.sim')).toHaveCount(0);
  await expect(banner(one)).toHaveCount(0);
  await command(one, 'EPS.SET_HEATER state=ON');
  await expect(one.locator('.last')).toContainText('Completed in');
  await expect(two.locator('.journey')).toContainText('EPS.SET_HEATER state=ON');
  await expect(two.locator('.journey .outcome')).toContainText('Completed in');
  await expectNoSidewaysScroll(two);
  // One command, not one for each screen.
  await open(one, '/commands');
  await expect(one.locator('.journey')).toContainText('EPS.SET_HEATER');
  await expect(one.locator('.wf-row')).toHaveCount(1);
});

test('without the server nothing looks live, and afterwards nothing is missing', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/packets');
  await page.click('.pills >> text=EPS');
  await bench.kill('server');
  await expect(banner(page)).toContainText('No connection to the server');
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'true');
  await expect(page.locator('.link-chip')).toContainText('Not live');
  await page.waitForTimeout(3000);
  await bench.run('server');
  await expect(banner(page)).toHaveCount(0);
  await expect(page.locator('html')).toHaveAttribute('data-stale', 'false');
  // What came meanwhile was recorded, and is here now: no gap in the chart. The
  // simulator damages a packet now and then.
  await page.evaluate(() => document.querySelector('a[href="/subsystem/EPS"]').click());
  await expect(page.locator('.app-row').first()).toContainText(', 0 missing');
  await expect(hero(page)).toHaveText(/\d/);
});

test('says when nothing is recorded, and refuses to send', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/subsystem/EPS');
  await bench.kill('recorder');
  await expect(banner(page)).toContainText('The recorder is not running');
  await command(page, 'EPS.PING');
  await expect(page.locator('.last')).toContainText('Not sent. The recorder is not running');
  await bench.run('recorder');
  await expect(banner(page)).toHaveCount(0);
  await command(page, 'EPS.PING');
  await expect(page.locator('.last')).toContainText('Completed in');
});

test('a recording can be looked at again, and is not taken for the present', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/');
  await command(page, 'note before the test');
  await command(page, 'EPS.SET_HEATER state=ON');
  await expect(page.locator('.last')).toContainText('Completed in');
  await open(page, '/recordings');
  await page.click('.present [title^="Download"]');
  await page.click('.recording-menu .parts button');
  await page.waitForSelector('#boot', { state: 'detached' });
  await expect(banner(page)).toContainText('Nothing here is live');
  await open(page, '/commands');
  await expect(page.locator('.journey')).toContainText('EPS.SET_HEATER state=ON');
  await expect(page.locator('.form .send')).toBeDisabled();
  await expect(page.locator('.form .view-only')).toContainText('This is a recording');
  const clock = page.locator('.top time');
  const before = await clock.textContent();
  await page.waitForTimeout(1500);
  expect(await clock.textContent()).toBe(before);
  await page.click('text=Back to now');
  await page.waitForSelector('#boot', { state: 'detached' });
  await expect(page.locator('.link-chip')).toContainText('Live');
});

test('waits for a server that starts late, and never shows the simulator instead', async ({ browser, bench }) => {
  await bench.kill('recorder');
  await bench.kill('server');
  await bench.run('recorder');
  await bench.run('server');
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/telemetry');
  await expect(page.locator('.link-chip')).toContainText('Live');
  await expect(page.locator('.chip.sim')).toHaveCount(0);
});

test('a test script runs for everyone, and its result stays', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(one, '/tests');
  await open(two, '/tests');
  const card = (page) => page.locator('.card.run').first();
  await expect(card(one)).toContainText('the heater draws current');
  await one.waitForTimeout(6000); // The first housekeeping, which tells the current.
  await card(one).getByRole('button', { name: 'Run test' }).click();
  await expect(card(one).getByRole('button', { name: 'Stop' })).toBeVisible();
  await expect(card(two)).toContainText('Send EPS.SET_HEATER state=ON');
  await expect(card(two).locator('.verdict')).toContainText('Passed in', { timeout: 30000 });
  await expectNoSidewaysScroll(two);
  // Still there for someone who comes later.
  await open(one, '/tests');
  await expect(one.locator('table.grid').first()).toContainText('test_heater_draws_current');
  await expect(card(one)).toHaveClass(/pass/);
});

test('a test can be stopped, and tidies up', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/tests');
  const card = page.locator('.card.run').first();
  await page.waitForTimeout(6000);
  await card.getByRole('button', { name: 'Run test' }).click();
  await expect(card).toContainText('Send EPS.SET_HEATER state=ON');
  await card.getByRole('button', { name: 'Stop' }).click();
  await expect(card).toContainText('Tidying up');
  await expect(card.locator('.verdict')).toContainText('Stopped by a person', { timeout: 30000 });
});

test('what a test will do can be read before it runs', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address });
  await open(page, '/tests');
  const group = page.locator('.test-group').first();
  await expect(group).toContainText('0 of 2 passed');
  await group.locator('.proc').nth(1).click();
  const card = page.locator('.card.run').first();
  await expect(card).toContainText('the heater can be switched off');
  const steps = card.locator('.plan-steps').first().locator('.step');
  await expect(steps).toHaveCount(3);
  await expect(steps.nth(1)).toContainText('Send EPS.SET_HEATER state=OFF');
  await expect(steps.nth(2)).toContainText('Expect EPS.HEATER equal to OFF');
  await expect(card).toContainText('Afterwards, however it ends');
  await expect(card.getByRole('button', { name: 'Last run' })).toHaveCount(0);
  await card.getByRole('button', { name: 'Script' }).click();
  await expect(card.locator('.script li').first()).toHaveText('def test_heater_goes_off():');
  // Once it runs, what comes of it is shown.
  await card.getByRole('button', { name: 'Run test' }).click();
  await expect(card.locator('.verdict')).toContainText('Passed in', { timeout: 30000 });
  await expect(group).toContainText('1 of 2 passed');
  await card.getByRole('button', { name: 'Steps' }).click();
  await expect(steps).toHaveCount(3);
});

test('on a phone, a chosen test comes into sight', async ({ browser, bench }) => {
  const page = await browser.newPage({ baseURL: bench.address, viewport: PHONE });
  await open(page, '/tests');
  await page.locator('.test-group .proc').nth(1).click();
  const card = page.locator('.card.run').first();
  await expect(card).toContainText('the heater can be switched off');
  await expect(card.locator('h2')).toBeInViewport();
  await expectNoSidewaysScroll(page);
});
