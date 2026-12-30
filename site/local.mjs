// SPDX-License-Identifier: Apache-2.0
// Plays the server on your own computer, to work on the page: no virtax, no Amoeba, no cost. The game is the real one
// (cell.mjs), and so is the page. Only the division is played: the program is stopped for a moment, as at the gate, and then
// told that it is another machine now. So never take a number from here, and never show it to a visitor.
//
//   node site/local.mjs [PORT]      the page is at http://127.0.0.1:8080, or at PORT, and what follows at the next one
//   curl 127.0.0.1:8081/WHAT        stay: at the next cut you are not among those who move. refuse: it is refused, for a
//                                   slow disk. slow: it takes 6 s. lost: it cuts somebody off.
//                                   eight: all eight machines are taken. close: the day is over. again: from the beginning
import { spawn } from 'node:child_process';
import { copyFileSync, mkdtempSync, writeFileSync } from 'node:fs';
import { createServer as http, request } from 'node:http';
import { connect, createServer as tcp } from 'node:net';
import { randomBytes } from 'node:crypto';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { page } from './page.mjs';

const PORT = Number(process.argv[2] ?? 8080);
const at = mkdtempSync(`${tmpdir()}/amoeba-local-`), sleep = (ms) => new Promise((done) => setTimeout(done, ms));
for (const name of ['cell.mjs', 'world.mjs', 'socket.mjs', 'web.mjs', 'door.mjs', 'page.mjs']) copyFileSync(fileURLToPath(new URL(name, import.meta.url)), `${at}/${name}`);
let cell = null, letter = 0, next = {}, machines = [], cuts = [], busy = null, programs = [], phase = 'empty', open = false, turn = 0;
const sums = { since: new Date().toISOString().slice(0, 10), cuts: 0, refused: 0, lost: 0, visitors: 0 };
const now = (more) => writeFileSync(`${at}/now.json`, JSON.stringify({ phase, steps: [], closed: null, sums, slept: true, opens: null, ...more }));

/** The page as it is on the disk now, so that a reload shows a change. */
const front = http(async (call, answer) => {
  if (call.method === 'POST' && phase === 'empty') begin();
  if (call.url === '/' ) answer.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', ...(await import('./web.mjs')).headers(page()), Connection: 'close' }).end(page());
  else answer.writeHead(200, { 'Content-Type': 'application/json', Connection: 'close' }).end((await import('node:fs')).readFileSync(`${at}/now.json`));
}).listen(0, '127.0.0.1');
// Like boxd's proxy: your browser's connection ends here, and another one goes on to the machine.
tcp((one) => one.once('data', (first) => {
  one.pause();
  const other = connect(String(first).startsWith('GET /play') ? 7900 : front.address().port, '127.0.0.1', () => { other.write(first); one.pipe(other); other.pipe(one); });
  for (const [it, that] of [[one, other], [other, one]]) { it.on('error', () => that.destroy()); it.on('close', () => that.destroy()); }
})).listen(PORT, '127.0.0.1', () => console.log(`http://127.0.0.1:${PORT}`));

async function begin() {
  phase = 'making'; const steps = [], mine = ++turn;
  for (const [what, took] of [['awake', 640], ['disk', 210], ['machine', 1150], ['program', 480], ['open', 160]]) {
    steps.push({ what, since: Date.now(), took: null }); now({ steps });
    if (what === 'program') {
      writeFileSync(`${at}/index.html`, page());
      cell = spawn(process.execPath, [`${at}/cell.mjs`, '7900', '7901'], { env: { ...process.env, AMOEBA_BORN: `${at}/born`, AMOEBA_MOVED: `${at}/moved` }, stdio: ['ignore', 'ignore', 'inherit'] });
    }
    await sleep(took); steps.at(-1).took = took; now({ steps });
  }
  if (mine !== turn) return;
  machines = [{ letter: 0, from: null, born: Date.now() }]; letter = 0; phase = 'open'; now(); open = true;
  for (let i = 0; i < 14; i++) join();
}
function join() {
  const it = { to: connect(7900, '127.0.0.1'), n: 0, lazy: Math.random(), since: 0 };
  it.to.on('connect', () => it.to.write(`GET /play?as=program HTTP/1.1\r\nHost: here\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n\r\n`));
  it.to.on('data', (bytes) => {
    // One look at the world: 2 is a binary frame, and it begins four bytes later when it is longer than 125.
    if (Date.now() < it.since || bytes[0] !== 0x82 || bytes.length < 40) return;
    const news = bytes.subarray(bytes[1] < 126 ? 2 : 4), crumbs = news.readUInt16LE(22), to = 24 + 10 * news.readUInt16LE(20) + 4 * Math.floor(Math.random() * crumbs);
    if (!crumbs || news.length < to + 4) return;
    it.since = Date.now() + 2500 + 2000 * it.lazy;
    const said = Buffer.alloc(9), mask = randomBytes(4);
    said[0] = 1; said.writeUInt32LE(++it.n, 1); said.writeInt16LE(news.readInt16LE(to), 5); said.writeInt16LE(news.readInt16LE(to + 2), 7);
    it.to.write(Buffer.concat([Buffer.from([0x82, 0x89]), mask, said.map((byte, i) => byte ^ mask[i & 3])]));
  });
  it.to.on('error', () => {}); it.to.on('close', () => { programs = programs.filter((one) => one !== it); });
  programs.push(it);
}

