// SPDX-License-Identifier: Apache-2.0
// node --test site/*.test.mjs          needs no server and no virtax
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import * as rules from './rules.mjs';
import { page } from './page.mjs';
import { headers } from './web.mjs';
import { moves, whoLeaves, World, RADIUS } from './world.mjs';

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

test('whoever cuts is among those who move, whatever port they call from', () => {
  for (let programs = 1; programs < 9; programs++)
    for (let people = 1; people < 9; people++) {
      const ours = Array.from({ length: programs }, (_, at) => `10.9.9.9:${60000 - 777 * at}`),
        theirs = Array.from({ length: people }, (_, at) => `10.33.0.2:${900 + 9101 * at}`);
      for (const who of theirs) {
        const all = [...theirs, ...ours].sort(),
          goes = whoLeaves(all, ours, who);
        assert.ok(
          moves(
            all.filter((it) => it !== goes),
            who,
          ),
          `${programs} programs, ${people} people`,
        );
        assert.ok(!theirs.includes(goes));
      }
    }
});

test('the order is by number, not by letter', () => {
  assert.equal(moves(['10.33.0.2:9000', '10.33.0.2:10000'], '10.33.0.2:10000'), true);
  assert.equal(moves(['10.9.9.9:1', '10.33.0.2:1'], '10.33.0.2:1'), true);
});

test("nobody is cut off for another's wish", () => {
  const full = Array.from({ length: 8 }, (_, letter) => ({ letter, people: [letter], programs: [] }));
  assert.equal(rules.makesRoom(full), null);
  full[0].people = [];
  assert.equal(rules.makesRoom(full), null, 'and the first machine never goes');
  full[5].people = [];
  assert.equal(rules.makesRoom(full).letter, 5);
});

test('when all machines have people, the smallest gets no newcomers, and one at a time', () => {
  const full = [1, 3, 2, 3, 3, 3, 3, 3].map((people, letter) => ({ letter, people: Array(people).fill(1) }));
  assert.equal(rules.lastsLeast(full, full[4]).letter, 2);
  assert.notEqual(rules.lastsLeast(full, full[2]).letter, 2, 'and not the one that is to be cut');
  full[5].leaving = true;
  assert.equal(rules.lastsLeast(full, full[4]), null);
});

test('one visitor with many connections cannot keep the others from cutting', () => {
  const held = Array.from({ length: 8 }, (_, letter) => ({ letter, people: [letter, 9], many: { aaaaaaaaaaaa: 2 } }));
  held[4].people = [4];
  assert.equal(rules.heldByOne(held, 'bbbbbbbbbbbb').letter, 4);
  assert.equal(rules.heldByOne(held, 'aaaaaaaaaaaa'), null, 'people who share an address keep their places');
  for (const at of [0, 1, 2]) held[at].many.cccccccccccc = 1;
  assert.equal(rules.heldByOne(held, 'bbbbbbbbbbbb'), null);
});

test('who hung up is not counted as cut off, and who broke off is', () => {
  assert.deepEqual(
    rules.cutOff(
      [1, 2, 3, 4],
      [[1], [2]],
      [
        { id: 3, how: 'bye' },
        { id: 4, how: 'broke' },
      ],
    ),
    [4],
  );
});

test('nothing a machine says is more than numbers', () => {
  const said = rules.report({
    settled: '1; rm -rf /',
    wish: { a: 1 },
    full: 'yes',
    people: [1, '2', -3, 4.5, null, 6],
    programs: 'x',
    left: [{ id: 7, how: '$(id)' }],
    many: { '0123456789ab': 3, '../../etc': 9, abcdefabcdef: 'x' },
  });
  assert.deepEqual(said, {
    settled: 0,
    wish: null,
    full: false,
    people: [1, 6],
    programs: [],
    left: [{ id: 7, how: 'broke' }],
    many: { '0123456789ab': 3 },
    waits: null,
  });
  assert.deepEqual(rules.report(null).people, []);
});

