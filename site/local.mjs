// SPDX-License-Identifier: Apache-2.0
// Takes the place of the server on your own computer, to work on the page: no virtax, no Amoeba, no cost. The game
// (cell.mjs) and the page are the real ones. Only the division is imitated: the program is stopped for a moment, as by
// the gate, and then told that it is in another machine now. So never use a number from here, and never show it to a
// visitor.
//
//   node site/local.mjs [PORT]      the page is at http://127.0.0.1:8080, or at PORT. The commands go to the next port
//   curl 127.0.0.1:8081/WHAT        WHAT is one of these:
//     stay                          at the next cut you are not among those who move
//     refuse                        the next cut is refused because of a slow disk
//     room, alone, other            the same, for another reason
//     slow                          the next cut takes 9 s
//     long                          the silence of the next cut is 2 s
//     lost                          the next cut reports that one visitor was cut off
//     eight                         all eight machines are taken
//     close                         today's hours are over
//     again                         starts from the beginning
//     friend                        another visitor comes, plays, and cuts too
//     next                          another machine is cut first, for 6 s
//     idle                          starts from the beginning, and asks visitors who do nothing after 5 s
//     full, many                    there is no place for anybody else, or none for your address
//     last                          your machine gets no more newcomers
//     held                          your machine is closed, as if you held most of the machines
//     soon                          the site closes in four minutes
//     money                         the site closes because the money is used up
//     quiet                         no data gets through for 12 s
//     gone                          the first machine dies
//     deaf                          the same, and the server does not answer either for 10 s
//     never                         no machine is ever ready
//     far                           you are far away, so messages arrive in bunches
import { spawn } from 'node:child_process';
import { copyFileSync, mkdtempSync, writeFileSync } from 'node:fs';
import { createServer as http, request } from 'node:http';
import { connect, createServer as tcp } from 'node:net';
import { randomBytes } from 'node:crypto';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { PACE, PROGRAMS, page } from './page.mjs';

const PORT = Number(process.argv[2] ?? 8080),
  CELL = PORT + 2;
const at = mkdtempSync(`${tmpdir()}/amoeba-local-`),
  sleep = (ms) => new Promise((done) => setTimeout(done, ms));
for (const name of ['cell.mjs', 'world.mjs', 'socket.mjs', 'web.mjs', 'door.mjs', 'page.mjs'])
  copyFileSync(fileURLToPath(new URL(name, import.meta.url)), `${at}/${name}`);
let cell = null,
  asked = '180000',
  always = {},
  deaf = 0,
  pairs = new Set(),
  friend = null,
  elsewhere = null,
  letter = 0,
  next = {},
  machines = [],
  cuts = [],
  busy = null,
  programs = [],
  phase = 'empty',
  open = false,
  turn = 0;
const sums = { since: new Date().toISOString().slice(0, 10), cuts: 0, refused: 0, lost: 0, visitors: 0 };
const now = (more) =>
  writeFileSync(
    `${at}/now.json`,
    JSON.stringify({ phase, steps: [], closed: null, sums, slept: true, opens: null, ...more }),
  );

/** Serves the page as it is on the disk now, so that a reload shows a change. */
const front = http(async (call, answer) => {
  if (Date.now() < deaf) return call.socket.destroy();
  if (call.method === 'POST' && phase === 'empty') begin();
  if (call.url === '/')
    answer
      .writeHead(200, {
        'Content-Type': 'text/html; charset=utf-8',
        ...(await import('./web.mjs')).headers(page()),
        Connection: 'close',
      })
      .end(page());
  else
    answer
      .writeHead(200, { 'Content-Type': 'application/json', Connection: 'close' })
      .end((await import('node:fs')).readFileSync(`${at}/now.json`));
}).listen(0, '127.0.0.1');
// Like boxd's proxy: the browser's connection ends here, and a second one goes to the machine.
tcp((one) =>
  one.once('data', (first) => {
    one.pause();
    const other = connect(String(first).startsWith('GET /play') ? CELL : front.address().port, '127.0.0.1', () => {
      other.write(first);
      one.pipe(other);
    });
    // Over a long distance, small messages wait until earlier ones are acknowledged. So they arrive in bunches, one
    // round trip apart.
    const bunch = [],
      far = setInterval(() => {
        for (const some of bunch.splice(0)) one.write(some);
      }, 215);
    other.on('data', (some) => (always.far || bunch.length ? bunch.push(some) : one.write(some)));
    other.on('close', () => clearInterval(far));
    pairs.add(other);
    other.on('close', () => pairs.delete(other));
    for (const [it, that] of [
      [one, other],
      [other, one],
    ]) {
      it.on('error', () => that.destroy());
      it.on('close', () => that.destroy());
    }
  }),
).listen(PORT, '127.0.0.1', () => console.log(`http://127.0.0.1:${PORT}`));

