// SPDX-License-Identifier: Apache-2.0
// A game with one room that remains one room when its machine is divided: the players of all halves see and change the
// same world. Amoeba only divides the callers. This file and world.js keep the world the same: each half moves its own
// players, and sends the result to the others over the machines' second network.
//
//   node one-world.js [PORT [LINK]]     players connect to PORT, and the other halves to LINK
//
// Players bump into each other, and paint tiles in the colour of their team.
// The protocol is WebSocket. The first message is a text: {"you": "ADDRESS:PORT", "ticks": 30}. Then each tick is a
// message of 18 bytes: the tick's number and the number of players (32 bits each, big-endian), the player's own
// position (x, y, heading, 16 bits each) and a hash of the world in that tick (32 bits). Players that get the same tick
// number get the same hash. While a half is cut off from the others, it repeats the last tick they had in common, and
// only its own players move. When players are gone, a text comes before the tick: {"gone": ["ADDRESS:PORT"]}.
// A player may send a heading (2 bytes) or a tile to paint (3 bytes: a 1 and the tile's number).
// GET /world returns the state as JSON.
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { connect, createServer as listen } from 'node:net';
import { First, Half, NOBODY, idOf, move, nameOf } from './world.js';

const TICKS = 30,
  GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11',
  MOST_UNSENT = 1 << 20;
// Milliseconds. PATIENCE: how long all wait for a half that does not answer, before its players stand still. SILENT:
// after how long without a tick a half connects to the first machine again.
const PATIENCE = 100,
  SILENT = 1000;
const now = () => performance.now();

const half = new Half();
/** Composes the ticks if this is the first machine. Null in the other halves. */
let first = new First(half);
/** The callers of this half. Callers that a division gave to the other half are removed: their connections here are
 * copies. */
const callers = new Map();

/** A file that Amoeba writes for the program. `read` returns its content if it is new, and null otherwise. */
class Word {
  constructor(path) {
    this.path = path;
  }
  read() {
    const file = statSync(this.path, { throwIfNoEntry: false }),
      which = file && `${file.ino} ${file.mtimeMs}`;
    if (!which || which === this.which) return null;
    this.which = which;
    return JSON.parse(readFileSync(this.path));
  }
}
const born = new Word(process.env.AMOEBA_BORN ?? '/run/amoeba/born'),
  moved = new Word(process.env.AMOEBA_MOVED ?? '/run/amoeba/moved');
/** The operator's command before a division creates the first file to stop the world, and the command after it removes
 * the file to let the world go on. The second file is the program's confirmation. In between, a machine may be a copy
 * of the first one without knowing it yet: a tick that it composed would differ from the first machine's. */
const [asked, stands] = [process.env.STILL ?? '/run/still', process.env.STANDS ?? '/run/stands'];
let still = false;
/** Since when a daughter waits to learn which callers it has. It stands still until then, for at most 2 s. */
let waits = null,
  generation,
  mother;

function listenToAmoeba() {
  still = existsSync(asked);
  if (still !== existsSync(stands))
    if (still) writeFileSync(stands, '');
    else rmSync(stands, { force: true });
  const birth = born.read();
  if (birth) {
    if (birth.generation !== generation || !birth.first) {
      generation = birth.generation;
      half.born(first);
      first = null;
      waits = now();
      hangUp();
      // This request was meant for the mother, not for this daughter.
      rmSync(asked, { force: true });
    }
    if (birth.first) {
      mother = birth.first;
      waits = null;
      call();
    }
  }
  const word = moved.read();
  if (!word) return;
  const others = word.callers.map((name) => idOf(...name.split(':').map((it, at) => (at ? Number(it) : it))));
  half.handOver(others);
  for (const id of others) callers.delete(id);
  waits = null;
}

// A message between halves: the length of its content (32 bits), a letter, and the content, which world.js writes and
// reads.
class Link {
  constructor(socket, hear) {
    this.socket = socket;
    this.unread = [];
    this.many = 0;
    this.heard = now();
    socket.setNoDelay();
    socket.on('data', (bytes) => {
      if (socket.destroyed) return;
      heard += bytes.length;
      this.heard = now();
      this.unread.push(bytes);
      this.many += bytes.length;
      while (this.many >= 5) {
        const all = this.unread.length > 1 ? Buffer.concat(this.unread) : this.unread[0],
          end = 5 + all.readUInt32BE();
        this.unread = [all];
        if (all.length < end) break;
        this.unread = [all.subarray(end)];
        this.many -= end;
        hear(
          String.fromCharCode(all[4]),
          all.subarray(5, end),
          this.many >= 5 && this.many >= 5 + this.unread[0].readUInt32BE(),
        );
      }
    });
    socket.on('error', () => {});
  }
  say(letter, bytes) {
    const head = Buffer.alloc(5, letter);
    head.writeUInt32BE(bytes.length);
    this.socket.write(head);
    this.socket.write(bytes);
    said += 5 + bytes.length;
  }
}
let heard = 0,
  said = 0,
  wholes = 0;

