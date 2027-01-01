const { defineConfig } = require('playwright/test');
const fs = require('fs');
const os = require('os');
const path = require('path');

// Several copies of the project can be checked at once, each on ports of its own.
const PORT = Number(process.env.FIRSTBEEP_PORT || 8091);

/** An already installed Chromium, or undefined to let Playwright find its own. */
function installedChromium() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const root = path.join(os.homedir(), '.cache/ms-playwright');
  if (!fs.existsSync(root)) return undefined;
  return fs.readdirSync(root)
    .filter((name) => name.startsWith('chromium_headless_shell-'))
    .sort()
    .reverse()
    .map((name) => path.join(root, name, 'chrome-headless-shell-linux64/chrome-headless-shell'))
    .find((file) => fs.existsSync(file));
}

module.exports = defineConfig({
  testDir: './specs',
  outputDir: './output',
  fullyParallel: true,
  // Each tab simulates a whole spacecraft. More at once slows them all down.
  workers: 4,
  timeout: 60_000,
  expect: { timeout: 8_000 },
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 1440, height: 1000 },
    screenshot: 'only-on-failure',
    launchOptions: { executablePath: installedChromium() },
  },
  webServer: {
    command: `node serve.js ${PORT}`,
    port: PORT,
    reuseExistingServer: false,
  },
});