async function begin() {
  phase = 'making';
  const steps = [],
    mine = ++turn;
  for (const [what, took] of [
    ['awake', 640],
    ['disk', 210],
    ['machine', 1150],
    ['program', 480],
    ['open', 160],
  ]) {
    if (mine !== turn) return;
    steps.push({ what, since: Date.now(), took: null });
    now({ steps });
    if (what === 'program') {
      writeFileSync(`${at}/index.html`, page());
      cell = spawn(process.execPath, [`${at}/cell.mjs`, String(CELL), String(CELL + 1), ...PACE], {
        env: { ...process.env, ASKED: asked, AMOEBA_BORN: `${at}/born`, AMOEBA_MOVED: `${at}/moved` },
        stdio: ['ignore', 'ignore', 'inherit'],
      });
    }
    await sleep(took);
    while (always.never && what === 'machine') await sleep(1000);
    if (mine !== turn) return;
    if (what === 'program')
      while (
        !(await ask().then(
          () => true,
          () => false,
        ))
      )
        await sleep(50);
    steps.at(-1).took = took;
    now({ steps });
  }
  machines = [{ letter: 0, from: null, born: Date.now() }];
  letter = 0;
  phase = 'open';
  now();
  open = true;
  for (let i = 0; i < PROGRAMS; i++) join();
}
function join(person = false) {
  const it = { to: connect(CELL, '127.0.0.1'), n: 0, lazy: person ? 0 : Math.random(), since: 0 };
  it.to.on('connect', () =>
    it.to.write(
      `GET /play${person ? '' : '?as=program'} HTTP/1.1\r\nHost: here\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n\r\n`,
    ),
  );
  it.to.on('data', (bytes) => {
    // An update of the world is a binary frame (0x82). Its content begins at byte 2, or at byte 4 if it is longer than
    // 125 bytes.
    if (Date.now() < it.since || bytes[0] !== 0x82 || bytes.length < 40) return;
    const news = bytes.subarray(bytes[1] < 126 ? 2 : 4),
      crumbs = news.readUInt16LE(22),
      to = 24 + 10 * news.readUInt16LE(20) + 4 * Math.floor(Math.random() * crumbs);
    if (!crumbs || news.length < to + 4) return;
    it.since = Date.now() + (person ? 600 : 2500 + 2000 * it.lazy);
    if (person && !next.stay && news[2] & 1 && !(news[2] & 2)) {
      const cut = Buffer.alloc(5);
      cut[0] = 2;
      cut.writeUInt32LE(++it.n, 1);
      it.to.write(Buffer.concat([Buffer.from([0x82, 0x85, 0, 0, 0, 0]), cut]));
    }
    const said = Buffer.alloc(9),
      mask = randomBytes(4);
    said[0] = 1;
    said.writeUInt32LE(++it.n, 1);
    said.writeInt16LE(news.readInt16LE(to), 5);
    said.writeInt16LE(news.readInt16LE(to + 2), 7);
    it.to.write(Buffer.concat([Buffer.from([0x82, 0x89]), mask, said.map((byte, i) => byte ^ mask[i & 3])]));
  });
  it.to.on('error', () => {});
  it.to.on('close', () => {
    programs = programs.filter((one) => one !== it);
    if (friend === it) friend = null;
  });
  if (person) friend = it;
  else programs.push(it);
}

function ask(more = {}) {
  const all = machines.map((it) => ({
    people: 0,
    programs: 6,
    leaving: false,
    ...it,
    ...(it.letter === letter
      ? { people: told.people?.length ?? 1, programs: programs.length, leaving: Boolean(always.last) }
      : {}),
  }));
  const body = JSON.stringify({
    machines: all,
    busy: busy ?? elsewhere,
    cuts: cuts.slice(-8),
    sums,
    closes: always.soon ?? null,
    full: Boolean(always.full),
    short: machines.length >= 8,
    many: always.many ? Object.keys(told.many ?? {}) : [],
    over: [],
    salt: 'local',
    letter,
    forget: null,
    ...more,
  });
  return new Promise((done, fail) => {
    const call = request({ host: '127.0.0.1', port: CELL + 1, method: 'POST', agent: false }, (answer) => {
      let said = '';
      answer.on('data', (some) => {
        said += some;
      });
      answer.on('end', () => done((told = JSON.parse(said))));
    });
    call.on('error', fail);
    call.end(body);
  });
}
let told = {},
  generation = 0;

