/**
 * Serves every built design on its own port and opens all of them in the default browser.
 *
 * Run `npm run build:all` first. Pass `--no-open` to only start the servers.
 */
import { spawn } from 'node:child_process';
import { readdirSync, statSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const FIRST_PORT = 4331;
const TYPES = {
  '.css': 'text/css',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
  '.xml': 'application/xml',
};

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const designs = readdirSync(dist).filter((name) => statSync(path.join(dist, name)).isDirectory());

/** Reads a file of the site. Returns `undefined` if it does not exist or is outside the site directory. */
async function read(root, url) {
  try {
    const { pathname } = new URL(url, 'http://localhost');
    const file = path.join(root, decodeURIComponent(pathname), pathname.endsWith('/') ? 'index.html' : '');
    if (!file.startsWith(root + path.sep)) return undefined;
    return { type: TYPES[path.extname(file)] ?? 'application/octet-stream', body: await readFile(file) };
  } catch {
    return undefined;
  }
}

function openInBrowser(url) {
  const [command, args] =
    process.platform === 'win32'
      ? ['cmd', ['/c', 'start', '', url]]
      : [process.platform === 'darwin' ? 'open' : 'xdg-open', [url]];
  spawn(command, args, { stdio: 'ignore', detached: true })
    .on('error', () => console.error(`Cannot open the browser. Open ${url} manually.`))
    .unref();
}

designs.forEach((design, index) => {
  const root = path.join(dist, design);
  const port = FIRST_PORT + index;
  const url = `http://localhost:${port}/`;

  createServer(async (request, response) => {
    const file = await read(root, request.url);
    if (file) {
      response.writeHead(200, { 'content-type': file.type }).end(file.body);
    } else {
      const notFound = await read(root, '/404.html');
      response.writeHead(404, { 'content-type': 'text/html; charset=utf-8' }).end(notFound?.body);
    }
  }).listen(port, 'localhost', () => {
    console.log(`${design}: ${url}`);
    if (!process.argv.includes('--no-open')) openInBrowser(url);
  });
});
