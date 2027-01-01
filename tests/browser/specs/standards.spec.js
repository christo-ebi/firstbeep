// Every page has to work in every packet standard.
const { test, expect, open, withSettings, command, hold, expectNoSidewaysScroll, PHONE } = require('../support');

const PAGES = ['/', '/subsystem/EPS', '/subsystem/EPS?tab=commands', '/telemetry', '/compare?p=EPS.BUS_V,COM.RSSI',
  '/commands', '/runsheets', '/events', '/packets', '/traffic', '/traffic?view=plan', '/tests'];

for (const [standard, address, result] of [
  ['pus', 'APID 0x101', 'Completed in'],
  ['cfs', 'MID 0x1901', 'Accepted. Completion is not reported'],
  ['fprime', 'base ID 0x1000', 'Completed in'],
]) {
  test.describe(standard, () => {
    test.beforeEach(async ({ page }) => withSettings(page, { standard }));

    test('shows live data on every page', async ({ page }) => {
      for (const path of PAGES) await open(page, path);
      await open(page, '/subsystem/EPS');
      await expect(page.locator('.subsystem-head')).toContainText(address);
      await expect(page.locator('.chart-head .hero strong')).not.toHaveText('—');
      await page.setViewportSize(PHONE);
      for (const path of ['/subsystem/EPS', '/commands', '/packets']) {
        await open(page, path);
        await expectNoSidewaysScroll(page);
      }
    });

    test('reports on a command as far as it can', async ({ page }) => {
      await open(page, '/');
      await command(page, 'EPS.SET_HEATER state=ON');
      await expect(page.locator('.last')).toContainText(result);
    });

    test('says whether telemetry was checked for damage', async ({ page }) => {
      await open(page, '/packets');
      await page.click('.pills >> text=Telemetry');
      await expect(page.locator('.inspector .hex')).toBeVisible();
      await expect(page.locator('.inspector .unchecked')).toHaveCount(standard === 'pus' ? 0 : 1);
    });

    test('shows only the command steps the standard has', async ({ page }) => {
      const steps = { pus: ['Accepted', 'Started', 'Progress', 'Completed'], cfs: ['Accepted'],
        fprime: ['Dispatched', 'Completed'] }[standard];
      await open(page, '/subsystem/EPS');
      await command(page, 'EPS.SET_HEATER state=ON');
      await expect(page.locator('.last')).toContainText(result);
      await expect(page.locator('.last .dots i')).toHaveCount(steps.length);
      await expect(page.locator('.verify .labels span')).toHaveText([...steps].reverse());
      await open(page, '/commands');
      await page.click('.form .send');
      await expect(page.locator('.journey li b')).toHaveText(steps);
      const best = standard === 'cfs' ? 'accepted' : 'completed';
      await expect(page.locator('.reports .legend')).toContainText(best);
      if (standard === 'cfs') await expect(page.locator('.reports .legend')).not.toContainText('completed');
      await page.click('.reports .help');
      const help = page.locator('#help-reports');
      const note = { pus: 'asks for it', cfs: 'command counter went up', fprime: 'OpCodeDispatched' }[standard];
      await expect(help).toContainText(note);
      if (standard !== 'pus') await expect(page.locator('.journey')).not.toContainText('Not asked for');
    });

    test('ranks events as the standard does', async ({ page }) => {
      const { chip, help, filters } = {
        pus: { chip: 'Info', help: 'TM[5,4]', filters: ['All', 'High', 'Medium', 'Low', 'Info', 'Alarm', 'Warning', 'Recovered'] },
        cfs: { chip: 'Information', help: 'cFE event type 4',
          filters: ['All', 'Critical', 'Error', 'Information', 'Alarm', 'Warning', 'Recovered'] },
        fprime: { chip: 'ACTIVITY_HI', help: 'WARNING_HI',
          filters: ['All', 'FATAL', 'WARNING_HI', 'WARNING_LO', 'ACTIVITY', 'Alarm', 'Warning', 'Recovered'] },
      }[standard];
      await open(page, '/events');
      await expect(page.locator('.event', { hasText: 'Battery heater switched' }).first()).toContainText(chip);
      const buttons = page.locator('.event-filters .levels button');
      await expect(buttons).toHaveText(filters.map((name) => new RegExp(`^${name} \\d+$`)));
      const tops = await buttons.evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().top)));
      expect(new Set(tops).size, 'the severity filters share one line').toBe(1);
      for (const size of [PHONE, { width: 1440, height: 1000 }]) {
        await page.setViewportSize(size);
        // Polled, because the layout follows the new size a moment later.
        await expect.poll(async () => {
          const mark = await page.locator('.event-filters .help').boundingBox();
          return [Math.round(mark.width), Math.round(mark.height)];
        }, `the ? is small and round at ${size.width}`).toEqual([18, 18]);
      }
      await page.click('.event-filters .help');
      await expect(page.locator('#help-events')).toContainText(help);
      await page.keyboard.press('Escape');
      // The ground's own checks are told apart from the subsystem's events.
      await buttons.filter({ hasText: 'Alarm' }).click();
      const rows = page.locator('.events .event');
      await expect(rows.first()).toContainText('Ground check');
      await expect(rows.filter({ hasText: 'On board' })).toHaveCount(0);
      await expect(rows.first().locator('.chip.outline')).toHaveText('Alarm');
    });

    test('says why a command was refused', async ({ page }) => {
      await open(page, '/');
      await page.fill('#cmd', 'OBC.SET_MODE mode=SAFE');
      await hold(page, '.cmdbox .send');
      await page.waitForTimeout(3000);
      await command(page, 'ADC.SET_WHEEL_SPEED speed=100');
      await expect(page.locator('.last.alarm')).toBeVisible();
      await expect(page.locator('.event', { hasText: 'rejected: Not allowed while' }).first()).toBeVisible();
    });
  });
}

test('only PUS offers time tags and acknowledgement', async ({ page }) => {
  await open(page, '/commands');
  await expect(page.locator('.schedule')).toBeVisible();
  await expect(page.locator('.form')).toContainText('Reports to ask for');
  await page.evaluate(() => localStorage.setItem('gl.standard', 'cfs'));
  await open(page, '/commands');
  await expect(page.locator('.schedule')).toHaveCount(0);
  await expect(page.locator('.form')).not.toContainText('Reports to ask for');
  await expect(page.locator('.form .tag').first()).toContainText('MID 0x1901 FC 2');
});
