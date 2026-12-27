// SPDX-License-Identifier: Apache-2.0
// node --test demo/arena/one-world.test.js
// Two processes play two machines. What only a real division shows, a copied process, is in e2e/one_world.py.
import assert from 'node:assert';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { ACROSS } from './world.js';

const world = async (port) => (await fetch(`http://127.0.0.1:${port}/world`)).json();
async function until(what, true_, seconds = 5) {
  for (const end = Date.now() + 1000 * seconds; Date.now() < end; await sleep(20)) if (await true_()) return;
  assert.fail(`not within ${seconds} s: ${what}`);
}

test('players of two machines play in one world, also after the call between them was broken', async () => {
  const [a, b] = [0, 1].map((nth) => 20000 + Math.floor(Math.random() * 4000) + 5000 * nth), dir = mkdtempSync(join(tmpdir(), 'one-world-'));
  // The call goes through here, so that it can be broken.
  const calls = new Set(); let broken = false;
  const between = createServer((from) => {
    if (broken) return from.destroy();
    const to = connect(a + 1000, '127.0.0.1');
    for (const it of [from, to]) { calls.add(it); it.on('error', () => {}); it.on('close', () => { from.destroy(); to.destroy(); calls.delete(it); }); }
    from.pipe(to).pipe(from);
  }).listen(0, '127.0.0.1');
  await once(between, 'listening');
  const born = join(dir, 'born');
  writeFileSync(born, JSON.stringify({ family: '127.0.0.1', generation: 1, first: `127.0.0.1:${between.address().port}` }));
  const start = async (port, word) => {
    const it = spawn(process.execPath, [new URL('one-world.js', import.meta.url).pathname, port, port + 1000], { stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, AMOEBA_BORN: word, AMOEBA_MOVED: join(dir, 'none') } });
    await once(it.stdout, 'data');
    return it;
  };
  const machines = [await start(a, join(dir, 'none')), await start(b, born)];
  try {
    const told = new Map(), gone = [];
    const player = async (port) => {
      const socket = new WebSocket(`ws://127.0.0.1:${port}/`), me = { socket, port, ticks: 0, last: 0 };
      socket.binaryType = 'arraybuffer';
      socket.onmessage = ({ data }) => {
        if (typeof data === 'string') { const { you, gone: names } = JSON.parse(data); if (you) me.name = you; if (names) gone.push([port, ...names]); return; }
        const news = new DataView(data), tick = news.getUint32(0), hash = news.getUint32(14);
        assert.equal(told.get(tick) ?? hash, hash, `tick ${tick} is not the same world`);
        told.set(tick, hash);
        assert.ok(tick >= me.last, 'the world went back');
        [me.last, me.many, me.ticks] = [tick, news.getUint32(4), me.ticks + 1];
      };
      await once(socket, 'open');
      return me;
    };
    const players = await Promise.all(Array.from({ length: 40 }, (_, nth) => player(nth % 2 ? a : b)));
    await until('everybody sees everybody', () => players.every(({ many }) => many === 40));
    const paint = ({ socket }, tile) => socket.send(Buffer.from([1, tile >> 8, tile & 255]));
    // Each a tile of their own, and all of them the last one.
    players.forEach((one, at) => { paint(one, 100 + at); paint(one, ACROSS * ACROSS - 1); });
    const alike = async () => { const [one, other] = await Promise.all([world(a), world(b)]); return one.tiles === other.tiles && one.open + other.open === 0 && one.score.reduce((sum, it) => sum + it) > 40; };
    await until('the same tiles in both', alike);
    for (let times = 0; times < 2; times++) {
      const before = await world(a);
      broken = true; for (const it of calls) it.destroy();
      players.forEach((one, at) => paint(one, 1000 * (times + 1) + at));
      await sleep(700);
      const [one, other] = await Promise.all([world(a), world(b)]);
      assert.ok(one.tick > before.tick + 10 && !other.linked && other.tick < one.tick, 'they were not apart');
      assert.deepEqual([one.many, gone], [40, []], 'the others only stand still');
      broken = false;
      await until('one world again', async () => (await world(b)).linked && await alike());
    }
    assert.equal((await world(a)).wholes, 1, 'the changes were enough');
    const ticks = players.map(({ ticks }) => ticks); await sleep(1000);
    for (const [at, one] of players.entries()) assert.ok(one.ticks - ticks[at] > 20, `${one.ticks - ticks[at]} ticks in a second`);
    // One leaves, and then a whole machine is gone.
    players[0].socket.close();
    await until('both have heard that they left', () => [a, b].every((port) => gone.some(([at, name]) => at === port && name === players[0].name)));
    machines[1].kill();
    await until('her players are gone too', () => players.filter(({ port }) => port === a).every(({ many }) => many === 20), 15);
    assert.deepEqual((await world(a)).owners, [0]);
  } finally {
    for (const it of machines) it.kill();
    between.close();
    for (const it of calls) it.destroy();
  }
});

