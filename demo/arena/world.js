// SPDX-License-Identifier: Apache-2.0
// One world in several machines. Everybody has all of it, and moves only the players who call there. No sockets, clocks
// or files here: one-world.js has those.
//
// The first machine puts each tick together, and all apply the same: so a tick is the same world everywhere, and a half
// that was away has only missed some. It cannot be asked who had been silent in a tick, if each half answers for
// itself. She has to live as long as the family does anyway.
//
// A tick, as the first machine sends it: its number, the owners of the tiles, and of each half: its players, or that
// they are where they were, its orders for the tiles it owns, what its players ask of other tiles' owners, and who is
// gone.
import { createHash } from 'node:crypto';

export const SIZE = 65536,
  SPEED = 180,
  REACH = 220,
  TURN = 65536,
  ACROSS = 128,
  COLOURS = 4;
// Whose players have left one half and are not with another yet.
export const NOBODY = 255;
// How many ticks a copy of the first machine can have made by herself before she knows that she is one.
const ALONE = 90;
const FIRST = 0,
  PLAYER = 14,
  ORDER = 7,
  ASK = 3,
  NAME = 6;

/** What a player is called everywhere: the address and port they call from. Two of a family never have the same. */
export const idOf = (address, port) => address.split('.').reduce((all, it) => all * 256 + Number(it), 0) * 65536 + port;
export const nameOf = (id) =>
  `${[40, 32, 24, 16].map((bits) => Math.floor(id / 2 ** bits) % 256).join('.')}:${id % 65536}`;
export const colourOf = (id) => 1 + ((id % 65536) % COLOURS);

class Reader {
  constructor(bytes) {
    this.all = bytes;
    this.at = 0;
  }
  number(size) {
    const it = this.all.readUIntBE(this.at, size);
    this.at += size;
    return it;
  }
  bytes(length) {
    const it = this.all.subarray(this.at, this.at + length);
    this.at += length;
    return it;
  }
  list(size, each) {
    return this.bytes(this.number(size) * each);
  }
}
const word = (it, size) => {
  const bytes = Buffer.allocUnsafe(size);
  bytes.writeUIntBE(it, 0, size);
  return bytes;
};
const list = (size, bytes, each) => [word(bytes.length / each, size), bytes];
const none = Buffer.alloc(0);
const rows = function* (bytes, each) {
  for (let at = 0; at < bytes.length; at += each) yield at;
};

const partBytes = ({ number, said, players, orders, asks, gone }) =>
  Buffer.concat([
    word(number, 1),
    word(said, 4),
    word(players ? 1 : 0, 1),
    ...(players ? list(2, players, PLAYER) : []),
    ...list(2, orders, ORDER),
    ...list(2, asks, ASK),
    ...list(2, gone, NAME),
  ]);
const readPart = (from) => ({
  number: from.number(1),
  said: from.number(4),
  players: from.number(1) ? from.list(2, PLAYER) : null,
  orders: from.list(2, ORDER),
  asks: from.list(2, ASK),
  gone: from.list(2, NAME),
});
const tickBytes = (tick, owners, parts) =>
  Buffer.concat([word(tick, 4), ...list(1, owners, 1), word(parts.length, 1), ...parts.map(partBytes)]);
const readTick = (bytes) => {
  const from = new Reader(bytes);
  return {
    tick: from.number(4),
    owners: from.list(1, 1),
    parts: Array.from({ length: from.number(1) }, () => readPart(from)),
  };
};
/** An order carries the number of what was asked, or 0 if a player of the owner's own did it. */
const ask = (tile, colour) => Buffer.concat([word(tile, 2), word(colour, 1)]);
const order = (tile, colour, asked = 0) => Buffer.concat([ask(tile, colour), word(asked, 4)]);
const idsOf = (bytes, each) => Array.from(rows(bytes, each), (at) => bytes.readUIntBE(at, NAME));
const names = (ids) => Buffer.concat(ids.map((id) => word(id, NAME)));

export class World {
  tick = 0;
  tiles = Buffer.alloc(ACROSS * ACROSS);
  score = Array(COLOURS + 1).fill(0);
  owners = Buffer.of(FIRST);
  halves = new Map([[FIRST, none]]);
  /** What was asked of a tile's owner and is not done, by a number that is the same everywhere. So whoever takes a tile
   * over finds it. */
  open = new Map();
  asked = 0;

  ownerOf(tile) {
    return this.owners[tile % this.owners.length];
  }

