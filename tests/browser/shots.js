// Takes pictures to look at: node shots.js <folder> <name=address,width,height,theme[,standard]>...
const { chromium } = require('playwright');
const config = require('./playwright.config');

(async () => {
  const [folder, ...shots] = process.argv.slice(2);
  const browser = await chromium.launch(config.use.launchOptions);
  for (const shot of shots) {
    const [name, rest] = [shot.slice(0, shot.indexOf('=')), shot.slice(shot.indexOf('=') + 1)];
    const [address, width, height, theme, standard = 'pus'] = rest.split(',');
    const page = await browser.newPage({ viewport: { width: Number(width), height: Number(height) } });
    await page.addInitScript(([t, s]) => {
      localStorage.setItem('gl.theme', t);
      localStorage.setItem('gl.standard', s);
    }, [theme, standard]);
    await page.goto(config.use.baseURL + address);
    await page.waitForSelector('.page');
    await page.mouse.move(Number(width) * 0.6, 70);
    await page.waitForTimeout(1500);
    await page.screenshot({ path: `${folder}/${name}.png`, fullPage: true });
    await page.close();
  }
  await browser.close();
})();
