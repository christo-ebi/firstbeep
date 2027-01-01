// A real server, recorder and link for a test. The simulator is a program of its
// own at the other end of the link.
const { spawn } = require('child_process');
const dgram = require('dgram');
const fs = require('fs');
const os = require('os');
const path = require('path');
const base = require('playwright/test');

const ROOT = path.join(__dirname, '../..');

/** Starts a program and waits for a line it writes. */
function start(name, words, line) {
  const child = spawn(path.join(process.env.FIRSTBEEP_PROGRAMS, name), words);
  let text = '';
  const ready = new Promise((resolve, reject) => {
    const read = (more) => { text += more; if (line.test(text)) resolve(); };
    child.stdout.on('data', read);
    child.stderr.on('data', (more) => { text += more; });
    child.on('exit', () => reject(new Error(`${name}: ${text}`)));
  });
  return { child, ready };
}

const test = base.test.extend({
  bench: async ({ browser }, use, info) => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'firstbeep-browser-'));
    const port = 12910 + Number(process.env.FIRSTBEEP_PORT || 8091) + info.parallelIndex * 10;
    const [web, tm, tc] = [port, port + 1, port + 2].map(String);
    const socket = path.join(folder, 'socket');
    // A copy, because the screens can change it.
    const mission = path.join(folder, 'mission');
    fs.cpSync(path.join(ROOT, 'missions/demo'), mission, { recursive: true });
    const running = {};
    const bench = {
      folder,
      mission: path.join(mission, 'mission.kdl'),
      address: `http://127.0.0.1:${web}`,
      /** Sends bytes to the recorder, as the spacecraft would. */
      telemetry(bytes) {
        const from = dgram.createSocket('udp4');
        from.send(bytes, Number(tm), '127.0.0.1', () => from.close());
      },
      async run(name) {
        const programs = {
          recorder: ['firstbeep-recorder', ['--ip', '127.0.0.1', '--tm-port', tm, '--tc-port', tc, '--sessions', folder, '--socket', socket], /Recording to/],
          simulator: ['firstbeep-sim', ['--tc-port', tc, '--tm-to', `127.0.0.1:${tm}`], /Simulating/],
          server: ['firstbeep-server', ['--mission', path.join(mission, 'mission.kdl'), '--web', process.env.FIRSTBEEP_DIST,
            '--listen', `127.0.0.1:${web}`, '--users', path.join(folder, 'users.kdl'), '--sessions', folder, '--socket', socket], /Recording to/],
        };
        const { child, ready } = start(...programs[name]);
        running[name] = child;
        ready.catch(() => {});
        await ready;
      },
      async kill(name) {
        const child = running[name];
        const ended = new Promise((resolve) => child.on('exit', resolve));
        child.kill('SIGKILL');
        await ended;
      },
    };
    for (const name of ['recorder', 'simulator', 'server']) await bench.run(name);
    await use(bench);
    // A page that stays open would connect to the bench of the next test.
    await Promise.all(browser.contexts().map((context) => context.close()));
    Object.values(running).forEach((child) => child.kill('SIGKILL'));
    fs.rmSync(folder, { recursive: true, force: true });
  },
});

module.exports = { test };