/** In the first machine: the connections from the other halves, by the half's number, and the requests to join. */
const others = new Map();
let joining = [];
function join(socket) {
  const link = new Link(socket, (letter, bytes) => {
    if (!first) return socket.destroy();
    if (letter === 'p') {
      if (others.get(link.number) === link && first.take(link.number, bytes, now())) pace();
    } else joining.push([link, Buffer.from(bytes), letter === 'H']);
  });
  socket.on('close', () => {
    if (others.get(link.number) === link) others.delete(link.number);
  });
}
function letIn() {
  for (const [link, hello, whole] of joining.splice(0)) {
    if (link.socket.destroyed) continue;
    const welcome = first.welcome(hello, now(), whole);
    if (welcome.whole) wholes++;
    others.get(welcome.number)?.socket.destroy();
    others.set((link.number = welcome.number), link);
    link.say('w', welcome.bytes);
  }
}

/** In the other halves: the connection to the first machine, and whether the first machine has let this half in. */
let link = null,
  linked = false;
function hangUp() {
  link?.socket.destroy();
  link = null;
  linked = false;
  for (const it of others.values()) it.socket.destroy();
  others.clear();
  joining = [];
}
function call() {
  hangUp();
  const [host, at = linkAt] = mother.split(':'),
    mine = (link = new Link(connect(Number(at), host), (letter, bytes, more) => {
      if (link !== mine) return;
      if (letter === 'w') {
        if (half.welcome(bytes)) linked = true;
        else mine.say('H', half.hello());
      } else if (letter === 's') {
        if (linked) stand();
      } else if (linked) {
        const gone = half.hear(bytes);
        left.push(...gone);
        // A half that has fallen behind applies all ticks it missed first, and then moves its players once.
        if (!more) step();
      }
    }));
  mine.socket.on('connect', () => mine.say('h', half.hello()));
  mine.socket.on('close', () => {
    if (link === mine) {
      linked = false;
      mine.heard = now() - SILENT + 200;
    }
  });
}

/** The players that are gone but have not been announced yet. */
let left = [];
function step() {
  move(half.mine, half.world);
  if (first) first.take(half.number, half.part(), now());
  else if (linked) link.say('p', half.part());
  tell();
}

/** There is no new tick: all other players stand still, and only this half's own players move. */
function stand() {
  move(half.mine, half.world);
  tell();
}

function frame(opcode, payload) {
  const { length } = payload;
  return Buffer.concat([
    Buffer.from(length < 126 ? [0x80 | opcode, length] : [0x80 | opcode, 126, length >> 8, length & 255]),
    payload,
  ]);
}

function tell() {
  const { world } = half,
    gone = left.splice(0, 1000),
    bad = gone.length ? frame(1, Buffer.from(JSON.stringify({ gone: gone.map(nameOf) }))) : null;
  for (const [id, caller] of callers) {
    const { x, y, heading } = half.mine.get(id),
      news = Buffer.allocUnsafe(20);
    news[0] = 0x82;
    news[1] = 18;
    news.writeUInt32BE(world.tick, 2);
    news.writeUInt32BE(world.many, 6);
    news.writeUInt16BE(x, 10);
    news.writeUInt16BE(y, 12);
    news.writeUInt16BE(heading, 14);
    news.writeUInt32BE(world.hash, 16);
    if (bad) caller.send(bad);
    caller.send(news);
  }
}

class Caller {
  unread = Buffer.alloc(0);
  constructor(id, socket) {
    Object.assign(this, { id, socket });
  }

  leave() {
    this.socket.destroy();
    if (callers.get(this.id) !== this) return;
    // This may be only the copy of a connection, whose player goes on in the other half.
    listenToAmoeba();
    if (callers.delete(this.id)) half.leave(this.id);
  }

  send(bytes) {
    this.socket.write(bytes);
    // A player that has left this much unread is not playing any more.
    if (this.socket.writableLength > MOST_UNSENT) this.leave();
  }