  paint(tile, colour) {
    if (this.tiles[tile] === colour) return;
    this.tiles[tile] = colour;
    this.score[colour]++;
  }

  /** Returns the parts. */
  apply(bytes) {
    const { tick, owners, parts } = readTick(bytes);
    this.halves = new Map(parts.map(({ number, players }) => [number, players ?? this.halves.get(number) ?? none]));
    for (const { orders } of parts) {
      for (const at of rows(orders, ORDER)) {
        this.paint(orders.readUInt16BE(at), orders[at + 2]);
        this.open.delete(orders.readUInt32BE(at + 3));
      }
    }
    for (const { asks } of parts)
      for (const at of rows(asks, ASK)) this.open.set(++this.asked, [asks.readUInt16BE(at), asks[at + 2]]);
    this.owners = Buffer.from(owners);
    this.tick = tick;
    this.known = undefined;
    return parts;
  }

  get many() {
    let all = 0;
    for (const players of this.halves.values()) all += players.length / PLAYER;
    return all;
  }

  /** The same number wherever the world is the same. */
  get hash() {
    return (this.known ??= createHash('sha1').update(this.rest()).update(this.places()).digest().readUInt32BE());
  }

  places() {
    return Buffer.concat([
      word(this.halves.size, 1),
      ...[...this.halves].flatMap(([number, players]) => [word(number, 1), ...list(2, players, PLAYER)]),
    ]);
  }

  rest() {
    const open = Buffer.concat(
      [...this.open].map(([asked, [tile, colour]]) => Buffer.concat([word(asked, 4), word(tile, 2), word(colour, 1)])),
    );
    return Buffer.concat([
      word(this.tick, 4),
      ...list(1, this.owners, 1),
      this.tiles,
      ...this.score.map((it) => word(it, 4)),
      word(this.asked, 4),
      ...list(4, open, 7),
    ]);
  }

  /** The rest of a world, and its places if they are there. */
  read(from) {
    this.tick = from.number(4);
    this.owners = Buffer.from(from.list(1, 1));
    this.tiles = Buffer.from(from.bytes(ACROSS * ACROSS));
    this.score = this.score.map(() => from.number(4));
    this.asked = from.number(4);
    this.open = new Map();
    for (let left = from.number(4); left > 0; left--) {
      const asked = from.number(4);
      this.open.set(asked, [from.number(2), from.number(1)]);
    }
    return this;
  }

  readPlaces(from) {
    this.halves = new Map(
      Array.from({ length: from.number(1) }, () => [from.number(1), Buffer.from(from.list(2, PLAYER))]),
    );
    this.known = undefined;
    return this;
  }

  /** How many paints of theirs are in this world, by player. */
  counts() {
    const all = new Map();
    for (const players of this.halves.values())
      for (const at of rows(players, PLAYER)) all.set(players.readUIntBE(at, NAME), players.readUInt16BE(at + 12));
    return all;
  }
}

/**  Moves these players a tick on, as the world was. Whoever touches others takes the heading of the closest. Nobody's
 * move hangs on another's in the same tick, so it is the same world whoever moves whom. */
export function move(mine, world) {
  const all = mine.size + world.many,
    xs = new Int32Array(all),
    ys = new Int32Array(all),
    headings = new Int32Array(all),
    ids = new Float64Array(all);
  let many = 0;
  const put = (id, x, y, heading) => {
    ids[many] = id;
    xs[many] = x;
    ys[many] = y;
    headings[many++] = heading;
  };
  for (const { id, x, y, heading } of mine.values()) put(id, x, y, heading);
  for (const players of world.halves.values()) {
    for (const at of rows(players, PLAYER)) {
      const id = players.readUIntBE(at, NAME);
      if (!mine.has(id))
        put(id, players.readUInt16BE(at + 6), players.readUInt16BE(at + 8), players.readUInt16BE(at + 10));
    }
  }
  let one = 0;
  for (const player of mine.values()) {
    const x = xs[one],
      y = ys[one];
    let closest = REACH * REACH,
      touched = -1;
    for (let other = 0; other < many; other++) {
      const across = xs[other] - x,
        down = ys[other] - y,
        far = across * across + down * down;
      if (far < closest || (far === closest && touched >= 0 && ids[other] < ids[touched]))
        if (other !== one) {
          closest = far;
          touched = other;
        }
    }
    one++;
    player.heading = touched >= 0 ? headings[touched] : (player.turn ?? player.heading);
    player.turn = undefined;
    const angle = (player.heading / TURN) * 2 * Math.PI;
    player.x = Math.round(x + Math.cos(angle) * SPEED);
    player.y = Math.round(y + Math.sin(angle) * SPEED);
    if (player.x < 0 || player.x >= SIZE || player.y < 0 || player.y >= SIZE) {
      player.x = Math.min(Math.max(player.x, 0), SIZE - 1);
      player.y = Math.min(Math.max(player.y, 0), SIZE - 1);
      player.heading = (player.heading + TURN / 2) % TURN;
    }
  }
}

