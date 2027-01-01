// Pages shown when something is wrong. They are plain HTML outside the app, so
// they also work when the app itself has stopped.
const playwright = require('playwright/test');
const { test, expect, open } = require('../support');

test('an unknown address leads back to the bench', async ({ page }) => {
  await open(page, '/nope');
  await expect(page.locator('.screen')).toContainText('Page not found');
  await page.click('.screen >> text=Go to the bench');
  await expect(page).toHaveURL(/:\d+\/$/);
});

test('search works on top of the not-found page', async ({ page }) => {
  await open(page, '/subsystem/XYZ');
  await page.click('.screen >> text=Search');
  await page.fill('.palette input', 'battery temp');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/BAT_TEMP/);
});

test('a crash is explained over whatever was open', async ({ page }) => {
  await open(page, '/');
  await page.evaluate(() => window.firstbeepProblem('crash', 'panicked at src/x.rs:1:1'));
  await expect(page.locator('#problem h1')).toContainText('stopped working');
});

// The failed download is logged as an error, which is expected here.
playwright.test('a failed download is explained', async ({ page }) => {
  await page.route('**/*.wasm', (route) => route.abort());
  await page.goto('/');
  await playwright.expect(page.locator('#problem h1')).toBeVisible();
});
