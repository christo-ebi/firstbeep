const { test, expect, open, chartBox, expectNoSidewaysScroll, PHONE } = require('../support');

/**
 * Places on the first chart drawn in a colour of the theme, near the packet
 * bars: `--damaged` for damaged packets and `--alarm` for missing ones.
 */
async function marksOf(page, colour) {
  await chartBox(page);
  return page.evaluate((name) => {
    const canvas = document.querySelector('.plot canvas');
    const probe = document.createElement('canvas').getContext('2d');
    probe.fillStyle = getComputedStyle(canvas).getPropertyValue(name).trim();
    probe.fillRect(0, 0, 1, 1);
    const [r, g, b] = probe.getImageData(0, 0, 1, 1).data;

    const em = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const box = canvas.getBoundingClientRect();
    const ratio = devicePixelRatio;
    const top = Math.floor((box.height - 3.6 * em) * ratio);
    const height = Math.floor(2.4 * em * ratio);
    const image = canvas.getContext('2d').getImageData(0, top, canvas.width, height).data;
    const places = [];
    for (let x = 0; x < canvas.width; x++) {
      for (let y = 0; y < height; y++) {
        const i = (y * canvas.width + x) * 4;
        const off = Math.abs(image[i] - r) + Math.abs(image[i + 1] - g) + Math.abs(image[i + 2] - b);
        if (off < 12 && image[i + 3] > 240) {
          places.push({ x: box.left + x / ratio + 1, y: box.top + (top + y) / ratio + 2 });
          break;
        }
      }
    }
    return places;
  }, colour);
}

async function openHour(page, address) {
  await open(page, address);
  await page.locator('button:text-is("1H")').first().click();
}

test('a damaged packet opens from its mark, with its analysis', async ({ page }) => {
  await openHour(page, '/subsystem/EPS?p=BUS_V');
  const marks = await marksOf(page, '--damaged');
  const mark = marks[Math.floor(marks.length / 2)];
  await page.mouse.move(mark.x, mark.y);
  await expect(page.locator('.flaw-tip')).toContainText('damaged packet');
  await page.mouse.click(mark.x, mark.y);
  await expect(page).toHaveURL(/\/packets\?id=\d+/);
  await expect(page.locator('.findings')).toContainText('Where it broke');
  await expect(page.locator('.packets tr.on')).toHaveCount(1);
  await page.click('[aria-label="Back"]');
  await expect(page).toHaveURL(/\/subsystem\/EPS\?p=BUS_V&t=\d+/);
});

test('a missing packet shows its neighbours', async ({ page }) => {
  await openHour(page, '/subsystem/EPS?p=BUS_V');
  const [mark] = await marksOf(page, '--alarm');
  await page.mouse.click(mark.x, mark.y + 2);
  await expect(page.locator('.inspector h2')).toHaveText('Missing packet');
  await expect(page.locator('.inspector')).toContainText('never arrived');
});

test('a mark can be tapped on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await openHour(page, '/subsystem/EPS?p=BUS_V');
  const marks = await marksOf(page, '--damaged');
  const mark = marks[Math.floor(marks.length / 2)];
  await page.touchscreen.tap(mark.x + 6, mark.y);
  await expect(page).toHaveURL(/\/packets\?id=\d+/);
  await context.close();
});

test('a packet that is no longer stored says so', async ({ page }) => {
  await open(page, '/packets?id=999999');
  await expect(page.locator('.damage-note.gap')).toContainText('no longer stored');
});

test('packets can be filtered by app and searched by APID', async ({ page }) => {
  await open(page, '/subsystem/EPS?tab=packets');
  await page.click('.app-pills >> text=Battery manager');
  await expect(page.locator('.packets tbody td:nth-child(3)').first()).toContainText('0x111');
  await open(page, '/telemetry');
  await page.fill('.field-search input', '0x113');
  await expect(page.locator('.tm tbody tr').first()).toBeVisible();
});

/** The packet that is explained: its name and time. */
const explained = (page) => page.locator('.inspector header').innerText();
const waiting = (page) => page.locator('.btn.waiting');
const firstRow = (page) => page.locator('.packets tbody tr').first().getAttribute('data-id');

/** Watches the list for a while: how often it changed, and how far a row was thrown when others came in. */
function watchRows(page, milliseconds) {
  return page.evaluate(async (time) => {
    const rows = () => [...document.querySelectorAll('.packets tbody tr')];
    const places = () => new Map(rows().map((row) => [row.dataset.id, row.getBoundingClientRect().top]));
    let [before, changes, farthest] = [places(), 0, 0];
    let first = rows()[0].dataset.id;
    const end = performance.now() + time;
    while (performance.now() < end) {
      await new Promise(requestAnimationFrame);
      await new Promise((done) => { setTimeout(done); }); // after the frame was drawn
      const now = places();
      if (rows()[0].dataset.id !== first) {
        changes += 1;
        first = rows()[0].dataset.id;
        const old = [...now].find(([id]) => before.has(id));
        if (old) farthest = Math.max(farthest, Math.abs(old[1] - before.get(old[0])) / rows()[0].offsetHeight);
      }
      before = now;
    }
    return { changes, farthest };
  }, milliseconds);
}

