// Measures speed and memory of the release build with the processor slowed
// down, to imitate a low-end laptop. Prints a table; it does not pass or fail.
//
//   ./measure.sh          6 times slower
//   ./measure.sh 1        this computer at full speed
const { chromium } = require('playwright');
const config = require('./playwright.config');

const slowdown = Number(process.argv[2] || 6);
const base = process.argv[3];
const SECONDS = 8;

/** Runs before the app: records long tasks, slow input and the app's memory. */
function observe() {
  window.measured = { long: [], input: [], memory: null };
  new PerformanceObserver((list) => list.getEntries().forEach((e) => window.measured.long.push(e.duration)))
    .observe({ type: 'longtask' });
  new PerformanceObserver((list) => list.getEntries().forEach((e) => {
    if (e.name === 'keydown') window.measured.input.push(e.processingEnd - e.processingStart);
  })).observe({ type: 'event', durationThreshold: 16 });
  for (const name of ['instantiate', 'instantiateStreaming']) {
    const original = WebAssembly[name];
    WebAssembly[name] = async (...args) => {
      const result = await original.apply(WebAssembly, args);
      window.measured.memory = (result.instance || result).exports.memory;
      return result;
    };
  }
}

async function measure(browser, address) {
  const page = await browser.newPage({ viewport: { width: 1366, height: 768 } });
  await page.addInitScript(observe);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: slowdown });
  await cdp.send('Performance.enable');
  const began = Date.now();
  await page.goto(base + address);
  await page.waitForSelector('.page');
  const ready = Date.now() - began;
  await page.waitForTimeout(3000);

  const busy = async () => {
    const { metrics } = await cdp.send('Performance.getMetrics');
    return metrics.find((m) => m.name === 'TaskDuration').value;
  };
  await page.evaluate(() => { window.measured.long = []; });
  const before = await busy();
  const frames = await page.evaluate((ms) => new Promise((done) => {
    let n = 0;
    const start = performance.now();
    const frame = (t) => { n += 1; if (t - start < ms) requestAnimationFrame(frame); else done(n); };
    requestAnimationFrame(frame);
  }), SECONDS * 1000);
  const load = ((await busy()) - before) / SECONDS;

  if (await page.locator('#cmd').count()) {
    await page.fill('#cmd', 'OBC.PING');
    await page.press('#cmd', 'Enter');
    await page.waitForTimeout(500);
  }
  const { long, input, memory } = await page.evaluate(() => ({
    long: window.measured.long,
    input: window.measured.input,
    memory: window.measured.memory ? window.measured.memory.buffer.byteLength / 1e6 : null,
  }));
  await page.close();
  return {
    page: address,
    'ready ms': ready,
    'frames/s': Math.round(frames / SECONDS),
    'busy %': Math.round(load * 100),
    'pauses > 50 ms': long.length,
    'longest ms': Math.round(Math.max(0, ...long)),
    'Enter ms': input.length ? Math.round(Math.max(...input)) : '< 16',
    'app memory MB': memory && Math.round(memory),
  };
}

(async () => {
  const browser = await chromium.launch(config.use.launchOptions);
  const rows = [];
  for (const address of ['/', '/subsystem/EPS', '/telemetry', '/compare?p=EPS.BUS_V,COM.RSSI,ADC.WHEEL,THM.OBC_T', '/packets', '/commands']) {
    rows.push(await measure(browser, address));
  }
  console.log(`Processor slowed ${slowdown} times`);
  console.table(rows);
  await browser.close();
})();