test('a reason names no machine and no address', () => {
  const why = rules.plain('amoeba: mch_0123abcd at 10.64.3.9:7000 is not in /var/lib/amoeba/state');
  assert.ok(!/mch_|10\.64|var/.test(why), why);
});

test('a letter comes again as late as possible', () => {
  assert.equal(rules.nextLetter([0, 1], { 0: 5, 1: 6 }), 2);
  assert.equal(rules.nextLetter([0, 1, 2, 3, 4, 5], { 0: 1, 1: 2, 2: 3, 3: 4, 4: 5, 5: 6, 6: 9, 7: 8 }), 7);
  assert.equal(rules.nextLetter([0, 1, 2, 3, 4, 5, 6, 7], {}), null);
});

test('hours are counted by the day, and sleep is not', () => {
  const noon = Date.UTC(2026, 11, 30, 12);
  let day = rules.count(null, noon, 200);
  day = rules.count(day, noon + 1000, 1000);
  assert.equal(day.awake, 1.2);
  assert.equal(rules.count(day, noon, 9_000_000).awake, 1.2);
  assert.equal(rules.count(day, noon + 86_400_000, 1000).awake, 1);
  assert.equal(rules.midnight(noon), Date.UTC(2026, 11, 31));
});

test('nobody leaves the dish, wherever they say they want to go', () => {
  const world = new World(),
    it = world.enter(true);
  for (const [x, y] of [
    [32767, -32768],
    [NaN, 0],
    [0, 0],
    [-32768, 0],
  ]) {
    if (!Number.isNaN(x)) world.aim(it, x, y);
    for (let i = 0; i < 300; i++) world.step();
    assert.ok(Math.hypot(it.x, it.y) <= RADIUS);
  }
});

