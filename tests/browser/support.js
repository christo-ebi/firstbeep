// Shared helpers. Every spec imports `test` and `expect` from here, so every
// test also fails when the page logs an error.
const base = require('playwright/test');

const PHONE = { width: 390, height: 844 };
const LAPTOP = { width: 1440, height: 1000 };

const test = base.test.extend({
  page: async ({ page }, use) => {
    const errors = [];
    page.on('pageerror', (error) => errors.push(String(error)));
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text());
    });
    // The welcome is only for the first visit.
    await page.addInitScript(() => localStorage.setItem('demo.seen', '1'));
    await use(page);
    base.expect(errors, 'errors logged by the page').toEqual([]);
  },
});

/** Opens a page of the app and waits until it is drawn. */
async function open(page, address) {
  await page.goto(address);
  await page.waitForSelector('.page');
  await page.waitForSelector('#boot', { state: 'detached' });
  // Away from the sidebar, which opens while pointed at.
  const { width } = page.viewportSize();
  await page.mouse.move(width * 0.62, 70);
}

/** Saves settings before the app starts. Keys are given without `gl.`. */
async function withSettings(page, settings) {
  await page.addInitScript((values) => {
    for (const [key, value] of Object.entries(values)) {
      if (localStorage.getItem(`gl.${key}`) === null) localStorage.setItem(`gl.${key}`, String(value));
    }
  }, settings);
}

/** Presses and holds, as critical commands require. */
async function hold(page, selector) {
  await page.hover(selector);
  await page.mouse.down();
  await page.waitForTimeout(1100);
  await page.mouse.up();
}

/** Types into the command box and runs it with Enter. */
async function command(page, text) {
  await page.fill('#cmd', text);
  await page.press('#cmd', 'Enter');
}

async function expectNoSidewaysScroll(page) {
  const wide = await page.evaluate(() => {
    const width = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth <= width) return [];
    return [...document.querySelectorAll('main *')]
      .filter((e) => e.getBoundingClientRect().right > width + 1)
      .slice(0, 5)
      .map((e) => `${e.tagName}.${e.className}`);
  });
  base.expect(wide, `parts of ${page.url()} wider than the screen`).toEqual([]);
}

/** Position of the first chart. */
async function chartBox(page) {
  const canvas = page.locator('.plot canvas').first();
  await canvas.evaluate((e) => e.scrollIntoView({ block: 'center' }));
  await page.waitForTimeout(900); // until the line is drawn in
  return canvas.boundingBox();
}

module.exports = { test, expect: base.expect, open, withSettings, hold, command, expectNoSidewaysScroll, chartBox, PHONE, LAPTOP };
