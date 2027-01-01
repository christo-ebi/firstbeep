const { test, expect, open, withSettings, hold, command, expectNoSidewaysScroll, PHONE } = require('../support');

const note = (page) => page.locator('.cmd-foot .note');

test('finds a parameter and opens its chart', async ({ page }) => {
  await open(page, '/');
  await page.fill('#cmd', 'battery temp');
  await expect(page.locator('.suggest li').first()).toContainText('EPS.BAT_TEMP');
  await page.press('#cmd', 'Enter');
  await expect(page).toHaveURL(/\/subsystem\/EPS\?p=BAT_TEMP/);
});

test('sends a command and checks its effect', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await command(page, 'EPS.SET_HEATER state=ON expect BUS_I > 1.9 in 20s');
  await expect(page.locator('.plan.ok')).toBeVisible({ timeout: 25_000 });
});

test('a queue blocks a second one and can be stopped from any page', async ({ page }) => {
  await open(page, '/');
  await command(page, 'OBC.PING; wait 60s; OBC.PING');
  await page.fill('#cmd', 'OBC.PING; OBC.PING');
  await expect(page.locator('.cmdbox .send')).toBeDisabled();
  await page.click('.sidebar a[href="/packets"]');
  await expect(page.locator('.queue-chip')).toContainText('Queue: step');
  await page.click('.queue-chip button');
  await expect(page.locator('.queue-chip')).toHaveCount(0);
});

test('the queue chip fits a phone', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/');
  await command(page, 'OBC.PING; wait 60s; OBC.PING');
  await page.click('.bottom a[href="/telemetry"]');
  await expect(page.locator('.queue-chip')).toBeVisible();
  await expectNoSidewaysScroll(page);
});

test('recalls earlier entries and keeps favourites', async ({ page }) => {
  await open(page, '/');
  await command(page, 'OBC.PING');
  await page.fill('#cmd', 'THM.PING');
  await page.click('.star');
  await page.press('#cmd', 'Enter');
  await expect(page.locator('#cmd')).toHaveValue('');
  await page.press('#cmd', 'ArrowUp');
  await expect(page.locator('#cmd')).toHaveValue('THM.PING');
  await page.press('#cmd', 'ArrowUp');
  await expect(page.locator('#cmd')).toHaveValue('OBC.PING');
  await page.reload();
  await page.click('#cmd');
  await expect(page.locator('.suggest li').first()).toContainText('Favourite');
});

test('an alert is raised once and survives a reload', async ({ page }) => {
  await open(page, '/subsystem/EPS');
  await command(page, 'alert BUS_I > 1.9');
  await command(page, 'EPS.SET_HEATER state=ON');
  await expect(page.locator('.toast')).toContainText('Bus current above 1.90 A', { timeout: 15_000 });
  await open(page, '/events');
  await expect(page.locator('.alert-row')).toHaveCount(1);
  await page.click('[aria-label^="Remove alert"]');
  await expect(page.locator('.alert-row')).toHaveCount(0);
});

test('a raw packet is decoded, checked and sent as typed', async ({ page }) => {
  await open(page, '/');
  await page.fill('#cmd', 'raw 19 01 C0 33 00 08 2F 08 01 00 01 01 00 FB 08');
  await expect(note(page)).toContainText('EPS.SET_HEATER state=OFF. Checksum correct');
  await hold(page, '.cmdbox .send');
  await expect(page.locator('.last')).toContainText('Completed in');
  await page.fill('#cmd', 'raw 19 01 C0 33 00 08 2F 08 01 00 01 01 00 FB 09');
  await expect(note(page)).toContainText('Checksum wrong');
  await page.fill('#cmd', 'raw 19 01 C0');
  await expect(note(page)).toContainText('too short');
  await expect(page.locator('.cmdbox .send')).toBeDisabled();
});

