// SPDX-License-Identifier: Apache-2.0
// node --test demo/arena/
import assert from 'node:assert';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { test } from 'node:test';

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
