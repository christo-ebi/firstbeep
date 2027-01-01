// Stands between the app and the pretend server, which runs in a worker. The app
// opens a WebSocket and asks for files as always. What it gets comes from here.
//
// Loaded before the app, and only in the demo. See build.sh.
(() => {
  const KEPT = 'demo.files';
  /** Where the app is: `/`, or a folder such as `/firstbeep/`. This file is in demo/ there. */
  const TOP = new URL('..', document.currentScript.src).pathname;
  const inApp = (path) => (path.startsWith(TOP) ? path.slice(TOP.length - 1) : path);
  const PRESENT = '/recordings/demo.db';
  // What the pretend server answers. Everything else is a file of the page.
  const ANSWERS = /^\/(sign-in|sign-out|tests\.txt|bench|runsheets|recordings)(\/|\.txt|$)/;
  const read = (key) => { try { return localStorage.getItem(key) || ''; } catch { return ''; } };
  const keep = (key, value) => { try { localStorage.setItem(key, value); } catch { /* A private window. */ } };

  const worker = new Worker(`${TOP}demo/worker.js`, { type: 'module' });
  const tell = (what, more) => worker.postMessage({ what, ...more });
  const sockets = new Map();
  const questions = new Map();
  const listeners = [];
  let last = 0;

  const RealSocket = window.WebSocket;
  /** As much of a WebSocket as the app uses. */
  class DemoSocket {
    constructor(address) {
      if (!new URL(address, location.href).pathname.endsWith('/link')) return new RealSocket(address);
      this.number = last += 1;
      this.readyState = RealSocket.CONNECTING;
      sockets.set(this.number, this);
      tell('open', { number: this.number });
    }

    send(bytes) {
      // A copy, because the app uses the memory again at once.
      tell('take', { number: this.number, bytes: bytes.slice() });
    }

    close() {
      if (sockets.delete(this.number)) tell('close', { number: this.number });
      this.readyState = RealSocket.CLOSED;
    }
  }
  for (const state of ['CONNECTING', 'OPEN', 'CLOSING', 'CLOSED']) DemoSocket[state] = RealSocket[state];
  window.WebSocket = DemoSocket;

  const realFetch = window.fetch.bind(window);
  window.fetch = (target, options = {}) => {
    const address = new URL(target.url || target, location.href);
    const asked = inApp(address.pathname);
    if (address.origin !== location.origin || !ANSWERS.test(asked)) return realFetch(target, options);
    const number = last += 1;
    const path = decodeURIComponent(asked + address.search);
    const body = typeof options.body === 'string' ? options.body : '';
    tell('ask', { number, method: options.method || 'GET', path, body });
    return new Promise((answer) => questions.set(number, answer));
  };

  const ON = {
    opened({ number }) {
      const socket = sockets.get(number);
      if (!socket) return;
      socket.readyState = RealSocket.OPEN;
      socket.onopen?.(new Event('open'));
    },
    message({ number, bytes }) {
      sockets.get(number)?.onmessage?.(new MessageEvent('message', { data: bytes }));
    },
    closed({ number }) {
      const socket = sockets.get(number);
      if (!socket) return;
      sockets.delete(number);
      socket.readyState = RealSocket.CLOSED;
      socket.onclose?.(new Event('close'));
    },
    answer({ number, status, text }) {
      questions.get(number)?.(new Response(status === 204 ? null : text, { status }));
      questions.delete(number);
    },
    files: ({ text }) => keep(KEPT, text),
    failed: ({ why }) => window.firstbeepProblem?.('crash', why),
  };
  worker.onmessage = ({ data }) => {
    ON[data.what]?.(data);
    listeners.forEach((listener) => listener(data));
  };
  worker.onerror = (event) => ON.failed({ why: event.message });

  // Files of the recording that is being made do not exist here.
  addEventListener('click', (event) => {
    const link = event.target.closest?.('a[href*="/recordings/"]');
    const path = link && inApp(new URL(link.href).pathname);
    if (!path || !(path.startsWith(PRESENT) || path.endsWith('.db'))) return;
    event.preventDefault();
    event.stopPropagation();
    tell('say', { text: 'The demo has reports and tables only for its earlier recordings. Open one of them on the Recordings page' });
  }, true);

  const standard = read('gl.standard') || 'pus';
  tell('start', { standard, files: read(`${KEPT}.${standard}`) });
  // Commands differ between the standards, and so do runsheets and alerts.
  ON.files = ({ text }) => keep(`${KEPT}.${standard}`, text);

  /** For panel.js. */
  window.firstbeepDemo = {
    standard,
    /** The address of something in the app, such as `/events`. */
    link: (address) => TOP + address.slice(1),
    listen: (listener) => listeners.push(listener),
    play: (id) => tell('play', { id }),
    stop: () => tell('stop'),
    useStandard(key) {
      keep('gl.standard', key);
      location.reload();
    },
    read,
    keep,
  };
})();