test('nothing changes what is explained but the user', async ({ page }) => {
  await open(page, '/packets');
  const before = await explained(page);
  const list = await firstRow(page);
  const { changes } = await watchRows(page, 5000);
  expect(await explained(page)).toBe(before);
  // The list goes on by itself, at most once a second.
  expect(await firstRow(page)).not.toBe(list);
  expect(changes).toBeGreaterThan(1);
  expect(changes).toBeLessThanOrEqual(6);
});

test('new packets glide in instead of jumping', async ({ page }) => {
  await open(page, '/packets');
  const { changes, farthest } = await watchRows(page, 5000);
  expect(changes).toBeGreaterThan(1);
  expect(farthest, 'rows that a row was thrown').toBeLessThan(1.5);
  await expect(page.locator('.packets .scroll')).toHaveClass(/came-/);
});

test('the list waits while someone reads', async ({ page }) => {
  await open(page, '/packets');
  // Both cards begin at the same height.
  const top = (part) => page.locator(part).evaluate((e) => Math.round(e.getBoundingClientRect().top));
  expect(await top('.inspector')).toBe(await top('.packets > .card.flush'));
  // By place, like a person. Aiming at a moving row would scroll the list.
  const { x, y, width } = await page.locator('.packets > .card.flush').boundingBox();
  await page.mouse.move(x + width / 2, y + 150);
  const held = await firstRow(page);
  await expect(waiting(page)).toContainText('new packet', { timeout: 8000 });
  expect(await firstRow(page)).toBe(held);
  await page.mouse.move(900, 70);
  await expect(waiting(page)).toBeHidden();

  // A chosen packet holds the list too, wherever the pointer is.
  await page.mouse.move(x + width / 2, y + 150);
  await page.waitForTimeout(1000); // the last rows have come to rest
  await page.mouse.click(x + width / 2, y + 150);
  await page.waitForTimeout(200); // the details follow a frame later
  const chosen = await explained(page);
  await expect(page.locator('.packets tr.on')).toHaveCount(1);
  await page.mouse.move(900, 70);
  const list = await firstRow(page);
  await page.waitForTimeout(2500);
  expect(await firstRow(page)).toBe(list);

  // Going to the newest leaves it open.
  await waiting(page).click();
  await page.mouse.move(900, 70);
  await expect(waiting(page)).toBeHidden();
  expect(await firstRow(page)).not.toBe(list);
  expect(await explained(page)).toBe(chosen);
});

test('another packet glides in from the side it was on', async ({ page }) => {
  await open(page, '/packets');
  await page.click('text=Pause');
  const row = (n) => page.locator('.packets tbody tr').nth(n);
  await row(1).click();
  await page.waitForTimeout(100); // the details follow a frame later
  await row(3).click();
  await expect(page.locator('.inspector')).toHaveClass(/from-below/);
  await row(1).click();
  await expect(page.locator('.inspector')).toHaveClass(/from-above/);
  const seconds = await page.locator('.inspector .hex').evaluate((e) => parseFloat(getComputedStyle(e).animationDuration));
  expect(seconds).toBeLessThanOrEqual(0.2);
});

test('the list waits further down, and when it is paused', async ({ page }) => {
  await open(page, '/packets');
  await page.locator('.packets .scroll').evaluate((e) => { e.scrollTop = 400; });
  const list = await firstRow(page);
  await expect(waiting(page)).toBeVisible({ timeout: 8000 });
  expect(await firstRow(page)).toBe(list);
  await waiting(page).click();
  await expect.poll(() => page.locator('.packets .scroll').evaluate((e) => e.scrollTop)).toBe(0);
  await page.click('text=Pause');
  const paused = await firstRow(page);
  await page.waitForTimeout(2500);
  expect(await firstRow(page)).toBe(paused);
  await page.click('text=Resume');
  await expect.poll(() => firstRow(page)).not.toBe(paused);
});

test('packets stay calm on a phone and without animations', async ({ browser }) => {
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, isMobile: true, reducedMotion: 'reduce' });
  const page = await context.newPage();
  await open(page, '/packets');
  const before = await explained(page);
  await page.waitForTimeout(2500);
  expect(await explained(page)).toBe(before);
  await page.locator('.packets tbody tr').nth(1).tap();
  const list = await firstRow(page);
  await expect(waiting(page)).toBeVisible({ timeout: 8000 });
  expect(await firstRow(page)).toBe(list);
  await expectNoSidewaysScroll(page);
  await context.close();
});
