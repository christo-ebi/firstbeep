// The Bench page: its cards, and arranging them.
const fs = require('fs');
const path = require('path');
const { test: withServer } = require('../bench');
const { test, expect, open, command, expectNoSidewaysScroll, PHONE } = require('../support');

const KINDS = ['tiles', 'health', 'value', 'limits', 'watch', 'movers', 'trend', 'compare', 'ranges', 'spread', 'pair',
  'many', 'orbit', 'states', 'duty', 'packets', 'rhythm', 'commands', 'after', 'again', 'answer', 'tests', 'usual',
  'drift', 'outlook'];

const cards = (page) => page.locator('.bench-card');
const kinds = (page) => cards(page).evaluateAll((all) => all.map((card) => card.className.match(/k-(\w+)/)[1]));
const tiles = (page) => page.locator('.map .tile');
const group = (page, name) => page.locator('.map-group').filter({ has: page.locator('b', { hasText: name }) });
const choice = (page, path) => page.locator(`[data-param="${path}"]`);
const names = (page, subsystem) => group(page, subsystem).locator('.tile > span').allInnerTexts();
const bar = (page) => page.locator('.edit-bar');
const dialog = (page) => page.locator('.card-dialog');
const button = (place, name) => place.getByRole('button', { name, exact: true });

const customize = (page) => page.getByRole('button', { name: 'Customize' }).click();
const save = async (page) => {
  await button(bar(page), 'Save').click();
  await expect(bar(page)).toBeHidden();
};

/** Puts a page together as a file would, without the mouse. */
async function arrange(page, lines) {
  const status = await page.evaluate(async (body) => (await fetch('/bench', { method: 'POST', body })).status, lines);
  expect(status).toBe(204);
}

test('says what the spacecraft is', async ({ page }) => {
  await open(page, '/');
  await expect(page.locator('.page-head .about')).toContainText('A small satellite that takes pictures');
  await open(page, '/commands');
  await expect(page.locator('.crumbs a')).toHaveAttribute('title', /A small satellite/);
});

test('begins with the tiles and a card for each subsystem', async ({ page }) => {
  await open(page, '/');
  expect(await kinds(page)).toEqual(['tiles', ...Array(6).fill('value')]);
  await expect(cards(page).nth(1)).toContainText('Electrical Power');
  await expect(cards(page).nth(1)).toContainText(/Battery temperature\s*[\d.]+ °C/);
  await cards(page).nth(1).getByRole('link', { name: 'Battery temperature' }).click();
  await expect(page).toHaveURL(/\/subsystem\/EPS\?p=BAT_TEMP/);
});

test('a card is added, set up, resized and moved, and stays so', async ({ page }) => {
  await open(page, '/');
  await customize(page);
  await button(bar(page), 'Add a card').click();
  await dialog(page).getByPlaceholder('Search kinds of cards').fill('room');
  await dialog(page).locator('.card-kind', { hasText: 'Limits' }).click();
  await dialog(page).getByLabel('Parameter', { exact: true }).selectOption('EPS.BUS_V');
  await expect(dialog(page).locator('.bench-card')).toContainText(/V to the \w+ (warning|alarm)/);
  await button(dialog(page), 'Add card').click();
  const last = cards(page).last();
  await expect(last).toContainText('Bus voltage');
  await button(last, 'L').click();
  await expect(last).toHaveClass(/ l( |$)/);
  await button(last, 'Move earlier').press('Enter');
  await expect(button(cards(page).nth(6), 'Move earlier')).toBeFocused();
  await cards(page).nth(6).locator('header').dragTo(cards(page).nth(0).locator('.legend'));
  expect((await kinds(page)).slice(0, 2)).toEqual(['limits', 'tiles']);
  await button(cards(page).nth(2), 'Remove this card').click();
  await expect(bar(page)).toContainText('7 cards');
  await save(page);
  await open(page, '/');
  expect(await kinds(page)).toEqual(['limits', 'tiles', ...Array(5).fill('value')]);
  await expect(cards(page).first()).toContainText('Bus voltage');

  // What is not saved is forgotten, and a reset brings the first page back.
  await customize(page);
  await button(cards(page).first(), 'Remove this card').click();
  await button(bar(page), 'Cancel').click();
  await expect(cards(page)).toHaveCount(7);
  await customize(page);
  await button(bar(page), 'Reset').click();
  await save(page);
  expect(await kinds(page)).toEqual(['tiles', ...Array(6).fill('value')]);
});

