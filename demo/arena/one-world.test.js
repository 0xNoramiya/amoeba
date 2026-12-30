// SPDX-License-Identifier: Apache-2.0
// node --test demo/arena/one-world.test.js
// Tests one-world.js with two processes in place of two machines. e2e/one_world.py tests what only a real division can
// show: a process that is copied.
import assert from 'node:assert';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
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
  const [a, b] = [0, 1].map((nth) => 20000 + Math.floor(Math.random() * 4000) + 5000 * nth),
    dir = mkdtempSync(join(tmpdir(), 'one-world-'));
  // The connection between the machines goes through this proxy, so that the test can break it.
  const calls = new Set();
  let broken = false;
  const between = createServer((from) => {
    if (broken) return from.destroy();
    const to = connect(a + 1000, '127.0.0.1');
    for (const it of [from, to]) {
      calls.add(it);
      it.on('error', () => {});
      it.on('close', () => {
        from.destroy();
        to.destroy();
        calls.delete(it);
      });
    }
    from.pipe(to).pipe(from);
  }).listen(0, '127.0.0.1');
  // The players of the second machine come from another address. A player is identified by address and port, and two
  // connections from one address to different ports may get the same source port. In a family all connect to one port.
  const front = createServer((from) => {
    const to = connect({ port: b, host: '127.0.0.1', localAddress: '127.0.0.2' });
    for (const [it, its] of [
      [from, to],
      [to, from],
    ]) {
      it.setNoDelay();
      it.on('error', () => {});
      it.on('close', () => its.destroy());
    }
    from.pipe(to).pipe(from);
  }).listen(0, '127.0.0.1');
  await Promise.all([once(between, 'listening'), once(front, 'listening')]);
  const born = join(dir, 'born');
  writeFileSync(
    born,
    JSON.stringify({ family: '127.0.0.1', generation: 1, first: `127.0.0.1:${between.address().port}` }),
  );
  const start = async (port, word) => {
    const it = spawn(process.execPath, [new URL('one-world.js', import.meta.url).pathname, port, port + 1000], {
      stdio: ['ignore', 'pipe', 'inherit'],
      env: {
        ...process.env,
        AMOEBA_BORN: word,
        AMOEBA_MOVED: join(dir, 'none'),
        STILL: join(dir, `still-${port}`),
        STANDS: join(dir, `stands-${port}`),
      },
    });
    await once(it.stdout, 'data');
    return it;
  };
  const machines = [await start(a, join(dir, 'none')), await start(b, born)];
  try {
    const told = new Map(),
      gone = [];
    const player = async (port) => {
      const socket = new WebSocket(`ws://127.0.0.1:${port === b ? front.address().port : port}/`),
        me = { socket, port, ticks: 0, last: 0 };
      socket.binaryType = 'arraybuffer';
      socket.onmessage = ({ data }) => {
        if (typeof data === 'string') {
          const { you, gone: names } = JSON.parse(data);
          if (you) me.name = you;
          if (names) gone.push([port, ...names]);
          return;
        }
        const news = new DataView(data),
          tick = news.getUint32(0),
          hash = news.getUint32(14);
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
    // Each player paints a tile of its own, and all of them paint the last tile.
    players.forEach((one, at) => {
      paint(one, 100 + at);
      paint(one, ACROSS * ACROSS - 1);
    });
    const alike = async () => {
      const [one, other] = await Promise.all([world(a), world(b)]);
      return one.tiles === other.tiles && one.open + other.open === 0 && one.score.reduce((sum, it) => sum + it) > 40;
    };
    await until('the same tiles in both', alike);
    for (let times = 0; times < 2; times++) {
      const before = await world(a);
      broken = true;
      for (const it of calls) it.destroy();
      players.forEach((one, at) => paint(one, 1000 * (times + 1) + at));
      await sleep(700);
      const [one, other] = await Promise.all([world(a), world(b)]);
      assert.ok(one.tick > before.tick + 10 && !other.linked && other.tick < one.tick, 'they were not apart');
      assert.deepEqual([one.many, gone], [40, []], 'the others only stand still');
      broken = false;
      await until('one world again', async () => (await world(b)).linked && (await alike()));
    }
    assert.equal((await world(a)).wholes, 1, 'the changes were enough');
    // The first machine is about to be divided. That can take longer than the time a half waits for a tick.
    writeFileSync(join(dir, `still-${a}`), '');
    await until('she stands', () => existsSync(join(dir, `stands-${a}`)));
    await sleep(100);
    const then = await world(a);
    await sleep(1500);
    const both = await Promise.all([world(a), world(b)]);
    assert.deepEqual(
      both.map(({ tick, hash }) => [tick, hash]),
      [
        [then.tick, then.hash],
        [then.tick, then.hash],
      ],
      'all of it stands still',
    );
    assert.ok(both[1].linked, 'and nobody takes her for gone');
    rmSync(join(dir, `still-${a}`));
    await until('it goes on', async () => (await world(b)).tick > then.tick + 10);
    const ticks = players.map(({ ticks }) => ticks);
    await sleep(1000);
    for (const [at, one] of players.entries())
      assert.ok(one.ticks - ticks[at] > 20, `${one.ticks - ticks[at]} ticks in a second`);
    // One leaves, and then a whole machine is gone.
    players[0].socket.close();
    await until('both have heard that they left', () =>
      [a, b].every((port) => gone.some(([at, name]) => at === port && name === players[0].name)),
    );
    machines[1].kill();
    await until(
      'her players are gone too',
      () => players.filter(({ port }) => port === a).every(({ many }) => many === 20),
      15,
    );
    assert.deepEqual((await world(a)).owners, [0]);
  } finally {
    for (const it of machines) it.kill();
    between.close();
    front.close();
    for (const it of calls) it.destroy();
  }
});