test('is on every page, keeps what was typed, and can be small until used', async ({ page }) => {
  await open(page, '/');
  const box = page.locator('.cmdbox');
  const pill = page.locator('.cmd-pill');
  await page.fill('#cmd', 'EPS.PI');
  for (const address of ['/telemetry', '/compare', '/commands', '/events', '/runsheets', '/packets', '/traffic', '/tests']) {
    await page.click(`.sidebar a[href="${address}"]`);
    await expect(page).toHaveURL(new RegExp(address));
    await expect(box).toBeInViewport();
    await expect(page.locator('#cmd')).toHaveValue('EPS.PI');
  }
  await page.getByRole('button', { name: 'Open only when used' }).click();
  await expect(box).toBeHidden();
  await expect(pill).toBeInViewport();
  await expect(pill).toContainText('EPS.PI');
  // It stays like this, also after loading the page again.
  await open(page, '/events');
  await expect(box).toBeHidden();
  await expect(pill).toContainText('Command or search');
  await page.keyboard.press('/');
  await expect(page.locator('#cmd')).toBeFocused();
  await expect(pill).toHaveCount(0);
  // Small, it still says how the last command went.
  await command(page, 'OBC.PING');
  await expect(page.locator('.last')).toContainText('Completed in');
  await page.locator('.page-head').click();
  await expect(pill).toContainText(/TC \d+: Completed in/);
  await pill.click();
  await expect(page.locator('#cmd')).toBeFocused();
});

test('on the page of a subsystem, it is about that subsystem', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await open(page, '/subsystem/EPS');
  await expect(page.locator('#cmd')).toHaveAttribute('placeholder', 'Command or search Electrical Power');
  await page.click('.bottom a[href="/events"]');
  await expect(page.locator('#cmd')).toHaveAttribute('placeholder', 'Command or search the bench');
  await expectNoSidewaysScroll(page);
});

test('while it is not kept open, it closes by itself and never in the middle of something', async ({ page }) => {
  await withSettings(page, { 'command-box': 'small' });
  await open(page, '/telemetry');
  const input = page.locator('#cmd');
  const pill = page.locator('.cmd-pill');
  const away = () => page.mouse.move(700, 200, { steps: 4 });
  // The mouse goes away, and nothing was typed.
  await pill.click();
  await expect(input).toBeFocused();
  await away();
  await expect(pill).toBeVisible();
  // It only slips off for a moment.
  await pill.click();
  await away();
  await page.waitForTimeout(200);
  await input.hover();
  await page.waitForTimeout(900);
  await expect(input).toBeVisible();
  // Something is being written: the mouse does not matter, a click beside it does.
  await page.fill('#cmd', 'EPS.PI');
  await away();
  await page.waitForTimeout(900);
  await expect(input).toBeVisible();
  await page.locator('.suggest li').first().click();
  await expect(input).toBeVisible();
  await page.locator('.page-head').click();
  await expect(pill).toContainText('EPS.PING');
  // The keyboard alone opens and closes it too.
  await page.keyboard.press('/');
  await expect(input).toHaveValue(/EPS.PING/);
  await page.fill('#cmd', '');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(pill).toContainText('Command or search');
  // Kept open again, nothing closes it.
  await pill.click();
  await page.getByRole('button', { name: 'Keep open' }).click();
  await page.locator('.page-head').click();
  await away();
  await page.waitForTimeout(900);
  await expect(input).toBeVisible();
});

test('a tap opens it on a phone, and scrolling does not close it', async ({ browser }) => {
  const page = await browser.newPage({ viewport: PHONE, hasTouch: true, isMobile: true });
  await withSettings(page, { 'command-box': 'small' });
  await open(page, '/telemetry');
  await page.locator('.cmd-pill').tap();
  await expect(page.locator('#cmd')).toBeFocused();
  await page.evaluate(() => window.scrollBy(0, 300));
  await page.waitForTimeout(900);
  await expect(page.locator('#cmd')).toBeVisible();
  await page.touchscreen.tap(200, 90);
  await expect(page.locator('.cmd-pill')).toBeVisible();
  await page.close();
});
