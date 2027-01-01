const { test, expect, open, PHONE } = require('../support');

const sidebarWidth = (page) => page.locator('.sidebar').evaluate((e) => e.offsetWidth);

test('the sidebar opens while pointed at and can be kept open', async ({ page }) => {
  await open(page, '/');
  const narrow = 60;
  await expect.poll(() => sidebarWidth(page)).toBe(narrow);
  await page.mouse.move(30, 300);
  await expect.poll(() => sidebarWidth(page)).toBeGreaterThan(narrow + 100);
  await page.click('[aria-label="Keep sidebar open"]');
  await page.mouse.move(800, 400);
  await page.reload();
  await expect.poll(() => sidebarWidth(page)).toBeGreaterThan(narrow + 100);
  await page.keyboard.press('Control+b');
  await expect.poll(() => sidebarWidth(page)).toBe(narrow);
});

test('search opens parameters and prepares commands', async ({ page }) => {
  await open(page, '/events');
  await page.keyboard.press('Control+k');
  await page.fill('.palette input', 'battery temp');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/subsystem\/EPS\?p=BAT_TEMP/);
});

test('a whole telemetry row can be clicked, and Back returns', async ({ page }) => {
  await open(page, '/telemetry');
  const row = await page.locator('tbody tr').nth(2).boundingBox();
  await page.mouse.click(row.x + row.width - 30, row.y + 8);
  await expect(page).toHaveURL(/\/subsystem\//);
  await page.click('[aria-label="Back"]');
  await expect(page).toHaveURL(/\/telemetry$/);
});

test('the scroll buttons reach both ends', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await page.click('[aria-label="Scroll to bottom"]');
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(100);
  await page.click('[aria-label="Scroll to top"]');
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
});

test('the phone menu opens and closes', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/');
  await page.click('.bottom button');
  await expect(page.locator('.sidebar')).toBeVisible();
  await page.click('[aria-label="Close menu"]');
  await expect(page.locator('.sidebar')).toBeHidden();
});

test('settings are kept after a reload', async ({ page }) => {
  await open(page, '/');
  await page.click('.nav.foot');
  await page.click('.dialog >> text=Light');
  await page.click('[aria-label="Larger"]');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  const style = await page.getAttribute('html', 'style');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect(page.locator('html')).toHaveAttribute('style', style);
});