async function cut(by) {
  const to = [0, 1, 2, 3, 4, 5, 6, 7]
      .filter((it) => !machines.some((one) => one.letter === it))
      .sort((a, b) => (cuts.length > a) - (cuts.length > b))[0],
    how = next,
    one = { at: Date.now(), from: letter, to, ok: true },
    mine = turn;
  next = {};
  busy = { from: letter, next: to, by, ready: true, since: Date.now() };
  await ask();
  await sleep(how.slow ? 9000 : 1300);
  if (how.refuse) {
    Object.assign(one, { ok: false, ...how.refuse });
    sums.refused++;
    cuts.push(one);
    busy = null;
    return ask({ forget: by });
  }
  const go = programs.slice(0, Math.floor(programs.length / 2));
  if (how.stay && friend) go.push(friend);
  cell.kill('SIGSTOP');
  writeFileSync(
    `${at}/moved`,
    JSON.stringify({ callers: go.map((it) => `127.0.0.1:${it.to.localPort}`), at: Date.now() }),
  );
  if (!how.stay) writeFileSync(`${at}/born`, JSON.stringify({ generation: ++generation }));
  await sleep(how.long ? 2000 : 430);
  cell.kill('SIGCONT');
  await sleep(120);
  for (const it of go) it.to.destroy();
  machines.push({ letter: to, from: letter, born: Date.now() });
  if (!how.stay) letter = to;
  Object.assign(one, {
    moved: 8,
    stayed: 7,
    gate: how.long ? 2001 : 431,
    lost: how.lost ? 1 : 0,
    people: how.lost ? 1 : 0,
    took: Date.now() - one.at,
  });
  sums.cuts++;
  sums.lost += one.lost;
  cuts.push(one);
  busy = null;
  await ask();
  // Like Amoeba: a moment later the file also contains the addresses of the mother and of the first machine.
  if (!how.stay) {
    const word = { generation, mother: '127.0.0.1', first: '127.0.0.1' };
    setTimeout(() => {
      if (mine === turn) writeFileSync(`${at}/born`, JSON.stringify(word));
    }, 700);
  }
  // These timers are valid for this turn only: after `again` there are other machines with the same letters.
  for (let i = go.length; i--;)
    setTimeout(() => {
      if (mine === turn) join();
    }, 400 * i);
  const left = one.from === letter ? to : one.from;
  setTimeout(() => {
    if (mine === turn) machines = machines.filter((it) => it.letter !== left || it.held);
  }, 25_000);
}

/** Ends everything at once. `then` is the server's phase afterwards. */
function reset(then) {
  open = false;
  cell?.kill('SIGKILL');
  programs = [];
  machines = [];
  cuts = [];
  busy = elsewhere = friend = null;
  always = {};
  next = {};
  told = {};
  turn++;
  phase = then;
  now();
}
const REFUSED = {
  refuse: {
    kind: 'disk',
    why: 'the disk is too slow for her now: it takes 41 MB a second, so her 230 MB would take about 6 s, and 5 s is the most it may (--written-within). Nothing was done to her',
  },
  room: {
    kind: 'room',
    why: 'there is no room for a daughter: 0.2 GiB of memory left, and she needs 0.3. Nothing was done to her',
  },
  alone: { kind: 'alone', why: 'she has only one caller. Nothing was done to her' },
  other: { kind: 'other', why: 'virtax did not answer within 10 s. Nothing was done to her' },
};

http(async (call, answer) => {
  const what = call.url.slice(1);
  if (['stay', 'slow', 'long', 'lost'].includes(what)) next[what] = true;
  else if (what in REFUSED) next.refuse = REFUSED[what];
  else if (['full', 'many', 'last', 'never', 'far'].includes(what)) always[what] = true;
  else if (what === 'soon') always.soon = Date.now() + 240_000;
  else if (what === 'friend') join(true);
  else if (what === 'next') {
    if (!machines.some((it) => it.letter === 2))
      machines.push({ letter: 2, from: 0, born: Date.now(), people: 2, held: true });
    elsewhere = { from: 2, next: 3, by: 1, ready: true, since: Date.now() };
    setTimeout(() => {
      elsewhere = null;
    }, 6000);
  } else if (what === 'quiet') {
    const all = [...pairs];
    for (const it of all) it.pause();
    setTimeout(() => {
      for (const it of all) it.resume();
    }, 12_000);
  } else if (what === 'held')
    await ask({
      dismiss: {
        people: true,
        why: 'Most of the machines were held from your address alone, and somebody else has waited for one for a minute.',
      },
    });
  else if (what === 'gone' || what === 'deaf') {
    if (what === 'deaf') deaf = Date.now() + 10_000;
    reset('broken');
    setTimeout(() => {
      if (phase === 'broken') {
        phase = 'empty';
        now();
      }
    }, 9000);
  } else if (what === 'eight')
    machines = [0, 1, 2, 3, 4, 5, 6, 7].map((it) => ({
      letter: it,
      from: 0,
      born: Date.now(),
      people: 1 + (it % 3),
      ...machines.find((one) => one.letter === it),
      held: true,
    }));
  else if (what === 'close' || what === 'money') {
    await ask({
      closing:
        what === 'close'
          ? "Today's hours are over. It opens again at midnight, UTC."
          : 'The money for this is used up.',
    });
    open = false;
    phase = 'closed';
    now(what === 'close' ? { closed: 'day', opens: Math.floor(Date.now() / 864e5 + 1) * 864e5 } : { closed: 'money' });
    setTimeout(() => cell.kill(), 1500);
  } else if (what === 'again' || what === 'idle') {
    asked = what === 'idle' ? '5000' : '180000';
    reset('empty');
  } else
    return answer
      .writeHead(404)
      .end(
        'stay slow long lost refuse room alone other eight close again friend next idle full many last held soon money quiet gone deaf never far\n',
      );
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
    if (said.wish && machines.length < 8 && !elsewhere) await cut(said.wish);
  } catch (error) {
    if (open) console.log(String(error));
  }
}