test('between the commands around a division the world stands still, and a copy who does not know it yet tells of no other', async () => {
  const port = 30000 + Math.floor(Math.random() * 2000),
    dir = mkdtempSync(join(tmpdir(), 'one-world-')),
    [born, moved, still, stands] = ['born', 'moved', 'still', 'stands'].map((name) => join(dir, name));
  // The first machine. It accepts the connection, and never answers.
  const mother = createServer((socket) => socket.on('error', () => {})).listen(0, '127.0.0.1');
  await once(mother, 'listening');
  const machine = spawn(process.execPath, [new URL('one-world.js', import.meta.url).pathname, port, port + 1000], {
    stdio: ['ignore', 'pipe', 'inherit'],
    env: { ...process.env, AMOEBA_BORN: born, AMOEBA_MOVED: moved, STILL: still, STANDS: stands },
  });
  await once(machine.stdout, 'data');
  const socket = new WebSocket(`ws://127.0.0.1:${port}/`),
    told = [];
  socket.binaryType = 'arraybuffer';
  socket.onmessage = ({ data }) => {
    if (typeof data !== 'string') {
      const news = new DataView(data);
      told.push([news.getUint32(0), news.getUint32(14)]);
    }
  };
  await once(socket, 'open');
  // A machine that goes on by itself soon has a different world, because this player sends something all the time.
  const player = setInterval(() => {
    const heading = Math.floor(Math.random() * 65536);
    socket.send(Buffer.from([heading >> 8, heading & 255]));
  }, 5);
  const ask = async () => {
    writeFileSync(still, '');
    await until('she stands', () => existsSync(stands));
    await sleep(20);
    const last = told.at(-1);
    told.length = 0;
    return last;
  };
  const same = (last, what) => {
    assert.deepEqual([...new Set(told.map(String))], [String(last)], what);
    assert.ok(told.length > 10, `her callers hear something: ${told.length} times`);
  };
  try {
    await sleep(500);
    const here = await ask();
    await sleep(600);
    same(here, 'she stands');
    rmSync(still);
    await until('she is let go', () => !existsSync(stands));
    await sleep(300);
    assert.ok(told.at(-1)[0] > here[0] + 5, `she goes on: ${told.at(-1)[0] - here[0]} ticks in 0.3 s`);
    // A machine stands still while it is copied, and the copy learns that it is one only some time after resuming.
    const last = await ask();
    machine.kill('SIGSTOP');
    await sleep(300);
    machine.kill('SIGCONT');
    await sleep(300);
    writeFileSync(born, JSON.stringify({ family: '127.0.0.1', generation: 1 }));
    await sleep(100);
    writeFileSync(moved, JSON.stringify({ half: 'daughter', family: '127.0.0.1', generation: 1, callers: [] }));
    writeFileSync(
      born,
      JSON.stringify({ family: '127.0.0.1', generation: 1, first: `127.0.0.1:${mother.address().port}` }),
    );
    await sleep(300);
    same(last, 'the last tick that both have, and no other');
    assert.ok(!existsSync(still) && !existsSync(stands), 'and when she divides herself she can be asked again');
  } finally {
    clearInterval(player);
    machine.kill('SIGCONT');
    machine.kill();
    mother.close();
    socket.close();
  }
});