function ask(more = {}) {
  const all = machines.map((it) => ({ people: 0, programs: 7, leaving: false, ...it, ...(it.letter === letter ? { people: 1, programs: programs.length } : {}) }));
  const body = JSON.stringify({ machines: all, busy, cuts: cuts.slice(-8), sums, closes: null, full: false, short: machines.length >= 8, many: [], over: [], salt: 'local', letter, forget: null, ...more });
  return new Promise((done, fail) => { const call = request({ host: '127.0.0.1', port: 7901, method: 'POST', agent: false }, (answer) => { let said = ''; answer.on('data', (some) => { said += some; }); answer.on('end', () => done(JSON.parse(said))); }); call.on('error', fail); call.end(body); });
}

async function cut(by) {
  const to = [0, 1, 2, 3, 4, 5, 6, 7].filter((it) => !machines.some((one) => one.letter === it)).sort((a, b) => (sums.cuts > a) - (sums.cuts > b))[0], how = next, one = { at: Date.now(), from: letter, to, ok: true }, mine = turn; next = {};
  busy = { from: letter, next: to, by, ready: true, since: Date.now() };
  await ask(); await sleep(how.slow ? 6000 : 1300);
  if (how.refuse) {
    Object.assign(one, { ok: false, kind: 'disk', why: 'the disk is too slow for her now: it takes 41 MB a second, so her 230 MB would take about 6 s, and 5 s is the most it may (--written-within). Nothing was done to her' });
    sums.refused++; cuts.push(one); busy = null; return ask({ forget: by });
  }
  const go = programs.slice(0, Math.floor(programs.length / 2));
  cell.kill('SIGSTOP');
  writeFileSync(`${at}/moved`, JSON.stringify({ callers: go.map((it) => `127.0.0.1:${it.to.localPort}`), at: Date.now() }));
  if (!how.stay) writeFileSync(`${at}/born`, JSON.stringify({ at: Date.now() }));
  await sleep(430); cell.kill('SIGCONT'); await sleep(120);
  for (const it of go) it.to.destroy();
  machines.push({ letter: to, from: letter, born: Date.now() });
  if (!how.stay) letter = to;
  Object.assign(one, { moved: 8, stayed: 7, gate: 431, lost: how.lost ? 1 : 0, people: how.lost ? 1 : 0, took: Date.now() - one.at });
  sums.cuts++; sums.lost += one.lost; cuts.push(one); busy = null; await ask();
  // What comes later is for this turn only: after `again` there are other machines with the same letters.
  for (let i = go.length; i--;) setTimeout(() => { if (mine === turn) join(); }, 400 * i);
  const left = one.from === letter ? to : one.from;
  setTimeout(() => { if (mine === turn) machines = machines.filter((it) => it.letter !== left || it.held); }, 25_000);
}

http(async (call, answer) => {
  const what = call.url.slice(1);
  if (['stay', 'refuse', 'slow', 'lost'].includes(what)) next[what] = true;
  else if (what === 'eight') machines = [0, 1, 2, 3, 4, 5, 6, 7].map((it) => ({ letter: it, from: 0, born: Date.now(), people: 1 + it % 3, ...machines.find((one) => one.letter === it), held: true }));
  else if (what === 'close') { await ask({ closing: "Today's hours are over. It opens again at midnight, UTC." }); open = false; phase = 'closed'; now({ closed: 'day', opens: Math.floor(Date.now() / 864e5 + 1) * 864e5 }); setTimeout(() => cell.kill(), 1500); }
  else if (what === 'again') { open = false; cell?.kill('SIGKILL'); programs = []; machines = []; cuts = []; busy = null; turn++; phase = 'empty'; now(); }
  else return answer.writeHead(404).end('stay refuse slow lost eight close again\n');
  answer.end('done\n');
}).listen(PORT + 1, '127.0.0.1');

now();
process.on('exit', () => cell?.kill('SIGKILL'));
for (const it of ['SIGINT', 'SIGTERM']) process.on(it, () => process.exit());
for (;;) {
  await sleep(200);
  if (!open) continue;
  try {
    const said = await ask();
    if (said.wish && machines.length < 8) await cut(said.wish);
  } catch (error) { if (open) console.log(String(error)); }
}