/** What a half has of its own: the players who call here, and what they did that is not in the world yet. */
export class Half {
  world = new World();
  /** Null for a daughter whom the first machine has not let in. */
  number = FIRST;
  mine = new Map();
  /** What they painted. The nth paint of a player is the same one in both halves of a divided machine, whoever has read
   * it. */
  brush = [];
  /** What was sent, and either has not come back in a tick or was not long ago. */
  sent = [];
  said = 0;
  past = [];
  saved = [];
  answered = new Set();
  came = [];
  gone = [];
  away = [];

  /** `player` has x, y and a heading, whole numbers. */
  enter(id, player) {
    this.mine.set(id, Object.assign(player, { id, painted: 0 }));
    this.came.push(id);
  }

  leave(id) {
    if (this.mine.delete(id)) this.gone.push(id);
  }

  turn(id, heading) {
    const player = this.mine.get(id);
    if (player) player.turn = heading;
  }

  paint(id, tile) {
    const player = this.mine.get(id);
    if (!player || tile >= ACROSS * ACROSS) return;
    player.painted = (player.painted + 1) & 0xffff;
    this.brush.push({ id, nth: player.painted, tile });
  }

  /** These callers are with the other half now, and what they do goes on there. */
  handOver(ids) {
    for (const id of ids) if (this.mine.delete(id) && this.number !== null) this.away.push(id);
    this.brush = this.brush.filter(({ id }) => this.mine.has(id));
  }

  /**
   * A daughter knows all that her mother knew, and is nobody yet. A copy of the first machine has `first`, and has made
   * some ticks by herself before she learned what she is: they are nobody else's, and she must be able to go back.
   */
  born(first) {
    this.number = null;
    this.gone = [];
    this.away = [];
    for (const it of this.sent) it.gone = it.away = [];
    if (first) Object.assign(this, { past: first.log, saved: first.saved });
  }

  /** A tick has come. Returns who is gone. */
  hear(bytes) {
    const parts = this.world.apply(bytes),
      { said } = parts.find(({ number }) => number === this.number) ?? { said: 0 };
    while (this.sent.length > ALONE && this.sent[0].said <= said) this.sent.shift();
    for (const asked of this.answered) if (!this.world.open.has(asked)) this.answered.delete(asked);
    return parts.flatMap(({ gone }) => idsOf(gone, NAME));
  }

  /** What this half has to say to the tick it has heard, once it has moved. */
  part() {
    const { world, number } = this,
      orders = [],
      asks = [],
      paints = this.brush.splice(0, 5000);
    for (const [asked, [tile, colour]] of world.open) {
      if (world.ownerOf(tile) !== number || this.answered.has(asked)) continue;
      this.answered.add(asked);
      orders.push(order(tile, colour, asked));
    }
    for (const { id, tile } of paints)
      if (world.ownerOf(tile) === number) orders.push(order(tile, colourOf(id)));
      else asks.push(ask(tile, colourOf(id)));
    const gone = this.gone.splice(0),
      away = this.away.splice(0);
    this.sent.push({ said: ++this.said, paints, gone, away });
    const players = Buffer.allocUnsafe(this.mine.size * PLAYER);
    let at = 0;
    // What is still in the brush is not counted.
    const waiting = new Map();
    for (const { id } of this.brush) waiting.set(id, (waiting.get(id) ?? 0) + 1);
    for (const { id, x, y, heading, painted } of this.mine.values()) {
      players.writeUIntBE(id, at, NAME);
      players.writeUInt16BE(x, at + 6);
      players.writeUInt16BE(y, at + 8);
      players.writeUInt16BE(heading, at + 10);
      players.writeUInt16BE((painted - (waiting.get(id) ?? 0)) & 0xffff, at + 12);
      at += PLAYER;
    }
    const part = {
      number,
      said: this.said,
      players,
      orders: Buffer.concat(orders),
      asks: Buffer.concat(asks),
      gone: names(gone),
    };
    return Buffer.concat([
      word(world.tick, 4),
      partBytes(part),
      ...list(2, names(this.came.splice(0)), NAME),
      ...list(2, names(away), NAME),
    ]);
  }

