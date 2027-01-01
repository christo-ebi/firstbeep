// Runs the pretend server, and carries messages between it and the page.
import start, { Demo } from './firstbeep_demo.js';

const TICK = 100;
const now = () => Date.now() / 1000;
const tell = (what, more, moved = []) => postMessage({ what, ...more }, moved);

let demo;
/** Connections that are open. */
const open = new Set();
/** When the last message arrives that is on its way, so that none overtakes it. */
let busyUntil = 0;
let shown = '';

function deliver() {
  for (const { to, bytes, delay } of demo.outbox()) {
    const send = () => open.has(to) && tell('message', { number: to, bytes: bytes.buffer }, [bytes.buffer]);
    busyUntil = Math.max(busyUntil, Date.now() + delay * 1000);
    const wait = busyUntil - Date.now();
    if (wait > 1) setTimeout(send, wait); else send();
  }
  const files = demo.files();
  if (files !== undefined) tell('files', { text: files });
  // Once a second is enough for a clock that counts down.
  const playing = demo.playing();
  const state = playing ? `${playing.id} ${Math.ceil(playing.left)}` : '';
  if (state !== shown) {
    shown = state;
    tell('playing', { id: playing?.id, left: Math.ceil(playing?.left ?? 0) });
  }
}

function tick() {
  demo.tick(now());
  if (!demo.is_reachable()) {
    open.forEach((number) => tell('closed', { number }));
    open.clear();
  }
  deliver();
}

const ON = {
  open({ number }) {
    if (!demo.is_reachable()) {
      tell('closed', { number });
      return;
    }
    open.add(number);
    tell('opened', { number });
  },
  take({ number, bytes }) {
    if (open.has(number)) demo.take(number, bytes, now());
  },
  close({ number }) {
    open.delete(number);
    demo.close(number);
  },
  ask({ number, method, path, body }) {
    tell('answer', { number, ...demo.request(method, path, body) });
  },
  say: ({ text }) => demo.say(text),
  play: ({ id }) => demo.play(id),
  stop: () => demo.stop(),
};

async function begin({ standard, files }) {
  const text = async (path) => (await fetch(path)).text();
  const [, tests, names] = await Promise.all([start(), text('tests.txt'), text('recordings.txt')]);
  const packed = await Promise.all(names.split('\n').filter(Boolean).map(async (name) => {
    return new Uint8Array(await (await fetch(`recordings/${name}`)).arrayBuffer());
  }));
  demo = new Demo(now(), standard, files, tests);
  packed.forEach((recording) => demo.add_recording(recording));
  tell('scenarios', { groups: Demo.scenarios() });
  setInterval(tick, TICK);
}

// What comes before it has begun waits.
let ready;
onmessage = ({ data }) => {
  if (data.what === 'start') {
    ready = begin(data).catch((problem) => tell('failed', { why: String(problem) }));
    return;
  }
  ready = ready.then(() => {
    if (!demo) return;
    ON[data.what](data);
    deliver();
  });
};
