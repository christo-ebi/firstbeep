// A bad network between a browser and a real server: slow, late, silent or
// breaking, as a test wants it.
const net = require('net');

/**
 * Listens on a port of its own and passes everything on to `port`.
 *
 * What the test can change at any time:
 * - `late`: what comes from the server arrives so many milliseconds later
 * - `rate`: so many bytes a second fit through, all connections together
 * - `isMute(connection)`: nothing comes through this one any more
 * - `onData(connection)`: called for each part from the server
 *
 * A connection has a `path`, a `number` among those with the same path, the
 * `bytes` that have come, and `cut()`.
 */
async function badLink(port) {
  const count = {};
  const link = { late: 0, rate: Infinity, isMute: () => false, onData: () => {}, connections: [] };
  let free = 0;
  const server = net.createServer((browser) => {
    const far = net.connect(port, '127.0.0.1');
    const end = () => { browser.destroy(); far.destroy(); };
    const connection = { path: '', number: 0, bytes: 0, cut: end };
    link.connections.push(connection);
    const waiting = [];
    for (const side of [browser, far]) side.on('error', end);
    browser.on('close', end);
    browser.on('data', (data) => {
      const [, path] = /^GET (\S+) HTTP/.exec(data.toString('latin1')) || [];
      if (path) {
        connection.path = path;
        connection.number = count[path] = (count[path] || 0) + 1;
      }
      if (!link.isMute(connection)) far.write(data);
    });
    far.on('data', (data) => {
      const now = Date.now();
      free = Math.max(free, now) + (data.length / link.rate) * 1000;
      waiting.push([Math.max(free, now + link.late), data]);
      // Like a network, it does not hold more than a few seconds of data.
      if (free > now + 2000) {
        far.pause();
        setTimeout(() => far.resume(), free - now - 2000);
      }
    });
    let isOver = false;
    far.on('close', () => { isOver = true; });
    const timer = setInterval(() => {
      while (waiting.length && waiting[0][0] <= Date.now() && !link.isMute(connection)) {
        const [, data] = waiting.shift();
        connection.bytes += data.length;
        browser.write(data);
        link.onData(connection);
      }
      if (isOver && !waiting.length) browser.end();
    }, 5);
    browser.on('close', () => clearInterval(timer));
  });
  await new Promise((resolve) => { server.listen(0, '127.0.0.1', resolve); });
  link.address = `http://127.0.0.1:${server.address().port}`;
  link.close = () => {
    link.connections.forEach((connection) => connection.cut());
    server.close();
  };
  return link;
}

module.exports = { badLink };
