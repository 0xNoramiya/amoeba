// SPDX-License-Identifier: Apache-2.0
// node --test demo/arena/arena.test.js
import assert from 'node:assert';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, rename, writeFile } from 'node:fs/promises';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

test('a player hears of the players in the same room, and of no others', async () => {
  const port = 18000 + Math.floor(Math.random() * 1000);
  const arena = spawn(process.execPath, [new URL('arena.js', import.meta.url).pathname, port, 3], { stdio: ['ignore', 'pipe', 'inherit'] });
  try {
    await once(arena.stdout, 'data');
    const heard = [2, 1, 0].flatMap((many, room) => Array.from({ length: many }, async () => {
      const player = new WebSocket(`ws://127.0.0.1:${port + room}/`);
      player.binaryType = 'arraybuffer';
      const ticks = [];
      await new Promise((done, failed) => {
        player.onmessage = ({ data }) => typeof data === 'string' || ticks.push(new DataView(data)) < 40 || done();
        player.onclose = player.onerror = () => failed(new Error('the arena hung up'));
      });
      assert.equal(ticks.at(-1).getUint32(4), many);
    }));
    await Promise.all(heard);
  } finally {
    arena.kill();
  }
});

test('rooms are found by their names at one port too', async () => {
  const port = 16000 + Math.floor(Math.random() * 1000);
  const arena = spawn(process.execPath, [new URL('arena.js', import.meta.url).pathname, port], { stdio: ['ignore', 'pipe', 'inherit'] });
  try {
    await once(arena.stdout, 'data');
    const heard = [['room/one', 2], ['room/two', 1], ['', 1]].flatMap(([path, many]) => Array.from({ length: many }, async () => {
      const player = new WebSocket(`ws://127.0.0.1:${port}/${path}`);
      player.binaryType = 'arraybuffer';
      const ticks = [];
      await new Promise((done, failed) => {
        player.onmessage = ({ data }) => typeof data === 'string' || ticks.push(new DataView(data)) < 40 || done();
        player.onclose = player.onerror = () => failed(new Error('the arena hung up'));
      });
      assert.equal(ticks.at(-1).getUint32(4), many);
      return player;
    }));
    await Promise.all(heard);
    const rooms = await (await fetch(`http://127.0.0.1:${port}/rooms`)).json();
    assert.deepEqual(rooms, { one: 2, two: 1 });
  } finally {
    arena.kill();
  }
});

test('who leaves a room is announced in it, however many go at once', async () => {
  const port = 15000 + Math.floor(Math.random() * 1000);
  const arena = spawn(process.execPath, [new URL('arena.js', import.meta.url).pathname, port], { stdio: ['ignore', 'pipe', 'inherit'] });
  try {
    await once(arena.stdout, 'data');
    const enter = async (path) => {
      const player = new WebSocket(`ws://127.0.0.1:${port}/${path}`), gone = [];
      const name = await new Promise((done, failed) => {
        player.onmessage = ({ data }) => { if (typeof data !== 'string') return; const it = JSON.parse(data); if (it.you) done(it.you); else gone.push(...it.gone); };
        player.onerror = () => failed(new Error('the arena hung up'));
      });
      return { player, name, gone };
    };
    const [stays, elsewhere] = [await enter('room/one'), await enter('room/two')];
    const others = await Promise.all(Array.from({ length: 20 }, () => enter('room/one')));
    others.forEach(({ player }) => player.close());
    for (let wait = 0; stays.gone.length < 20 && wait < 50; wait++) await new Promise((done) => setTimeout(done, 100));
    assert.deepEqual(stays.gone.toSorted(), others.map(({ name }) => name).sort());
    assert.deepEqual(elsewhere.gone, []);
  } finally {
    arena.kill();
  }
});

test('who is with the other half of a machine that divided is not announced', async () => {
  const port = 14000 + Math.floor(Math.random() * 1000), word = join(await mkdtemp(join(tmpdir(), 'arena-')), 'moved');
  const arena = spawn(process.execPath, [new URL('arena.js', import.meta.url).pathname, port], { stdio: ['ignore', 'pipe', 'inherit'], env: { ...process.env, AMOEBA_MOVED: word } });
  try {
    await once(arena.stdout, 'data');
    const enter = async () => {
      const player = new WebSocket(`ws://127.0.0.1:${port}/`), gone = [];
      const name = await new Promise((done) => { player.onmessage = ({ data }) => { if (typeof data !== 'string') return; const it = JSON.parse(data); if (it.you) done(it.you); else gone.push(...it.gone); }; });
      return { player, name, gone };
    };
    const [stays, ...others] = await Promise.all(Array.from({ length: 6 }, enter));
    const [first, second] = [others.slice(0, 2), others.slice(2, 4)];
    for (const moved of [first, second]) {
      await writeFile(`${word}.new`, JSON.stringify({ half: 'mother', callers: moved.map(({ name }) => name) })); await rename(`${word}.new`, word);
      moved.forEach(({ player }) => player.close());
      await new Promise((done) => setTimeout(done, 300));
    }
    others[4].player.close();
    await new Promise((done) => setTimeout(done, 300));
    assert.deepEqual(stays.gone, [others[4].name]);
  } finally {
    arena.kill();
  }
});

// It happens in each half of a machine that divides while players are coming in.
test('a player who hangs up while they are let in takes nobody along', async () => {
  const port = 19000 + Math.floor(Math.random() * 1000);
  const arena = spawn(process.execPath, [new URL('arena.js', import.meta.url).pathname, port], { stdio: ['ignore', 'pipe', 'inherit'] });
  try {
    await once(arena.stdout, 'data');
    const player = connect(port, '127.0.0.1');
    await once(player, 'connect');
    // Its request and its reset are both there when the arena looks.
    arena.kill('SIGSTOP');
    player.write('GET / HTTP/1.1\r\nHost: arena\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n');
    await new Promise((done) => setTimeout(done, 100));
    player.resetAndDestroy();
    await new Promise((done) => setTimeout(done, 100));
    arena.kill('SIGCONT');
    const other = new WebSocket(`ws://127.0.0.1:${port}/`);
    await new Promise((done, failed) => {
      other.onmessage = done;
      other.onclose = other.onerror = () => failed(new Error('the arena is gone'));
    });
  } finally {
    arena.kill('SIGCONT');
    arena.kill();
  }
});

// A place or a heading just under 65536 does not fit in 16 bits unless it is cut to a whole number.
for (const [name, random] of [['the last place of all', 0.99999999], ['the first', 0], ['any', null]]) {
  test(`a player at ${name} is told where they are`, async () => {
    const pinned = random === null ? '' : `Math.random = () => ${random}`;
    const port = 17000 + Math.floor(Math.random() * 1000);
    const arena = spawn(process.execPath, ['--import', `data:text/javascript,${encodeURIComponent(pinned)}`, new URL('arena.js', import.meta.url).pathname, port], { stdio: ['ignore', 'pipe', 'inherit'] });
    try {
      await once(arena.stdout, 'data');
      const player = new WebSocket(`ws://127.0.0.1:${port}/`);
      player.binaryType = 'arraybuffer';
      const ticks = [];
      await new Promise((done, failed) => {
        player.onmessage = ({ data }) => typeof data === 'string' || ticks.push(new DataView(data)) < 40 || done();
        player.onclose = player.onerror = () => failed(new Error(`the arena hung up after ${ticks.length} ticks`));
      });
      ticks.forEach((it, at) => assert.equal(it.getUint32(0), ticks[0].getUint32(0) + at));
      assert.equal(ticks[0].getUint32(4), 1);
    } finally {
      arena.kill();
    }
  });
}
