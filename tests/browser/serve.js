// Serves the demo at the top of the address, and built anew for a folder in it.
// Unknown paths get index.html, because the app does its own routing.
const http = require('http');
const fs = require('fs');
const path = require('path');

const port = Number(process.argv[2]);
const root = process.env.FIRSTBEEP_DEMO;
const FOLDER = '/firstbeep/';
const inFolder = process.env.FIRSTBEEP_DEMO_IN_FOLDER;
if (!root || !port) {
  console.error('Usage: FIRSTBEEP_DEMO=<folder> node serve.js <port>');
  process.exit(1);
}

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
};

http.createServer((request, response) => {
  const { pathname } = new URL(request.url, 'http://localhost');
  const isInFolder = inFolder && pathname.startsWith(FOLDER);
  const from = isInFolder ? inFolder : root;
  const wanted = path.join(from, path.normalize(isInFolder ? pathname.slice(FOLDER.length - 1) : pathname));
  const exists = fs.existsSync(wanted) && fs.statSync(wanted).isFile();
  const file = exists ? wanted : path.join(from, 'index.html');
  response.setHeader('Content-Type', TYPES[path.extname(file)] || 'application/octet-stream');
  fs.createReadStream(file).pipe(response);
}).listen(port, '127.0.0.1');
