// SPDX-License-Identifier: Apache-2.0
// Minecraft bots for e2e/minecraft.py. They use mineflayer (MIT), which is not in this repository.
//   node bots.mjs ADDRESS VERSION MANY WORLD:PORT...     MANY bots in each world, that ask for the host WORLD.example,
//                                                        whatever ADDRESS is
// One bot in each world stands still and builds, the others walk around it. Every second the next bot sends the next
// number as a chat message. Every bot in the same world has to receive all numbers within TOLD ms, once, in the same
// order, and none from another world. The order is not always that of the numbers: messages that several bots send
// while the gate is shut arrive on separate connections. The program prints a line of JSON every second.
// On 127.0.0.1:8080, /build makes each builder place a block at a new position, waits until all bots in that world see
// it, and returns how many do. A server places no block where a player stands: if it refuses and someone is there, the
// builder takes the next position and reports that. /again makes all bots reconnect, and /end ends the program.
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
const require = createRequire(process.env.BOTS ?? '/bots/'),
  { createBot } = require('mineflayer'),
  { Vec3 } = require('vec3');

const [address, version, many, ...places] = process.argv.slice(2),
  worlds = [],
  now = () => performance.now(),
  AROUND = 12,
  HOLDS = 36,
  TOLD = 10_000;
class World {
  constructor(name, port) {
    Object.assign(this, { name, port, bots: [], said: [], wrong: [], ended: [], built: 0 });
  }
  enter(nth) {
    const bot = createBot({
      host: address,
      port: this.port,
      fakeHost: `${this.name}.example`,
      username: `${this.name}_${nth}`,
      auth: 'offline',
      version,
      viewDistance: 'tiny',
      checkTimeoutInterval: 60_000,
    });
    const it = { bot, nth, heard: [], since: 0, last: now(), silence: 0, ages: [], there: false };
    this.bots.push(it);
    bot._client.on('packet', () => {
      const at = now();
      it.silence = Math.max(it.silence, at - it.last);
      it.last = at;
    });
    // The server sends the age of the world once a second, by the world's clock.
    bot._client.on('update_time', () =>
      setImmediate(() => {
        it.told = [Date.now(), Number(bot.time.bigAge)];
        it.ages.push([now(), it.told[1]]);
        if (it.ages.length > 11) it.ages.shift();
      }),
    );
    bot.on('spawn', () => {
      it.there = true;
      it.home ??= bot.entity.position.floored();
    });
    bot.on('messagestr', (text) => {
      const [, world, number] = /(\w+) counts (\d+)/.exec(text) ?? [];
      if (!world) return;
      if (world !== this.name || it.heard.includes(Number(number)))
        this.wrong.push(`${bot.username} heard ${world} ${number} after ${it.heard.slice(-3)}`);
      it.heard.push(Number(number));
    });
    const gone = (why) => {
      if (it.there !== null) this.ended.push(`${bot.username}: ${String(why?.message ?? JSON.stringify(why))}`);
      it.there = null;
    };
    for (const end of ['kicked', 'error', 'end']) bot.on(end, gone);
  }
  /** All bots disconnect and connect again. */
  async again() {
    const before = this.bots.splice(0);
    this.counting = false;
    for (const it of before) {
      it.there = null;
      it.bot.quit();
    }
    await new Promise((done) => setTimeout(done, 2000));
    for (const { nth } of before) {
      this.enter(nth);
      await new Promise((done) => setTimeout(done, 1000));
    }
    while (!this.bots.every((it) => it.there) && !this.ended.length) await new Promise((done) => setTimeout(done, 100));
  }
  /** The bots that miss a number sent more than TOLD ms ago, and those that got the numbers in another order than the
   * first bot. */
  get apart() {
    const known = this.said.findLastIndex((at) => now() - at > TOLD) + 1,
      said = this.bots.filter((it) => it.there).map(({ bot, heard, since }) => [bot.username, since, heard]);
    const order = (heard, from) => heard.filter((it) => it > from && it <= known).join();
    return said.flatMap(([name, since, heard]) => {
      const from = Math.max(since, said[0][1]),
        missing = this.said.map((_, at) => at + 1).filter((it) => it > since && it <= known && !heard.includes(it));
      return missing.length
        ? [`${name} did not hear ${missing.slice(0, 5)}`]
        : order(heard, from) !== order(said[0][2], from)
          ? [`${name} heard them in another order than ${said[0][0]}`]
          : [];
    });
  }
  /** Ticks a second over the last ten seconds, from the ages of the world that the bots received: their median. */
  get rate() {
    const all = this.bots
      .filter((it) => it.there && it.ages.length > 1)
      .map(({ ages }) => ((ages.at(-1)[1] - ages[0][1]) / (ages.at(-1)[0] - ages[0][0])) * 1000);
    return all.sort((a, b) => a - b)[all.length >> 1] ?? 0;
  }
  walk() {
    for (const { bot, there, nth, home } of this.bots) {
      if (!there || !nth || !home) continue;
      const { x, z } = bot.entity.position,
        far = Math.hypot(x - home.x, z - home.z) > AROUND;
      bot.look(far ? Math.atan2(x - home.x, z - home.z) : Math.random() * 2 * Math.PI, 0, true);
      bot.setControlState('forward', true);
    }
  }
  async build(refused = []) {
    const { bot, home } = this.bots[0],
      nth = this.built++,
      at = home.offset(1 + (nth % 3), 0, (((nth / 3) | 0) % 7) - 3),
      Item = require('prismarine-item')(bot.registry),
      { id, name } = bot.registry.itemsByName[nth % 2 ? 'gold_block' : 'diamond_block'];
    await bot.creative.setInventorySlot(HOLDS, new Item(id, 1));
    bot.setQuickBarSlot(0);
    const inTheWay = () =>
      [...Object.values(bot.entities), ...this.bots.filter((it) => it.there).map((it) => it.bot.entity)]
        .filter(
          (it) =>
            it !== bot.entity &&
            Math.abs(it.position.x - at.x - 0.5) < 1.2 &&
            Math.abs(it.position.z - at.z - 0.5) < 1.2 &&
            Math.abs(it.position.y - at.y) < 2,
        )
        .map((it) => it.username ?? it.name);
    const there = inTheWay();
    try {
      await bot.placeBlock(bot.blockAt(at.offset(0, -1, 0)), new Vec3(0, 1, 0));
    } catch (error) {
      const who = [...new Set([...there, ...inTheWay()])];
      if (!who.length || refused.length > 4)
        throw new Error(`${error.message}, and in the way: ${who}, before that: ${refused.join('; ')}`);
      return this.build([...refused, `${[at.x, at.y, at.z]} had ${who} on it`]);
    }
    const see = () => this.bots.filter((it) => it.there && it.bot.blockAt(at)?.name === name).length,
      until = now() + 5000;
    while (see() < this.bots.length && now() < until) await new Promise((done) => setTimeout(done, 20));
    return { at: [at.x, at.y, at.z], block: name, seen: see(), ...(refused.length && { refused }) };
  }
}

