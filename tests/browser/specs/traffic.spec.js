const { test, expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const rows = (page) => page.locator('.traffic-table tbody tr');
const figure = (page, label) => page.locator('.figure', { hasText: label }).locator('strong');

/** `3.42 kbit/s` as 3420. */
function bits(text) {
  const [, number, unit] = text.match(/([\d.]+) (M|k)?bit\/s/);
  return Number(number) * { M: 1e6, k: 1e3 }[unit || ''] || Number(number);
}

test('shows who uses the downlink, with its overhead', async ({ page }) => {
  await open(page, '/traffic');
  await expect(rows(page).first()).toContainText('Raw sensor samples');
  await expect(rows(page).first()).toContainText('TM[3,25] SID 3');
  await expect(figure(page, 'Overhead')).toHaveText(/^\d+%$/);
  await expect(page.locator('.bar-slot .layer').first()).toBeVisible();

  // The rows add up to the total above them.
  const total = bits(await figure(page, 'Average rate').innerText());
  const rates = await page.locator('.traffic-table tbody td:nth-child(2)').allInnerTexts();
  const sum = rates.map(bits).reduce((a, b) => a + b, 0);
  expect(Math.abs(sum / total - 1)).toBeLessThan(0.03);
});

test('adds up by subsystem and app, and narrows to one', async ({ page }) => {
  await open(page, '/traffic');
  await page.click('[aria-label="Group by"] >> text=Subsystem');
  await expect(rows(page).first()).toContainText('Attitude Control');
  await page.click('.pills >> text=EPS');
  await expect(rows(page)).toHaveCount(1);
  await page.click('[aria-label="Group by"] >> text=App');
  await expect(rows(page)).toHaveCount(2);
  await expect(page.locator('.traffic-chart .legend')).toContainText('Battery manager');
});

test('explains where the bytes of a message go', async ({ page }) => {
  await open(page, '/traffic');
  await page.fill('.table-tools input', '0x101 report 1');
  await rows(page).first().click();
  const details = page.locator('.traffic-details');
  await expect(details).toContainText('Overhead 24 B of 48 B, 50%');
  await expect(details).toContainText('NASA cFS');
  await details.locator('text=Show the latest packet').click();
  await expect(page.locator('.inspector h2')).toHaveText('Housekeeping report 1');
});

test('sorts, and reads a bar', async ({ page }) => {
  await open(page, '/traffic');
  await page.click('.sort:has-text("Overhead")');
  await expect(page.locator('th[aria-sort=descending]')).toContainText('Overhead');
  await page.locator('.bar-slot').nth(5).hover();
  await expect(page.locator('.bars-plot .tip')).toContainText('Total');
});

test('counts commands on the uplink', async ({ page }) => {
  await open(page, '/');
  await command(page, 'THM.PING');
  await page.click('.sidebar a[href="/traffic"]');
  await page.click('text=Uplink (TC)');
  await rows(page).filter({ hasText: 'THM.PING' }).click();
  await expect(page.locator('.traffic-details')).toContainText('is sent as 34 bytes');
});

test('compares with a snapshot', async ({ page }) => {
  await open(page, '/traffic');
  await page.click('button:has-text("Snapshot")');
  await expect(page.locator('.traffic-table th').last()).toHaveText('Change');
  await expect(rows(page).first().locator('td').last()).toHaveText(/same|[+−]/);
});

test('exports what is shown', async ({ page }) => {
  await open(page, '/traffic');
  const file = decodeURIComponent(await page.getAttribute('.table-tools a', 'href'));
  expect(file).toContain('bit_per_s');
  expect(file).toContain('Raw sensor samples');
});

test('a plan moves the load at once and can be undone', async ({ page }) => {
  await open(page, '/traffic?view=plan');
  const live = figure(page, 'Sent live');
  const before = bits(await live.innerText());
  const row = page.locator('.plan-table tr', { hasText: 'Raw sensor samples' });
  await row.locator('button:has-text("Store")').click();
  await expect.poll(async () => bits(await live.innerText())).toBeLessThan(before - 2000);
  await expect(page.locator('.plan-summary')).toContainText('MB');
  await row.locator('input').fill('10');
  await row.locator('input').press('Enter');
  await expect(row.locator('td').last()).toHaveText('211 bit/s');
  await page.click('text=Back to the present settings');
  await expect.poll(async () => bits(await live.innerText())).toBe(before);
});

test('a radio link is optional, and its numbers can be changed', async ({ page }) => {
  await open(page, '/traffic?view=plan');
  await expect(page.locator('.link-card')).not.toContainText('Load during contact');
  await page.click('.link-card >> text=CCSDS TM + Reed-Solomon');
  await expect(page.locator('.link-card')).toContainText('1.73 Mbit/s');
  const rate = page.locator('.link-field', { hasText: 'Channel rate' }).locator('input');
  await rate.fill('5');
  await rate.press('Enter');
  await expect(page.locator('.link-card')).toContainText('Does not fit');
  const frame = page.locator('.link-field', { hasText: 'Frame length' }).locator('input');
  await frame.fill('3');
  await frame.press('Enter');
  await expect(page.locator('.link-card')).toContainText('do not fit together');
});

test('says under each bar which commands were sent, without covering it', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/');
  await command(page, 'THM.PING');
  await expect(page.locator('.last')).toContainText('Completed in');
  await open(page, '/traffic');
  const bars = page.locator('.bar-slot');
  const marks = page.locator('.sent-slot');
  await expect(marks.locator('i').first()).toBeVisible();
  expect(await marks.count()).toBe(await bars.count());
  // Right below the bar it belongs to.
  const at = await marks.evaluateAll((all) => all.findIndex((one) => one.querySelector('i')));
  const [bar, mark] = [await bars.nth(at).boundingBox(), await marks.nth(at).boundingBox()];
  expect(Math.abs(bar.x - mark.x)).toBeLessThan(1);
  expect(mark.y).toBeGreaterThanOrEqual(bar.y + bar.height);
  await marks.nth(at).hover();
  await expect(page.locator('.bars-plot .tip .sent-list')).toContainText(/\d command.*\d\d:\d\d:\d\d/);
  await expectNoSidewaysScroll(page);
});