test('a card can show several values, and be changed later', async ({ page }) => {
  await open(page, '/');
  await arrange(page, 'card "EPS.BUS_V" "EPS.BUS_I" kind="watch" size="m" minutes=60');
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).locator('li')).toHaveCount(2);
  await customize(page);
  await button(cards(page), 'Settings of this card').click();
  await button(dialog(page), 'Add a parameter').click();
  await dialog(page).getByLabel('Parameter', { exact: true }).nth(2).selectOption('OBC.CPU');
  await button(dialog(page), '15 min').click();
  await button(dialog(page), 'Done').click();
  await save(page);
  await expect(cards(page).locator('li')).toHaveCount(3);
  await expect(cards(page)).toContainText('Processor load');
  await expect(cards(page)).toContainText('15 min');
  // Not one card at all is no page.
  await customize(page);
  await button(cards(page), 'Remove this card').click();
  await expect(button(bar(page), 'Save')).toBeDisabled();
});

test('every kind shows something and explains itself', async ({ page }) => {
  await open(page, '/');
  await arrange(page, KINDS.map((kind) => `card kind="${kind}"`).join('\n'));
  await expect(cards(page)).toHaveCount(KINDS.length);
  expect(await kinds(page)).toEqual(KINDS);
  for (const kind of KINDS) {
    const card = page.locator(`.k-${kind}`);
    await card.scrollIntoViewIfNeeded();
    // No tests yet, and the last command of the demo is a ping, which changes nothing.
    const shown = card.locator(['tests', 'after'].includes(kind) ? '.nothing, .rows li' : '.sketch path, .rows li, .tile');
    await expect(shown.first(), kind).toBeAttached();
    await card.getByRole('button', { name: /^Help/ }).click();
    const help = page.locator('.help-pop:popover-open');
    await expect(help, kind).toContainText(/\w+ \w+ \w+ \w+/);
    await expect(help, kind).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Escape');
  }
  await expectNoSidewaysScroll(page);
});

test('cards follow what happens', async ({ page }) => {
  await open(page, '/');
  await arrange(page, [
    'card kind="commands"', 'card kind="after"', 'card "EPS.HEATER" kind="duty" minutes=5',
    'card "EPS.BUS_I" kind="again" command="EPS.SET_HEATER"',
  ].join('\n'));
  await command(page, 'EPS.SET_HEATER state=ON');
  await expect(page.locator('.k-commands li', { hasText: 'EPS.SET_HEATER' }).first()).toContainText('Completed');
  const current = page.locator('.k-after li', { hasText: 'Bus current' });
  await expect(current).toContainText(/\+0\.\d+ A/, { timeout: 15000 });
  await expect(page.locator('.k-after li', { hasText: 'Battery heater' })).toContainText('OFF → ON');
  await expect(page.locator('.k-duty li')).toContainText('1×');
  await expect(page.locator('.k-again')).toContainText('ON, last time');
});

test('parameters on the tiles are chosen and moved, and stay so', async ({ page }) => {
  await open(page, '/');
  const all = await tiles(page).count();
  await customize(page);
  await button(cards(page).first(), 'Settings of this card').click();
  await button(dialog(page), 'Hide everything').click();
  for (const path of ['EPS.BUS_V', 'EPS.BUS_I', 'EPS.HEATER', 'OBC.MODE']) await choice(page, path).click();
  await expect(dialog(page)).toContainText(`4 of ${all} parameters shown`);
  await choice(page, 'EPS.HEATER').dragTo(choice(page, 'EPS.BUS_V'));
  await choice(page, 'EPS.BUS_I').press('Shift+ArrowLeft');
  await button(dialog(page), 'Done').click();
  await save(page);
  await expect(tiles(page)).toHaveCount(4);
  expect(await names(page, 'Electrical Power')).toEqual(['Battery heater', 'Bus current', 'Bus voltage']);
  await expect(page.locator('.page-head')).toContainText(`Showing 4 of ${all}`);
  await open(page, '/');
  await expect(tiles(page)).toHaveCount(4);

  // Nothing out of limits stays hidden.
  await page.click('.chip.sim');
  await page.click('.sim-pop summary >> text=Trouble on board');
  await page.click('.sim-pop >> text=Computer board overheats');
  await page.click('.sidebar a[href="/"]'); // the scenario has opened its subsystem
  await expect(group(page, 'Thermal').locator('.tile')).toContainText(['Computer board'], { timeout: 40000 });
});