  /** Which ticks she has, the last one at the end. */
  hello() {
    const { tick, hash } = this.world,
      all = this.past.length ? this.past.slice(-ALONE) : [{ tick, hash }];
    return Buffer.concat([
      word(this.number ?? NOBODY, 1),
      ...list(1, Buffer.concat(all.flatMap((it) => [word(it.tick, 4), word(it.hash, 4)])), 8),
    ]);
  }

  /** The world as it was at this tick. Its places come from elsewhere. */
  back(tick) {
    const { bytes } = this.saved.findLast((it) => (tick - it.tick) >>> 0 < 0x80000000);
    this.world.read(new Reader(bytes));
    for (const it of this.past)
      if ((it.tick - this.world.tick) >>> 0 === 1 && this.world.tick !== tick) this.world.apply(it.bytes);
  }

  /** The first machine's answer. False if this is not the world she has, and then all of it must be asked for. */
  welcome(bytes) {
    const from = new Reader(bytes),
      { world } = this;
    this.number = from.number(1);
    const hash = from.number(4),
      whole = from.number(1);
    if (whole) world.read(from);
    else {
      const since = from.number(4);
      if (since !== world.tick) this.back(since);
      for (let left = from.number(2); left > 0; left--) world.apply(from.list(4, 1));
    }
    this.past = [];
    this.saved = [];
    if (world.readPlaces(from).hash !== hash) return false;
    // What is in the world already was heard twice: by the mother before the division, or on a call that broke.
    const counts = world.counts(),
      sent = this.sent.splice(0);
    this.gone = [...sent.flatMap(({ gone }) => gone), ...this.gone];
    this.away = [...sent.flatMap(({ away }) => away), ...this.away];
    this.brush = [...sent.flatMap(({ paints }) => paints), ...this.brush].filter(
      ({ id, nth }) => this.mine.has(id) && ((nth - (counts.get(id) ?? 0) - 1) & 0xffff) < 0x8000,
    );
    this.answered.clear();
    this.came = [...this.mine.keys()];
    return true;
  }
}

/** What only the first machine does: she puts the ticks together. */
export class First {
  strays = new Map();
  log = [];
  /** The world without its places, now and then: so that a copy of this machine can go back to where the log begins to
   * be hers alone. */
  saved = [];
  next = FIRST + 1;

  /** For how many milliseconds a half that says nothing is still there, and a player whom no half has. How many ticks
   * are kept. */
  constructor(half, { goneAfter = 10_000, strayFor = 30_000, keep = 600 } = {}) {
    Object.assign(this, { half, goneAfter, strayFor, keep });
    this.halves = new Map([[FIRST, this.nothing(0)]]);
    this.save();
  }

  nothing(now) {
    return {
      players: none,
      fresh: true,
      orders: [],
      asks: [],
      gone: [],
      said: 0,
      tick: 0,
      heard: now,
      silent: false,
      lost: new Set(),
    };
  }

  save() {
    const { world } = this.half;
    this.saved.push({ tick: world.tick, bytes: world.rest() });
    // The older one is from before the last ALONE ticks.
    if (this.saved.length > 2) this.saved.shift();
  }

  /** Who has not answered to the last tick, of those who are waited for. */
  get waits() {
    for (const [number, it] of this.halves)
      if (number !== FIRST && !it.silent && it.tick !== this.half.world.tick) return true;
    return false;
  }

  take(number, bytes, now) {
    const it = this.halves.get(number);
    if (!it) return false;
    const from = new Reader(bytes),
      tick = from.number(4),
      part = readPart(from),
      came = idsOf(from.list(2, NAME), NAME),
      away = idsOf(from.list(2, NAME), NAME),
      gone = idsOf(part.gone, NAME);
    if (away.length || gone.length) {
      const here = new Map(
        Array.from(rows(it.players, PLAYER), (at) => [
          it.players.readUIntBE(at, NAME),
          it.players.subarray(at, at + PLAYER),
        ]),
      );
      for (const id of away)
        if (!it.lost.delete(id) && here.has(id))
          this.strays.set(id, { place: here.get(id), until: now + this.strayFor });
      for (const id of gone) if (!it.lost.delete(id) && (this.strays.delete(id) || here.has(id))) it.gone.push(id);
    }
    if (came.length) {
      // Whoever says last that a player calls there is right. Their half before may not have noticed yet.
      const claims = new Set(came);
      for (const id of claims) {
        this.strays.delete(id);
        it.lost.delete(id);
      }
      for (const [other, before] of this.halves) {
        if (other === number) continue;
        for (const id of idsOf(before.players, PLAYER)) if (claims.has(id)) before.lost.add(id);
        this.without(before, before.lost);
      }
    }
    it.players = Buffer.from(part.players);
    if (it.lost.size) this.without(it, it.lost);
    for (const at of rows(part.orders, ORDER)) it.orders.push(part.orders.subarray(at, at + ORDER));
    for (const at of rows(part.asks, ASK)) it.asks.push(part.asks.subarray(at, at + ASK));
    Object.assign(it, { fresh: true, said: part.said, tick, heard: now });
    if (tick === this.half.world.tick) it.silent = false;
    return true;
  }