test('the details of a bar are next to it, not on it', async ({ page }) => {
  await open(page, '/traffic');
  const bars = page.locator('.bar-slot');
  for (const at of [0, 12, (await bars.count()) - 1]) {
    await bars.nth(at).hover();
    const [bar, tip] = [await bars.nth(at).boundingBox(), await page.locator('.bars-plot .tip').boundingBox()];
    expect(tip.x > bar.x + bar.width / 2 || tip.x + tip.width < bar.x + bar.width / 2, `bar ${at}`).toBe(true);
  }
});

test('goes back in time, and the whole page follows', async ({ page }) => {
  await open(page, '/traffic');
  const button = (name) => page.locator('.time-buttons').getByRole('button', { name, exact: true });
  const notLive = page.locator('.not-live');
  const firstTime = () => page.locator('.bars-times span').first().innerText();
  await expect(button('Later')).toBeDisabled();
  await expect(notLive).toHaveCount(0);
  const before = await firstTime();
  for (let i = 0; i < 4; i += 1) await button('Earlier').click();
  await expect(notLive).toContainText(/Not live\d\d:\d\d:\d\d to \d\d:\d\d:\d\d UTC/);
  expect(await firstTime()).not.toBe(before);
  // It stands still, although telemetry goes on.
  const figures = await page.locator('.traffic-totals').innerText();
  await page.waitForTimeout(2500);
  expect(await page.locator('.traffic-totals').innerText()).toBe(figures);
  await button('Zoom out').click();
  await expect(page.locator('.filters .seg button.on', { hasText: '15 min' })).toBeVisible();
  await expect(notLive).toBeVisible();
  await notLive.getByRole('button', { name: 'Live' }).click();
  await expect(notLive).toHaveCount(0);

  // Dragged to the right, earlier times come into view. To the left, back to now.
  const plot = await page.locator('.bars-plot').boundingBox();
  const drag = async (from, to) => {
    await page.mouse.move(plot.x + plot.width * from, plot.y + 100);
    await page.mouse.down();
    await page.mouse.move(plot.x + plot.width * to, plot.y + 100, { steps: 8 });
    await page.mouse.up();
  };
  await drag(0.3, 0.8);
  await expect(notLive).toBeVisible();
  await expect(page.locator('.bar-slot .layer').first()).toBeVisible();
  await drag(0.9, 0.2);
  await expect(notLive).toHaveCount(0);

  await button('Go to time').click();
  await page.fill('.time-pop input', '30m ago');
  await page.keyboard.press('Enter');
  await expect(notLive).toBeVisible();
  // As far back as there is something, and no further.
  await page.click('.filters >> text=1 hour');
  await expect(async () => {
    if (await button('Earlier').isEnabled()) await button('Earlier').click();
    await expect(button('Earlier')).toBeDisabled({ timeout: 300 });
  }).toPass({ timeout: 5000 });
  await expect(page.locator('.bar-slot .layer').first()).toBeVisible();
});
