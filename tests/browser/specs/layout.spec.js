const { test, open, withSettings, expectNoSidewaysScroll, PHONE } = require('../support');

const PAGES = ['/', '/subsystem/EPS', '/subsystem/EPS?tab=commands', '/telemetry', '/compare?p=EPS.BUS_V,COM.RSSI',
  '/commands', '/runsheets', '/events', '/packets', '/traffic', '/traffic?view=plan', '/tests', '/subsystem/XYZ'];

const SCREENS = [
  { name: 'phone', size: PHONE, theme: 'dark' },
  { name: 'phone, large text', size: PHONE, theme: 'light', scale: 125, text: 130 },
  { name: 'tablet', size: { width: 820, height: 1180 }, theme: 'light' },
  { name: 'laptop', size: { width: 1440, height: 900 }, theme: 'dark', scale: 150, text: 130 },
  { name: 'wall TV', size: { width: 1920, height: 1080 }, theme: 'dark', scale: 200 },
];

for (const screen of SCREENS) {
  test(`every page fits a ${screen.name}`, async ({ page }) => {
    await page.setViewportSize(screen.size);
    await withSettings(page, { theme: screen.theme, scale: screen.scale || 100, text: screen.text || 100 });
    for (const address of PAGES) {
      await open(page, address);
      await expectNoSidewaysScroll(page);
    }
  });
}

test('the command form fits a phone with every option open', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/commands');
  await page.click('.form .seg >> text=At a time');
  await page.click('.form .seg >> text=Choose');
  await expectNoSidewaysScroll(page);
});