test('who wakes as a copy tells nobody of a world she went on with by herself', async () => {
  const port = 30000 + Math.floor(Math.random() * 2000), dir = mkdtempSync(join(tmpdir(), 'one-world-')), [born, moved] = ['born', 'moved'].map((name) => join(dir, name));
  // The first machine, who is slow to answer.
  const mother = createServer((socket) => socket.on('error', () => {})).listen(0, '127.0.0.1');
  await once(mother, 'listening');
  const machine = spawn(process.execPath, [new URL('one-world.js', import.meta.url).pathname, port, port + 1000], { stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, AMOEBA_BORN: born, AMOEBA_MOVED: moved } });
  await once(machine.stdout, 'data');
  const socket = new WebSocket(`ws://127.0.0.1:${port}/`), told = [];
  socket.binaryType = 'arraybuffer';
  socket.onmessage = ({ data }) => { if (typeof data !== 'string') { const news = new DataView(data); told.push([news.getUint32(0), news.getUint32(14)]); } };
  await once(socket, 'open');
  // Whoever goes on by herself soon has another world, because players say something all the time.
  const player = setInterval(() => { const heading = Math.floor(Math.random() * 65536); socket.send(Buffer.from([heading >> 8, heading & 255])); }, 5);
  // A machine that is copied sleeps while the copy is made, and knows that it is one only some time after it has woken.
  const sleeps = async () => { machine.kill('SIGSTOP'); await sleep(50); const last = told.at(-1); await sleep(350); told.length = 0; machine.kill('SIGCONT'); return last; };
  try {
    await sleep(500);
    const [before] = await sleeps(); await sleep(2000);
    assert.ok(told.at(-1)[0] > before + 15, `one who only slept goes on: ${told.at(-1)[0] - before} ticks in 2 s`);
    const [then] = await sleeps(); await sleep(100);
    writeFileSync(moved, JSON.stringify({ half: 'mother', family: '127.0.0.1', generation: 1, callers: [] })); await sleep(500);
    assert.ok(told.at(-1)[0] > then + 8, `and at once if she is told that she is not the copy: ${told.at(-1)[0] - then} ticks in 0.5 s`);
    const last = await sleeps(); await sleep(150);
    writeFileSync(born, JSON.stringify({ family: '127.0.0.1', generation: 1 })); await sleep(100);
    writeFileSync(moved, JSON.stringify({ half: 'daughter', family: '127.0.0.1', generation: 1, callers: [] }));
    writeFileSync(born, JSON.stringify({ family: '127.0.0.1', generation: 1, first: `127.0.0.1:${mother.address().port}` })); await sleep(500);
    assert.deepEqual([...new Set(told.map(String))], [String(last)], 'the last tick that both have, and no other');
    assert.ok(told.length > 10, `her callers hear something: ${told.length} times`);
  } finally {
    clearInterval(player); machine.kill('SIGCONT'); machine.kill(); mother.close(); socket.close();
  }
});
