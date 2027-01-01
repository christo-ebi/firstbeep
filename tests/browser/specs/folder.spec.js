// The demo in a folder of an address, as GitHub Pages shows it. Nothing may lead
// out of the folder: other pages are there.
const { test, expect, open, command } = require('../support');

const FOLDER = '/firstbeep/';
const pathOf = (address) => new URL(address).pathname;

/** Addresses of links on the page that lead out of the folder. */
const strays = (page) => page.locator('a[href]').evaluateAll((links, folder) => links
  .map((link) => link.href)
  .filter((address) => address.startsWith(location.origin) && !new URL(address).pathname.startsWith(folder)), FOLDER);

test('every page opens in a folder, and no link or file leads out of it', async ({ page }) => {
  const outside = [];
  page.on('request', (request) => {
    const isOurs = request.url().startsWith('http') && !pathOf(request.url()).startsWith(FOLDER);
    if (isOurs) outside.push(request.url());
  });
  await open(page, FOLDER);
  const pages = await page.locator('aside a.nav').evaluateAll((links) => links.map((link) => link.href));
  expect(pages.length).toBeGreaterThan(12);
  for (const address of pages) {
    await open(page, address);
    await expect(page.getByText('Page not found')).toHaveCount(0);
    await expect(page.locator(`aside a.nav[aria-current=page]`)).toHaveAttribute('href', pathOf(address));
    expect(await strays(page), address).toEqual([]);
  }
  expect(outside).toEqual([]);
});

test('a slash at the end, as GitHub adds it, changes nothing', async ({ page }) => {
  await open(page, `${FOLDER}recordings/`);
  await expect(page.locator('.crumbs')).toContainText('Recordings');
  await expect(page.locator('aside a.nav[aria-current=page]')).toContainText('Recordings');
});

test('going around works in a folder', async ({ page }) => {
  await open(page, FOLDER);
  await page.locator('aside a.nav', { hasText: 'Events' }).click();
  await expect(page).toHaveURL(/\/firstbeep\/events$/);
  await expect(page.locator('.crumbs')).toContainText('Events');
  // By the search, which goes there without a link.
  await page.keyboard.press('Control+k');
  await page.getByPlaceholder('Search parameters, commands and pages').fill('Bench');
  await page.keyboard.press('Enter');
  await expect(page.locator('.side-col')).toBeVisible();
  expect(pathOf(page.url())).toMatch(/^\/firstbeep\/?$/);
  await page.goBack();
  await expect(page.locator('.crumbs')).toContainText('Events');
  // A chart writes its moment into the address.
  await open(page, `${FOLDER}subsystem/EPS?p=BUS_V`);
  await page.locator('a', { hasText: 'Open in Compare' }).or(page.locator('aside a.nav', { hasText: 'Compare' })).first().click();
  await expect(page).toHaveURL(/\/firstbeep\/compare/);
  await page.reload();
  await expect(page.locator('.crumbs')).toContainText('Compare');
});

test('commands, scenarios and recordings work in a folder', async ({ page }) => {
  await open(page, `${FOLDER}commands`);
  await command(page, 'OBC.PING');
  await expect(page.locator('.grid').last()).toContainText('Completed', { timeout: 15000 });
  await page.locator('.top-right .chip.sim').click();
  await page.locator('.sim-pop').getByRole('link', { name: 'Send the first command' }).click();
  await expect(page.locator('.demo-line')).toContainText('Send the first command');
  await expect(page).toHaveURL(/\/firstbeep\/commands/);
  await open(page, `${FOLDER}recordings`);
  const real = page.locator('.recordings li', { hasText: 'A stuck heater' });
  await real.getByRole('button').last().click();
  const report = page.locator('.recording-menu a', { hasText: /report/i });
  const text = await (await page.request.get(await report.getAttribute('href'))).text();
  expect(text).toContain('the heater draws current');
  await page.keyboard.press('Escape');
  await real.getByRole('button', { name: 'Open' }).click();
  await expect(page.locator('.link-banner')).toContainText('Nothing here is live');
  await expect(page).toHaveURL(/\/firstbeep\/$/);
});
