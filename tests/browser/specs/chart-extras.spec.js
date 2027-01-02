// What a chart can show beyond the usual, all behind one button.
const { test, expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const more = (page) => page.locator('#more-menu');
const panel = (page, name) => page.locator(`.p-${name}`);

/** Switches something on or off in the menu. */
async function toggle(page, name) {
  await page.getByRole('button', { name: 'More on this chart' }).click();
  await more(page).getByRole('checkbox', { name }).click();
  await page.keyboard.press('Escape');
}

/** Drags over the chart, from one part of its width to another. */
async function drag(page, from, to) {
  const box = await page.locator('.plot canvas').first().boundingBox();
  await page.mouse.move(box.x + box.width * from, box.y + box.height * 0.55);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * to, box.y + box.height * 0.5, { steps: 6 });
  await page.mouse.up();
}

const picture = (page) => page.locator('.plot canvas').first().evaluate((canvas) => canvas.toDataURL().length);

test('a chart looks as always until something is switched on, and then stays so', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BUS_V');
  await expect(page.locator('.chart-panel')).toHaveCount(0);
  await expect(page.locator('.more-btn.used')).toHaveCount(0);
  await toggle(page, /Modes and switches/);
  await toggle(page, /Overview/);
  await expect(page.locator('.more-btn.used')).toBeVisible();
  await expect(panel(page, 'switches')).toContainText('Battery heater');
  await open(page, '/subsystem/OBC');
  await expect(panel(page, 'switches')).toContainText('Software mode');
  await expect(panel(page, 'overview')).toBeVisible();
  // Each panel can be closed where it is.
  await panel(page, 'overview').getByRole('button', { name: 'Close Overview' }).click();
  await panel(page, 'switches').getByRole('button', { name: 'Close Modes and switches' }).click();
  await expect(page.locator('.chart-panel')).toHaveCount(0);
});

test('measures between two marks, with the mouse and with the keyboard', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BAT_TEMP');
  await toggle(page, /Measure/);
  await expect(panel(page, 'measure')).toContainText('Drag over the chart');
  await drag(page, 0.3, 0.6);
  await expect(panel(page, 'measure')).toContainText(/A to B\s*4 min \d+ s/);
  await expect(panel(page, 'measure')).toContainText(/Per minute\s*[+−]?[\d.]+ °C/);
  await expect(page.locator('.brush.ab')).toBeVisible();
  // Dragging has not zoomed.
  await expect(page.locator('.ranges .on')).toHaveText('15m');
  const canvas = page.locator('.plot canvas').first();
  await canvas.focus();
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Enter');
  for (let i = 0; i < 4; i += 1) await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Enter');
  await expect(panel(page, 'measure')).toContainText(/A to B\s*(1 min|\d\d s)/);
  await panel(page, 'measure').getByRole('button', { name: 'Close Measure' }).click();
  await expect(page.locator('.brush.ab')).toHaveCount(0);
  await drag(page, 0.3, 0.6);
  await expect(page.locator('.ranges .on')).toHaveCount(0);
});

test('another limit is tried without changing anything', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BUS_V');
  await toggle(page, /Try a limit/);
  const trial = panel(page, 'trial');
  await expect(trial).toContainText('32.00 V would never have warned');
  await trial.getByRole('button', { name: 'Low' }).click();
  await expect(trial).toContainText(/24\.00 V would have warned (once|\d times)/);
  await trial.getByLabel('Limit as a number').fill('27.9');
  await trial.getByLabel('Limit as a number').press('Enter');
  await expect(trial).toContainText('warning low=27.90');
  await expect(trial).toContainText('The real one, 24.00 V');
});

test('finds a rhythm, and moves through all there is on record', async ({ page }) => {
  await open(page, '/subsystem/ADC?p=RATE_X');
  await toggle(page, /Frequency/);
  await expect(panel(page, 'frequency')).toContainText(/Strongest: every|No rhythm/);
  await expect(panel(page, 'frequency').locator('path').first()).toBeAttached();
  await toggle(page, /Overview/);
  const strip = await page.locator('.overview').boundingBox();
  await page.mouse.click(strip.x + strip.width * 0.3, strip.y + 10);
  await expect(page.locator('.when')).toContainText('Chart shows');
  await page.mouse.click(strip.x + strip.width - 1, strip.y + 10);
  await expect(page.locator('.when')).toContainText('Live, last sample');
});

test('layers change the picture, and tools need a single line', async ({ page }) => {
  await open(page, '/subsystem/EPS?p=BUS_I');
  await page.getByRole('button', { name: 'Pause' }).click();
  for (const name of [/Low and high/, /Earlier time/, /Fit the line/]) {
    await page.waitForTimeout(600);
    const before = await picture(page);
    await toggle(page, name);
    await expect.poll(() => picture(page), `${name}`).not.toBe(before);
  }
  await open(page, '/compare?p=EPS.BUS_V,EPS.BUS_I');
  await page.getByRole('button', { name: 'More on this chart' }).click();
  await expect(more(page).getByRole('checkbox', { name: /Try a limit/ })).toBeDisabled();
  await expect(more(page).getByRole('checkbox', { name: /Measure/ })).toBeEnabled();
});

test('other modes can be chosen, and all of it fits on a phone', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/subsystem/EPS');
  for (const name of [/Modes and switches/, /Overview/, /Measure/]) await toggle(page, name);
  await panel(page, 'switches').getByRole('button', { name: 'Choose' }).click();
  await panel(page, 'switches').getByRole('checkbox', { name: /Control mode/ }).click();
  await expect(panel(page, 'switches').locator('.strip')).toHaveCount(3);
  await expectNoSidewaysScroll(page);
  await open(page, '/subsystem/THM');
  await expect(panel(page, 'switches').locator('.strip')).toHaveCount(3);
});
