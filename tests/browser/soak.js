// Changes pages 500 times and watches memory, elements and listeners. They have
// to level off; if they keep growing, something is not released.
//
//   ./measure.sh soak
const { chromium } = require('playwright');
const config = require('./playwright.config');

const base = process.argv[2];
const ROUNDS = 5;
const CHANGES = 100;
/** New data of the session may take some room. */
const MOST_GROWTH_MB = 1;
const PAGES = ['/telemetry', '/compare', '/commands', '/events', '/runsheets', '/packets', '/traffic', '/tests',
  '/subsystem/EPS', '/subsystem/OBC', '/subsystem/COM', '/subsystem/ADC', '/'];
/** One card of each kind. */
const CARDS = ['tiles', 'health', 'value', 'limits', 'watch', 'movers', 'trend', 'compare', 'ranges', 'spread', 'pair',
  'many', 'orbit', 'states', 'duty', 'packets', 'rhythm', 'commands', 'after', 'again', 'answer', 'tests', 'usual',
  'drift', 'outlook'].map((kind) => `card kind="${kind}"`).join('\n');

(async () => {
  const browser = await chromium.launch(config.use.launchOptions);
  const page = await browser.newPage({ viewport: { width: 1366, height: 768 } });
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.addInitScript(() => {
    const original = WebAssembly.instantiateStreaming;
    WebAssembly.instantiateStreaming = async (...args) => {
      const result = await original.apply(WebAssembly, args);
      window.appMemory = result.instance.exports.memory;
      return result;
    };
    localStorage.setItem('gl.compare', 'EPS.BUS_V:0,COM.RSSI:1');
    // With everything switched on that can be.
    localStorage.setItem('gl.chart-extras', '31 15');
    localStorage.setItem('gl.telemetry-table', '240 room 111');
  });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Performance.enable');
  await page.goto(base);
  await page.waitForSelector('.page');
  await page.evaluate((body) => fetch('/bench', { method: 'POST', body }), CARDS);
  const rows = [];
  for (let round = 0; round <= ROUNDS; round++) {
    if (round > 0) {
      await page.evaluate(async ([pages, changes]) => {
        for (let i = 0; i < changes; i++) {
          document.querySelector(`.sidebar a[href="${pages[i % pages.length]}"]`).click();
          await new Promise((done) => setTimeout(done, 90));
        }
      }, [PAGES, CHANGES]);
      await page.waitForTimeout(500);
    }
    await cdp.send('HeapProfiler.collectGarbage');
    const { metrics } = await cdp.send('Performance.getMetrics');
    const metric = (name) => metrics.find((m) => m.name === name).value;
    rows.push({
      'page changes': round * CHANGES,
      'app memory MB': await page.evaluate(() => +(window.appMemory.buffer.byteLength / 1e6).toFixed(1)),
      'browser memory MB': +(metric('JSHeapUsedSize') / 1e6).toFixed(1),
      elements: metric('Nodes'),
      listeners: metric('JSEventListeners'),
    });
  }
  console.table(rows);
  await browser.close();
  // The first round still opens every page for the first time.
  const growth = rows.at(-1)['app memory MB'] - rows[1]['app memory MB'];
  const isLeaking = growth > MOST_GROWTH_MB || rows.at(-1).elements > rows[1].elements * 1.2;
  console.log(`${growth.toFixed(1)} MB more after ${(ROUNDS - 1) * CHANGES} page changes`);
  if (errors.length || isLeaking) {
    console.error(isLeaking ? 'Something is not released when a page is left.' : errors);
    process.exit(1);
  }
})();
