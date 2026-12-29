// SPDX-License-Identifier: Apache-2.0
// The people in the Minecraft scene of demo/minecraft.py. They are programs too (mineflayer, MIT, not in this repository).
//   node players.mjs ADDRESS PORT VERSION NAME...
// The first carries the camera: whoever spectates sees through their eyes. They walk to and fro on a platform and look at the
// wall. The next three build the wall, each their own part, and take it down again when it is done. The others walk about.
// Prints a line of JSON ten times a second: when, who is there, who has ended, and how old the world was when the server last said so.
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
const require = createRequire(process.env.BOTS ?? '/bots/'), { createBot } = require('mineflayer'), { Vec3 } = require('vec3');

const [address, port, version, ...names] = process.argv.slice(2), GROUND = -60, WALL = 0, WIDE = 7, HIGH = 5, BUILDERS = 3, wait = (ms) => new Promise((done) => setTimeout(done, ms));
const COLOURS = ['red_concrete', 'orange_concrete', 'yellow_concrete', 'lime_concrete', 'light_blue_concrete'], ended = [], ages = [], bots = [];
function enter(name, nth) {
  const bot = createBot({ host: address, port: Number(port), username: name, auth: 'offline', version, viewDistance: 'tiny', checkTimeoutInterval: 60_000 }), it = { bot, nth, there: false, placed: 0 };
  bots.push(it);
  bot.once('spawn', () => { it.there = true; });
  const gone = (why) => { if (it.there !== null) ended.push(`${name}: ${String(why?.message ?? JSON.stringify(why))}`); it.there = null; };
  for (const end of ['kicked', 'error', 'end']) bot.on(end, gone);
  // Once a second by the world's clock the server says how old the world is.
  if (!nth) bot._client.on('update_time', () => setImmediate(() => { ages.push([Date.now(), Number(bot.time.bigAge)]); if (ages.length > 30) ages.shift(); }));
  return it;
}
/** To and fro along the platform, with the eyes on the middle of the wall. */
async function film({ bot }) {
  let way = 1; bot.physics.playerSpeed = 0.045;
  for (;;) {
    const { x, y, z } = bot.entity.position; if (x > 7) way = -1; if (x < -7) way = 1;
    await bot.lookAt(new Vec3(x * 0.35, GROUND + 2.2, WALL), true);
    // They look at the wall, which is towards smaller z: so right is towards larger x.
    bot.setControlState('right', way > 0); bot.setControlState('left', way < 0);
    await wait(50);
  }
}
async function build(it) {
  const { bot, nth } = it, Item = require('prismarine-item')(bot.registry), left = -Math.floor(BUILDERS * (WIDE + 1) / 2) + (nth - 1) * (WIDE + 1);
  for (let at = 0; ; at = (at + 1) % (2 * WIDE * HIGH)) {
    const up = at < WIDE * HIGH, n = up ? at : 2 * WIDE * HIGH - 1 - at, high = Math.floor(n / WIDE), wide = high % 2 ? WIDE - 1 - n % WIDE : n % WIDE, place = new Vec3(left + wide, GROUND + high, WALL);
    try {
      const x = place.x + 0.5, dx = x - bot.entity.position.x;
      if (Math.abs(dx) > 0.7) { await bot.look(dx > 0 ? -Math.PI / 2 : Math.PI / 2, 0, true); bot.setControlState('forward', true); const until = Date.now() + 1500; while (Math.abs(x - bot.entity.position.x) > 0.4 && Date.now() < until) await wait(50); bot.setControlState('forward', false); }
      if (up) {
        const { id } = bot.registry.itemsByName[COLOURS[(high + nth) % COLOURS.length]];
        await bot.creative.setInventorySlot(36, new Item(id, 1)); bot.setQuickBarSlot(0);
        if (bot.blockAt(place)?.name === 'air') await bot.placeBlock(bot.blockAt(place.offset(0, -1, 0)), new Vec3(0, 1, 0));
      } else if (bot.blockAt(place)?.name !== 'air') await bot.dig(bot.blockAt(place), true);
      it.placed++;
    } catch { /* The server was held up. The next one is tried in its turn. */ }
    await wait(250);
  }
}
/** From one place to another between the wall and the camera, and sometimes a jump. */
async function walk({ bot, nth }) {
  for (;;) {
    const to = new Vec3(-11 + Math.random() * 22, GROUND, WALL + 4 + Math.random() * 5), until = Date.now() + 6000;
    while (bot.entity.position.distanceTo(to) > 0.8 && Date.now() < until) { await bot.lookAt(to.offset(0, 1.6, 0), true); bot.setControlState('forward', true); bot.setControlState('sprint', nth % 2 === 0); await wait(100); }
    bot.setControlState('forward', false);
    if (Math.random() < 0.5) { bot.setControlState('jump', true); await wait(200); bot.setControlState('jump', false); }
    bot.swingArm(); await wait(300 + Math.random() * 900);
  }
}
for (const [nth, name] of names.entries()) { enter(name, nth); await wait(400); }
while (!bots.every((it) => it.there) && !ended.length) await wait(100);
// demo/minecraft.py puts them where they begin, and then makes this file.
const go = setInterval(() => { if (existsSync(process.env.GO ?? '/go')) { clearInterval(go); for (const it of bots) (it.nth === 0 ? film(it) : it.nth <= BUILDERS ? build(it) : walk(it)); } }, 100);
setInterval(() => console.log(JSON.stringify({ at: Date.now(), there: bots.filter((it) => it.there).length, ended, ages: ages.slice(-6), placed: bots.map((it) => it.placed) })), 100);
