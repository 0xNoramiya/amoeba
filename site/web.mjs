// SPDX-License-Identifier: Apache-2.0
// Serves the page over HTTP. The machines use this, and the server itself while there is no machine.
import { createHash } from 'node:crypto';

const hash = (page, tag) =>
  [...page.matchAll(new RegExp(`<${tag}>([^]*?)</${tag}>`, 'g'))]
    .map(([, text]) => `'sha256-${createHash('sha256').update(text).digest('base64')}'`)
    .join(' ');

export function headers(page) {
  return {
    'Content-Security-Policy': `default-src 'none'; script-src ${hash(page, 'script')}; style-src ${hash(page, 'style')}; font-src data:; img-src data:; connect-src 'self' wss:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    'X-Robots-Tag': 'noindex, nofollow, noarchive',
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'no-referrer',
    'Cache-Control': 'no-store',
    // The connection closes after each answer, so that a division does not have to handle idle connections of browsers.
    Connection: 'close',
  };
}

/** `now` returns the site's state, and `come` records that a visitor has come. Only the paths /, /now, /come and
 * /robots.txt exist, and the body of a request is never used. */
export function serve(page, now, come = () => {}) {
  const same = headers(page);
  return (request, response) => {
    const say = (status, kind, body) =>
      response
        .writeHead(status, { ...same, 'Content-Type': kind, 'Content-Length': Buffer.byteLength(body) })
        .end(request.method === 'HEAD' ? '' : body);
    request.on('error', () => {});
    request.resume();
    const path = request.url.split('?', 1)[0];
    if (path === '/robots.txt') return say(200, 'text/plain', 'User-agent: *\nDisallow: /\n');
    if (path === '/come' && request.method === 'POST') {
      come();
      return say(200, 'application/json', JSON.stringify(now()));
    }
    if (request.method !== 'GET' && request.method !== 'HEAD') return say(405, 'text/plain', 'Only GET\n');
    if (path === '/now') return say(200, 'application/json', JSON.stringify(now()));
    if (path === '/') return say(200, 'text/html; charset=utf-8', page);
    return say(404, 'text/plain', 'There is only one page, at /\n');
  };
}

/** Sets short timeouts, so that slow requests cannot occupy the server's connections. */
export function strict(server) {
  Object.assign(server, {
    headersTimeout: 5000,
    requestTimeout: 8000,
    keepAliveTimeout: 1,
    maxHeadersCount: 60,
    maxConnections: 400,
  });
  server.on('clientError', (_, socket) => socket.destroy());
  return server;
}
