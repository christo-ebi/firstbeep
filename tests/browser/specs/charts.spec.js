const { test, expect, open, command, chartBox } = require('../support');

const when = (page) => page.innerText('.when');

/** Seconds shown, read from the text above the chart, or 'live'. */
async function shownSpan(page) {
  const times = (await when(page)).match(/(\d+):(\d+):(\d+) to (\d+):(\d+):(\d+)/);
  if (!times) return 'live';
  const [h1, m1, s1, h2, m2, s2] = times.slice(1).map(Number);
  return (h2 - h1) * 3600 + (m2 - m1) * 60 + (s2 - s1);
}

test('zooms by dragging, wheel and buttons, and returns to live', async ({ page }) => {
  await open(page, '/subsystem/COM');
  const box = await chartBox(page);
  const y = box.y + 180;
  await page.mouse.move(box.x + 200, y);
  await page.mouse.down();
  await page.mouse.move(box.x + 450, y, { steps: 6 });
  await page.mouse.up();
  const dragged = await shownSpan(page);
  expect(dragged).toBeGreaterThan(60);

  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -240);
  await page.keyboard.up('Control');
  await expect.poll(() => shownSpan(page)).toBeLessThan(dragged);

  const before = await when(page);
  await page.click('[aria-label="Earlier"]');
  await expect.poll(() => when(page)).not.toBe(before);

  await page.mouse.dblclick(box.x + 300, y);
  await expect.poll(() => shownSpan(page)).toBe('live');
});

test('can be read with the keyboard', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await chartBox(page);
  await page.focus('.plot canvas');
  await page.keyboard.press('ArrowLeft');
  await expect(page.locator('.tip')).toBeVisible();
});

test('compares parameters of several subsystems, stacked and overlaid', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await page.click('button:has-text("Compare"):not(.nav)');
  await page.click('.pick:has-text("Core temperature")');
  await page.click('.pick:has-text("Amplifier")');
  await page.keyboard.press('Escape');
  await expect(page.locator('.plot')).toHaveCount(3);
  await page.click('text=Overlaid');
  await expect(page.locator('.plot')).toHaveCount(1);
  await page.click('text=Open in Compare');
  await expect(page).toHaveURL(/\/compare\?p=/);
});

test('jumps to a time that is typed, and the address keeps it', async ({ page }) => {
  await open(page, '/compare?p=EPS.BAT_TEMP,COM.RSSI');
  await page.click('button:has-text("Go to time")');
  await page.fill('.time-pop input', '99:99');
  await page.press('.time-pop input', 'Enter');
  await expect(page.locator('.time-pop small[role]')).toContainText('Type a time such as');
  await page.fill('.time-pop input', '10m ago');
  await page.press('.time-pop input', 'Enter');
  await expect(page).toHaveURL(/[?&]t=\d+/);
  await page.click('[aria-label="Go live"]');
  await expect(page).not.toHaveURL(/[?&]t=/);
});

test('the time of an event opens the chart at that moment', async ({ page }) => {
  await open(page, '/events');
  await page.locator('.event:has-text("outside its warning") .time-link').first().click();
  await expect(page).toHaveURL(/\/subsystem\/\w+\?p=\w+&t=\d+/);
  await page.click('[aria-label="Back"]');
  await expect(page).toHaveURL(/\/events$/);
});

test('event marks can be chosen and the choice is kept', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BUS_V');
  const menu = page.locator('button[popovertarget=marks-menu]');
  await menu.click();
  await page.click('.marks-pop >> text=None');
  await page.click('.pick:has-text("Commands")');
  await page.keyboard.press('Escape');
  await expect(menu).toContainText('off');
  await page.reload();
  await expect(menu).toContainText('off');
});

test('events of subsystems and ground checks are marked apart', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BUS_V');
  const menu = page.locator('button[popovertarget=marks-menu]');
  const legend = page.locator('.bars-legend');
  await menu.click();
  await expect(page.locator('.marks-pop [aria-label="On board"] .pick')).toHaveText([/^High/, /^Medium/, /^Low/, /^Info/]);
  const checks = page.locator('.marks-pop [aria-label="Ground checks"] .pick');
  await expect(checks).toHaveText([/^Alarm/, /^Warning/, /^Recovered/]);
  const symbols = await page.locator('.marks-pop .sev').evaluateAll((all) => all.map((e) => e.innerHTML));
  expect(new Set(symbols).size, 'each kind has a symbol of its own').toBe(7);
  await page.click('.marks-pop >> text=None');
  await checks.first().click();
  await expect(menu).toContainText('1');
  await expect(legend).toContainText('Alarm ground check');
  await expect(legend).not.toContainText('High event');
  await page.click('.marks-pop .seg >> text=All');
  await expect(menu).toContainText('all');
});

test('a note shows on the chart where it was written', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await page.click('.ranges button');
  await command(page, 'note swapped harness');
  await page.waitForTimeout(6000); // lets the note move away from the edge
  const box = await chartBox(page);
  const tip = page.locator('.tip');
  let found = false;
  for (let x = 0.78; x < 0.99 && !found; x += 0.005) {
    await page.mouse.move(box.x + box.width * x, box.y + 200);
    found = (await tip.count()) > 0 && (await tip.innerText()).includes('Note: swapped harness');
  }
  expect(found).toBe(true);
});

test('a simulated problem turns the chart red', async ({ page }) => {
  await open(page, '/');
  await page.click('.chip.sim');
  await page.click('.sim-pop summary >> text=Trouble on board');
  await page.click('.sim-pop a:has-text("Wheel spins too fast")');
  await expect(page.locator('.chart-head .chip.alarm')).toBeVisible({ timeout: 40_000 });
});