test('the page may do nothing but what is in it, and names nothing it should not', () => {
  const whole = page(),
    policy = headers(whole)['Content-Security-Policy'];
  assert.match(policy, /default-src 'none'/);
  assert.equal(policy.match(/'sha256-/g).length, 2);
  assert.ok(!/https?:\/\/(?!www\.w3\.org)/.test(whole), 'an address in the page');
  const words = whole.replace(/base64,[^)"]*/g, '');
  assert.ok(!/\u2014/.test(words));
  // The page must not contain any of the sample data that it was designed with.
  assert.ok(
    !/simulat|scenario|demo|preview|mock|fake/i.test(words),
    words.match(/.{40}(simulat|scenario|demo|preview|mock|fake).{40}/i)?.[0],
  );
});

/** Starts the program of a machine. `keeper` sends it a message as the keeper does. */
async function cell(t, port) {
  const dir = mkdtempSync(join(tmpdir(), 'cell-'));
  for (const name of ['cell.mjs', 'world.mjs', 'socket.mjs', 'web.mjs'])
    writeFileSync(join(dir, name), readFileSync(new URL(name, import.meta.url)));
  writeFileSync(join(dir, 'index.html'), '<script>1</script><style>a{}</style>');
  const child = spawn(process.execPath, [join(dir, 'cell.mjs'), String(port), String(port + 1)], {
    env: { ...process.env, AMOEBA_BORN: join(dir, 'born'), AMOEBA_MOVED: join(dir, 'moved') },
  });
  t.after(() => child.kill('SIGKILL'));
  await new Promise((done) => child.stdout.once('data', done));
  let known = { machines: [], busy: null, cuts: [], salt: 's', many: [], letter: 0, forget: null };
  const keeper = async (more = {}) =>
    (
      await fetch(`http://127.0.0.1:${port + 1}/`, {
        method: 'POST',
        body: JSON.stringify((known = { ...known, ...more })),
      })
    ).json();
  await keeper();
  return { dir, keeper, port };
}
async function caller({ port }, more = '', path = '/play') {
  const socket = connect(port, '127.0.0.1'),
    it = { socket, texts: [], numbers: [], letters: [], status: null, code: null, ended: false };
  let unread = Buffer.alloc(0),
    number = 0;
  socket.on('error', () => {});
  socket.on('close', () => {
    it.ended = true;
  });
  socket.write(
    `GET ${path} HTTP/1.1\r\nHost: here\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${'A'.repeat(24)}\r\n${more}\r\n`,
  );
  socket.on('data', (bytes) => {
    unread = Buffer.concat([unread, bytes]);
    if (it.status === null) {
      const end = unread.indexOf('\r\n\r\n');
      if (end < 0) return;
      it.status = Number(unread.toString('latin1', 9, 12));
      unread = unread.subarray(end + 4);
    }
    while (unread.length >= 2) {
      const [length, head] =
        unread[1] < 126 ? [unread[1], 2] : [unread.length > 3 ? unread.readUInt16BE(2) : Infinity, 4];
      if (unread.length < head + length) return;
      const payload = unread.subarray(head, head + length),
        opcode = unread[0] & 15;
      unread = unread.subarray(head + length);
      if (opcode === 1) {
        const said = JSON.parse(payload);
        it.texts.push(said);
        it.numbers.push(said.n);
        it.letters.push(said.m);
      }
      if (opcode === 2) {
        it.numbers.push(payload.readUInt32LE(4));
        it.letters.push(payload[1]);
        it.last = Buffer.from(payload);
      }
      if (opcode === 8) it.code = payload.readUInt16BE(0);
    }
  });
  it.say = (type, ...rest) => {
    const body = Buffer.from([type, 0, 0, 0, 0, ...rest]);
    body.writeUInt32LE(++number, 1);
    socket.write(Buffer.concat([Buffer.from([0x82, 0x80 | body.length, 0, 0, 0, 0]), body]));
  };
  // Waits until the caller is let in, refused or disconnected, and the first messages have been read.
  for (let i = 0; i < 200 && !it.ended && !it.numbers.length && it.code === null; i++) await sleep(20);
  await sleep(100);
  return it;
}

test('a machine goes on as another one, and no message is missing', async (t) => {
  const it = await cell(t, 17310),
    one = await caller(it),
    other = await caller(it, '', '/play?as=program');
  assert.equal(one.status, 101);
  await it.keeper({ busy: { from: 0, next: 3, by: one.texts[0].you, ready: true } });
  writeFileSync(join(it.dir, 'born'), '{"generation":1}');
  writeFileSync(join(it.dir, 'moved'), JSON.stringify({ callers: [`127.0.0.1:${other.socket.localPort}`] }));
  await sleep(300);
  const said = await it.keeper({ busy: null, letter: 3 });
  assert.deepEqual([said.settled, said.people, said.programs], [1, [one.texts[0].you], []]);
  assert.deepEqual(
    one.numbers,
    one.numbers.map((_, at) => at + 1),
  );
  assert.deepEqual([...new Set(one.letters)], [0, 3]);
  assert.deepEqual(one.texts.find((text) => text.parted).parted, [other.texts[0].you]);
});

test('a machine is born once, even when Amoeba writes it down twice', async (t) => {
  const it = await cell(t, 17340),
    one = await caller(it),
    born = (word) => writeFileSync(join(it.dir, 'born'), JSON.stringify(word));
  await it.keeper({ busy: { from: 0, next: 2, by: one.texts[0].you, ready: true } });
  born({ family: 'f', generation: 1 });
  await sleep(200);
  // About a second later Amoeba adds the addresses of the mother and of the first machine to the file. By then the cut
  // of another machine may have begun.
  await it.keeper({ letter: 2, busy: { from: 1, next: 3, by: 99, ready: true } });
  born({ family: 'f', generation: 1, mother: 'm', first: 'a' });
  await sleep(200);
  assert.deepEqual([...new Set(one.letters)], [0, 2]);
  // A daughter of this machine is the next generation.
  await it.keeper({ letter: 2, busy: { from: 2, next: 4, by: one.texts[0].you, ready: true } });
  born({ family: 'f', generation: 2 });
  await sleep(200);
  assert.deepEqual([...new Set(one.letters)], [0, 2, 4]);
});

test('somebody who sends far too much waits, and takes nothing from the others', async (t) => {
  const it = await cell(t, 17320),
    calm = await caller(it),
    loud = await caller(it);
  const before = calm.numbers.length;
  for (let i = 0; i < 20_000; i++) loud.say(3);
  await sleep(2000);
  assert.ok(!loud.ended);
  assert.ok(loud.last.readUInt32LE(8) < 3400, `${loud.last.readUInt32LE(8)} heard`);
  assert.ok(calm.numbers.length - before > 30, `${calm.numbers.length - before} messages in two seconds`);
});

test('whoever does not keep to the rules is hung up on, and the others stay', async (t) => {
  const it = await cell(t, 17330),
    calm = await caller(it),
    long = await caller(it),
    bare = await caller(it),
    odd = await caller(it);
  long.socket.write(Buffer.concat([Buffer.from([0x82, 0xfe, 4, 0]), Buffer.alloc(1028)]));
  bare.socket.write(Buffer.from([0x82, 2, 1, 1]));
  odd.socket.write(Buffer.concat([Buffer.from([0x82, 0x83, 0, 0, 0, 0]), Buffer.from('abc')]));
  assert.equal((await caller(it, 'Origin: https://elsewhere\r\n')).status, 403);
  assert.equal((await caller(it, '', '/other')).status, 404);
  await sleep(200);
  assert.deepEqual([long.code, bare.code, odd.code, calm.code], [1009, 1009, null, null]);
  assert.equal((await it.keeper()).people.length, 2);
  const crowd = await Promise.all(Array.from({ length: 30 }, () => caller(it)));
  assert.equal(
    crowd.filter((one) => one.code === 4006).length,
    8,
    'no more than 24 from one address, however fast they come',
  );
  await it.keeper({ full: true });
  assert.equal((await caller(it)).code, 4005);
});

test('one day is open around the clock, and its money is kept until then', () => {
  const day = 86_400_000,
    whole = rules.wholeDay('2027-01-03:4.5'),
    at = whole.from,
    set = { hours: 8, floor: 5, whole };
  const is = (now, awake, balance) => {
    const it = rules.limits(set, now, awake, balance);
    return [it.closed, it.opens];
  };
  assert.equal(new Date(at).toISOString(), '2027-01-03T00:00:00.000Z');
  // Before it: eight hours a day, and only what is above its money.
  assert.deepEqual(is(at - 1, 0, 9.5), [null, null]);
  assert.deepEqual(is(at - 1, 0, 9.49), ['day', at]);
  assert.deepEqual(is(at - 1, 0, 4.99), ['money', null]);
  assert.deepEqual(is(at - 2 * day, 8 * 3600, 18), ['day', at - day]);
  // The day itself.
  for (const now of [at, at + day - 1]) {
    assert.deepEqual(is(now, 86_000, 5), [null, null]);
    assert.deepEqual(is(now, 0, 4.99), ['money', null]);
  }
  assert.equal(rules.limits(set, at, 86_000, 9).rest, Infinity);
  // After it, as before, but with no money to keep.
  assert.deepEqual(is(at + day, 0, 5), [null, null]);
  assert.deepEqual(is(at + day, 8 * 3600, 5), ['day', at + 2 * day]);
  // Without such a day, and while the balance is not known.
  assert.deepEqual(rules.limits({ hours: 8, floor: 5, whole: rules.wholeDay('') }, at, 8 * 3600, null).closed, 'day');
  assert.deepEqual(is(at - 1, 0, null), [null, null]);
  for (const wrong of ['2027-01-03', '3 January:4', '2027-13-03:4']) assert.throws(() => rules.wholeDay(wrong));
});