  without(it, ids) {
    const left = Array.from(rows(it.players, PLAYER), (at) => it.players.subarray(at, at + PLAYER)).filter(
      (place) => !ids.has(place.readUIntBE(0, NAME)),
    );
    if (left.length * PLAYER === it.players.length) return false;
    it.players = Buffer.concat(left);
    return (it.fresh = true);
  }

  /** The next tick, of all that was said. Returns it, and who is gone. */
  compose(now) {
    const { world } = this.half,
      parts = [],
      late = [];
    for (const [number, it] of this.halves) {
      if (number !== FIRST && now - it.heard > this.goneAfter) {
        this.halves.delete(number);
        late.push(...idsOf(it.players, PLAYER));
        continue;
      }
      if (number !== FIRST && it.tick !== world.tick) it.silent = true;
      const orders = [],
        asks = it.asks.splice(0);
      for (const one of it.orders.splice(0)) {
        const tile = one.readUInt16BE(),
          asked = one.readUInt32BE(3),
          owner = world.ownerOf(tile) === number;
        // The tile was given to somebody else meanwhile. What was asked is still open, and they do it.
        if (asked ? owner && world.open.has(asked) : owner) orders.push(one);
        else if (!asked) asks.push(one.subarray(0, ASK));
      }
      parts.push({
        number,
        said: it.said,
        players: it.fresh ? it.players : null,
        orders: Buffer.concat(orders),
        asks: Buffer.concat(asks),
        gone: names(it.gone.splice(0)),
      });
      it.fresh = false;
    }
    for (const [id, { until }] of this.strays)
      if (now > until) {
        this.strays.delete(id);
        late.push(id);
      }
    parts.push({
      number: NOBODY,
      said: 0,
      players: Buffer.concat([...this.strays.values()].map(({ place }) => place)),
      orders: none,
      asks: none,
      gone: names(late),
    });
    const tick = (world.tick + 1) >>> 0,
      owners = Buffer.from([...this.halves.keys()]),
      bytes = tickBytes(tick, owners, parts),
      gone = this.half.hear(bytes);
    this.log.push({
      tick,
      hash: world.hash,
      bytes: tickBytes(
        tick,
        owners,
        parts.map((it) => ({ ...it, players: null })),
      ),
    });
    if (this.log.length > this.keep) this.log.shift();
    if (tick % ALONE === 0) this.save();
    return { bytes, gone };
  }

  /** To be called when a tick has just been put together: so all that was heard of a half before is in it. */
  welcome(hello, now, whole = false) {
    const from = new Reader(hello),
      { world } = this.half;
    let number = from.number(1);
    const hers = from.list(1, 8),
      has = new Set(Array.from(rows(hers, 8), (at) => hers.readBigUInt64BE(at)));
    const known = whole ? -1 : this.log.findLastIndex((it) => has.has((BigInt(it.tick) << 32n) | BigInt(it.hash)));
    if (number === FIRST || !this.halves.has(number)) {
      while (this.halves.has(this.next)) this.next = (this.next + 1) % NOBODY;
      number = this.next;
      this.next = (this.next + 1) % NOBODY;
      this.halves.set(number, this.nothing(now));
    }
    const it = this.halves.get(number);
    Object.assign(it, { heard: now, silent: true });
    const since = this.log.slice(known + 1).flatMap(({ bytes }) => list(4, bytes, 1));
    const rest =
      known < 0
        ? [word(1, 1), world.rest()]
        : [word(0, 1), word(this.log[known].tick, 4), word(this.log.length - known - 1, 2), ...since];
    return {
      number,
      whole: known < 0,
      bytes: Buffer.concat([word(number, 1), word(world.hash, 4), ...rest, world.places()]),
    };
  }
}
