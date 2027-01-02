const { test, expect, open, hold, command } = require('../support');

const lastSent = (page) => page.locator('.last');

test('a command goes from suggestion to completed', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await page.keyboard.press('/');
  await page.waitForSelector('.suggest');
  await page.keyboard.type('heat');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect(page.locator('#cmd')).toHaveValue('EPS.SET_HEATER state=OFF');
  await expect(page.locator('.cmd-foot .note')).toContainText('19 01 C0');
  await page.keyboard.press('Enter');
  await expect(lastSent(page)).toContainText('Completed in');
});

test('a critical command needs a press and hold', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await command(page, 'OBC.PING');
  // The server gives it its number.
  await expect(lastSent(page)).toContainText('Completed in');
  const before = await lastSent(page).locator('.mono').first().innerText();

  await command(page, 'EPS.SET_PAYLOAD_RAIL state=ON');
  await page.click('.cmdbox .send');
  await page.waitForTimeout(1200);
  await expect(lastSent(page).locator('.mono').first()).toHaveText(before);

  await hold(page, '.cmdbox .send');
  await expect(lastSent(page).locator('.mono').first()).not.toHaveText(before);
});

test('the subsystem refuses a command that its mode forbids', async ({ page }) => {
  await open(page, '/');
  await page.fill('#cmd', 'OBC.SET_MODE mode=SAFE');
  await hold(page, '.cmdbox .send');
  await expect(lastSent(page)).toContainText('Completed in');
  await command(page, 'ADC.SET_WHEEL_SPEED speed=100');
  await expect(lastSent(page)).toContainText('Not allowed while the computer is in SAFE');
});

test('a value outside its range cannot be sent', async ({ page }) => {
  await open(page, '/commands');
  await page.click('.catalog button:has-text("COM.SET_TX_POWER")');
  await page.fill('.form .num-in input', '99');
  await expect(page.locator('.form .send')).toBeDisabled();
  await page.fill('.form .num-in input', '30');
  await expect(page.locator('.form .send')).toBeEnabled();
});

test('the catalogue and the sent list can be filtered', async ({ page }) => {
  await open(page, '/commands');
  await page.click('.catalog-filter button:has-text("OBC")');
  await expect(page.locator('.catalog li').first()).toContainText('OBC.');
  await page.click('.filters button:has-text("ADC")');
  await page.click('.filters button:has-text("Rejected")');
  await expect(page.locator('.card.flush:last-child tbody tr')).toHaveCount(1);
});

test.describe('reports to ask for', () => {
  const ackByte = async (page) => (await page.innerText('.form .bytes code')).split(' ')[6];

  test('with none, the command ends as not confirmed', async ({ page }) => {
    await open(page, '/commands');
    await page.click('.form .seg >> text=None');
    expect(await ackByte(page)).toBe('20');
    await page.click('.form .send');
    await expect(page.locator('.journey .outcome')).toHaveText('Sent. No reports requested');
  });

  test('with acceptance only, completion is never claimed', async ({ page }) => {
    await open(page, '/commands');
    await page.click('.form .seg >> text=None');
    await page.click('.form .seg >> text=Choose');
    await page.click('.ack-boxes .pick:nth-child(1)');
    expect(await ackByte(page)).toBe('21');
    await page.click('.form .send');
    await expect(page.locator('.journey .outcome')).toHaveText('Accepted. Completion not requested');
  });
});