for (const place of places) {
  const [name, port] = place.split(':');
  worlds.push(new World(name, Number(port)));
}
// One after the other, because a server admits only a few players a second.
for (let nth = 0; nth < Number(many); nth++)
  for (const world of worlds) {
    world.enter(nth);
    await new Promise((done) => setTimeout(done, 250));
  }

let second = 0;
setInterval(() => {
  second++;
  for (const world of worlds) {
    if (second % 2) world.walk();
    const speaker = world.bots.filter((it) => it.there)[
      second % Math.max(1, world.bots.filter((it) => it.there).length)
    ];
    if (world.counting && speaker) speaker.bot.chat(`${world.name} counts ${world.said.push(now())}`);
    // Counting starts only when all bots are there: one that arrives later would miss the first numbers.
    if (!world.counting && world.bots.length === Number(many) && world.bots.every((it) => it.there)) {
      world.counting = true;
      for (const it of world.bots) it.since = world.said.length;
    }
  }
  console.log(
    JSON.stringify({
      second,
      at: Date.now(),
      worlds: Object.fromEntries(
        worlds.map((it) => {
          const silence = Math.max(
            ...it.bots
              .filter((one) => one.there)
              .map((one) => {
                const longest = Math.max(one.silence, now() - one.last);
                one.silence = 0;
                return longest;
              }),
            0,
          );
          return [
            it.name,
            {
              there: it.bots.filter((one) => one.there).length,
              ended: it.ended,
              wrong: [...it.wrong, ...it.apart].slice(0, 5),
              rate: Number(it.rate.toFixed(1)),
              silence: Math.round(silence),
              age: it.bots.find((one) => one.there && one.told)?.told,
              said: it.said.length,
            },
          ];
        }),
      ),
    }),
  );
}, 1000);

createServer(async (request, response) => {
  if (request.url === '/end') {
    response.end();
    return process.exit(0);
  }
  if (request.url === '/again') {
    await Promise.all(worlds.map((it) => it.again()));
    return response.end();
  }
  const all = await Promise.all(worlds.map((it) => it.build().catch((error) => ({ error: String(error) }))));
  response.end(JSON.stringify(Object.fromEntries(worlds.map((it, at) => [it.name, all[at]]))));
}).listen(8080, '127.0.0.1');