  // Frames may come in pieces, or several at once.
  hear(bytes) {
    this.unread = this.unread.length ? Buffer.concat([this.unread, bytes]) : bytes;
    while (this.unread.length >= 6) {
      const [head, second] = this.unread,
        length = second & 127;
      // No valid message of a player is longer, and browsers always mask their frames.
      if (length > 125 || !(second & 128)) return this.leave();
      if (this.unread.length < 6 + length) return;
      const mask = this.unread.subarray(2, 6),
        payload = Buffer.from(this.unread.subarray(6, 6 + length)).map((byte, at) => byte ^ mask[at & 3]);
      this.unread = this.unread.subarray(6 + length);
      const opcode = head & 15;
      if (opcode === 8) return this.leave();
      if (opcode === 9) this.send(frame(10, payload));
      if (opcode === 2 && length === 2) half.turn(this.id, payload.readUInt16BE());
      if (opcode === 2 && length === 3 && payload[0] === 1) half.paint(this.id, payload.readUInt16BE(1));
    }
  }
}

let due = now(),
  timer;
/** The first machine composes a tick when it is due and all halves have answered the last one, or have taken too long.
 * A half that gets no ticks plays on by itself. */
function pace() {
  clearTimeout(timer);
  const late = now() - due;
  if (late < 0) return void (timer = setTimeout(pace, -late));
  listenToAmoeba();
  if (first && !still && first.waits && late < PATIENCE) return void (timer = setTimeout(pace, PATIENCE - late));
  // The time that a late tick lost is not made up for.
  due = Math.max(due + 1000 / TICKS, now());
  if (first && still) {
    for (const it of others.values()) it.say('s', Buffer.alloc(0));
    stand();
  } else if (first) {
    const { bytes, gone } = first.compose(now());
    left.push(...gone);
    for (const it of others.values())
      if (it.socket.writableLength > 16 * MOST_UNSENT) it.socket.destroy();
      else it.say('t', bytes);
    letIn();
    step();
  } else {
    if (link && now() - link.heard > SILENT) {
      linked = false;
      if (mother) call();
    }
    if (!linked && (waits === null || now() - waits > 2000)) step();
  }
  // Always by a timer, even if the next tick is due already, so that what has arrived meanwhile is read first.
  timer = setTimeout(pace, Math.max(due - now(), 0));
}

const port = Number(process.argv[2] ?? 7000),
  linkAt = Number(process.argv[3] ?? 7300);
const server = createServer((request, response) => {
  if (request.url !== '/world') return response.writeHead(426, { Upgrade: 'websocket' }).end();
  const { tick, hash, many, score, tiles, owners, halves } = half.world;
  response.end(
    JSON.stringify({
      tick,
      hash,
      half: half.number,
      linked: Boolean(first) || linked,
      mine: half.mine.size,
      many,
      score,
      tiles: createHash('sha1').update(tiles).digest('hex'),
      owners: [...owners],
      waiting: (halves.get(NOBODY)?.length ?? 0) / 14,
      open: half.world.open.size,
      heard,
      said,
      wholes,
    }),
  );
});
server.on('upgrade', (request, socket) => {
  const key = request.headers['sec-websocket-key'],
    { remoteAddress: address, remotePort } = socket;
  // A client that has hung up since its request has no address any more.
  if (!key || !address) return socket.destroy();
  const accept = createHash('sha1')
    .update(key + GUID)
    .digest('base64');
  socket.setNoDelay();
  socket.write(
    `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
  );
  const id = idOf(address.replace('::ffff:', ''), remotePort),
    caller = new Caller(id, socket);
  socket.on('data', (bytes) => caller.hear(bytes));
  for (const end of ['error', 'end', 'close']) socket.on(end, () => caller.leave());
  caller.send(frame(1, Buffer.from(JSON.stringify({ you: nameOf(id), ticks: TICKS }))));
  callers.set(id, caller);
  // Not Math.random, and not randomInt, which keeps a buffer of random bytes: both halves of a divided machine would go
  // on with the same numbers.
  const dice = randomBytes(6);
  half.enter(id, { x: dice.readUInt16BE(0), y: dice.readUInt16BE(2), heading: dice.readUInt16BE(4) });
});
await new Promise((done) => server.listen(port, '0.0.0.0', 4096, done));
await new Promise((done) => listen(join).listen(linkAt, '0.0.0.0', done));
console.log('open');
pace();