test('the page can be arranged on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await open(page, '/');
  await page.getByRole('button', { name: 'Customize' }).tap();
  await expectNoSidewaysScroll(page);
  await button(cards(page).nth(1), 'Move earlier').tap();
  await button(bar(page), 'Add a card').tap();
  await dialog(page).locator('.card-kind', { hasText: 'Packets' }).first().tap();
  await expectNoSidewaysScroll(page);
  await button(dialog(page), 'Add card').tap();
  await button(bar(page), 'Save').tap();
  await expect(bar(page)).toBeHidden();
  expect(await kinds(page)).toEqual(['value', 'tiles', ...Array(5).fill('value'), 'packets']);
  await context.close();
});

/** Drags with a finger, as the browser reports it. Playwright only taps. */
async function swipe(page, from, to) {
  const center = async (place) => {
    const box = await place.boundingBox();
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };
  const [a, b] = [await center(from), await center(to)];
  const touch = await page.context().newCDPSession(page);
  const send = (type, points) => touch.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  await send('touchStart', [a]);
  for (let i = 1; i <= 8; i += 1) {
    await send('touchMove', [{ x: a.x + (b.x - a.x) * i / 8, y: a.y + (b.y - a.y) * i / 8 }]);
    await page.waitForTimeout(16);
  }
  // Let go at full speed, the browser takes it for a flick, and ignores the next tap.
  await page.waitForTimeout(150);
  await send('touchEnd', []);
}

test('cards, tiles and subsystems are moved with a finger', async ({ browser }) => {
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await open(page, '/');
  await arrange(page, 'card kind="packets"\ncard kind="limits"\ncard kind="tiles"');
  await expect(cards(page)).toHaveCount(3);
  await page.getByRole('button', { name: 'Customize' }).tap();
  const grip = (place) => place.locator('.handle').first();
  await swipe(page, grip(cards(page).nth(0)), cards(page).nth(1).locator('.sketch').first());
  await expect.poll(() => kinds(page)).toEqual(['limits', 'packets', 'tiles']);

  await cards(page).nth(2).getByRole('button', { name: 'Settings of this card' }).tap();
  await swipe(page, grip(choice(page, 'EPS.BUS_V')), choice(page, 'EPS.BUS_I'));
  expect((await dialog(page).locator('[data-group="EPS"] .tile > span').allInnerTexts())[0]).toBe('Bus current');
  // Moving is no tap, so nothing was hidden by it.
  await expect(choice(page, 'EPS.BUS_V')).toHaveAttribute('aria-checked', 'true');
  const groups = () => dialog(page).locator('[data-group]').evaluateAll((all) => all.map((e) => e.dataset.group));
  // Held at the edge, the list goes on scrolling until the next subsystem comes.
  await swipe(page, page.locator('[data-group="EPS"] .map-title .handle'), dialog(page).locator('footer'));
  const before = await groups();
  await page.locator('[data-group="OBC"]').scrollIntoViewIfNeeded();
  await page.locator('[data-group="OBC"] .map-title .handle').press('Shift+ArrowUp');
  await expect.poll(groups).not.toEqual(before);
  await button(dialog(page), 'Done').tap();
  await button(bar(page), 'Save').tap();
  await expect(bar(page)).toBeHidden();
  expect(await kinds(page)).toEqual(['limits', 'packets', 'tiles']);
  expect((await names(page, 'Electrical Power'))[0]).toBe('Bus current');
  await context.close();
});

withServer('with a server the page has a file of its own, for every screen', async ({ browser, bench }) => {
  const one = await browser.newPage({ baseURL: bench.address });
  const two = await browser.newPage({ baseURL: bench.address });
  await open(one, '/');
  await open(two, '/');
  await two.evaluate(() => { window.isSame = true; });
  const file = path.join(path.dirname(bench.mission), 'bench.kdl');
  const mission = fs.readFileSync(bench.mission, 'utf8');
  await customize(one);
  await button(bar(one), 'Add a card').click();
  await dialog(one).locator('.card-kind', { hasText: 'Trend' }).click();
  await button(dialog(one), 'Add card').click();
  await save(one);
  await expect(two.locator('.k-trend')).toHaveCount(1);
  expect(await two.evaluate(() => window.isSame), 'without loading the page again').toBe(true);
  expect(fs.readFileSync(file, 'utf8')).toMatch(/card "\S+" kind="trend" size="m" minutes=60/);
  expect(fs.readFileSync(bench.mission, 'utf8')).toBe(mission);
  // A file that was changed by hand is not written over.
  fs.appendFileSync(file, '// by hand\n');
  await customize(one);
  await button(bar(one), 'Reset').click();
  await button(bar(one), 'Save').click();
  await expect(bar(one).locator('.banner')).toContainText('changed by hand');
  expect(fs.readFileSync(file, 'utf8')).toContain('// by hand');
});
