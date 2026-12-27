// SPDX-License-Identifier: Apache-2.0
// One room, and when its machine is divided still one: everybody who plays in any of the halves sees and changes the same
// world. Amoeba divides the callers and no more. All that keeps the world one is done here and in world.js: each half
// moves her own players, and tells the others over the machines' second net.
//
//   node one-world.js [PORT [LINK]]     players call at PORT, and the other halves at LINK
//
// Players bump into each other, and paint tiles in the colour of their team.
// Speaks WebSocket. First a text: {"you": "ADDRESS:PORT", "ticks": 30}. Then, each tick, 18 bytes: its number, how many
// players there are (32 bits each, the highest byte first), where you are (x, y, heading, 16 bits each) and a hash of the
// world in that tick (32 bits): whoever hears of the same tick hears of the same world. While a half does not hear from the
// others she says the last tick again that they had in common, and only her own players move. When somebody is gone, before
// that a text: {"gone": ["ADDRESS:PORT"]}.
// A player may say a heading, 2 bytes, or a tile to paint, 3 bytes: a 1 and its number.
// GET /world says how things are, as JSON.
import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { connect, createServer as listen } from 'node:net';
import { First, Half, NOBODY, idOf, move, nameOf } from './world.js';

const TICKS = 30, GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11', MOST_UNSENT = 1 << 20;
// Milliseconds: how long all wait for a half who does not answer, before her players stand still, and after how long
// without a tick a half calls the first machine again.
const PATIENCE = 100, SILENT = 1000;
// A copy has slept for longer than MISSED while she was made, and is told that she is one some time after she has woken.
// The clock is looked at every BEAT, by itself: a tick can be late for other reasons.
const BEAT = 20, MISSED = 100, DOUBT = 1000;
const now = () => performance.now();

const half = new Half();
/** The machine who puts the ticks together, if this is her. */
let first = new First(half);
/** The callers. Those who are with the other half after a division are not in it: their connections here are copies. */
const callers = new Map();

/** What Amoeba writes down for the program, when it is new. */
class Word {
  constructor(path) { this.path = path; }
  read() {
    const file = statSync(this.path, { throwIfNoEntry: false }), which = file && `${file.ino} ${file.mtimeMs}`;
    if (!which || which === this.which) return null;
    this.which = which;
    return JSON.parse(readFileSync(this.path));
  }
}
const born = new Word(process.env.AMOEBA_BORN ?? '/run/amoeba/born'), moved = new Word(process.env.AMOEBA_MOVED ?? '/run/amoeba/moved');
/** Since when a daughter does not know yet whose callers she has. She stands still until then. */
let waits = null, generation, mother;

function listenToAmoeba() {
  const birth = born.read();
  if (birth) {
    if (birth.generation !== generation || !birth.first) {
      generation = birth.generation;
      half.born(first);
      copied = [gap[0], now() - gap[1]].map(Math.round);
      first = null;
      waits = now();
      hangUp();
    }
    if (birth.first) { mother = birth.first; waits = null; call(); }
  }
  const word = moved.read();
  if (!word) return;
  const others = word.callers.map((name) => idOf(...name.split(':').map((it, at) => (at ? Number(it) : it))));
  half.handOver(others);
  // She has slept a little too, and now knows that she is not the copy.
  gap[1] = -Infinity;
  for (const id of others) callers.delete(id);
  waits = null;
}

// Between halves: the length of what follows (32 bits), a letter, and what world.js makes and reads.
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
        const all = this.unread.length > 1 ? Buffer.concat(this.unread) : this.unread[0], end = 5 + all.readUInt32BE();
        this.unread = [all];
        if (all.length < end) break;
        this.unread = [all.subarray(end)];
        this.many -= end;
        hear(String.fromCharCode(all[4]), all.subarray(5, end), this.many >= 5 && this.many >= 5 + this.unread[0].readUInt32BE());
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
let heard = 0, said = 0, wholes = 0;

/** With the first machine: the calls of the others, by the half's number, and those who want to join. */
const others = new Map();
let joining = [];
function join(socket) {
  const link = new Link(socket, (letter, bytes) => {
    if (!first) return socket.destroy();
    if (letter === 'p') { if (others.get(link.number) === link && first.take(link.number, bytes, now())) pace(); } else joining.push([link, Buffer.from(bytes), letter === 'H']);
  });
  socket.on('close', () => { if (others.get(link.number) === link) others.delete(link.number); });
}
function letIn() {
  for (const [link, hello, whole] of joining.splice(0)) {
    if (link.socket.destroyed) continue;
    const welcome = first.welcome(hello, now(), whole);
    if (welcome.whole) wholes++;
    others.get(welcome.number)?.socket.destroy();
    others.set(link.number = welcome.number, link);
    link.say('w', welcome.bytes);
  }
}

/** With the others: the call to the first machine, and whether this half is in. */
let link = null, linked = false;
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
  const [host, at = linkAt] = mother.split(':'), mine = link = new Link(connect(Number(at), host), (letter, bytes, more) => {
    if (link !== mine) return;
    if (letter === 'w') {
      if (half.welcome(bytes)) linked = true; else mine.say('H', half.hello());
    } else if (linked) {
      const gone = half.hear(bytes);
      left.push(...gone);
      // Whoever has fallen behind goes through what she missed, and moves her players once.
      if (!more) step();
    }
  });
  mine.socket.on('connect', () => mine.say('h', half.hello()));
  mine.socket.on('close', () => { if (link === mine) { linked = false; mine.heard = now() - SILENT + 200; } });
}

/** Who is gone, and has not been told of. */
let left = [];
function step() {
  move(half.mine, half.world);
  if (first) first.take(half.number, half.part(), now()); else if (linked) link.say('p', half.part());
  tell();
}

function frame(opcode, payload) {
  const { length } = payload;
  return Buffer.concat([Buffer.from(length < 126 ? [0x80 | opcode, length] : [0x80 | opcode, 126, length >> 8, length & 255]), payload]);
}

function tell() {
  const { world } = half, gone = left.splice(0, 1000), bad = gone.length ? frame(1, Buffer.from(JSON.stringify({ gone: gone.map(nameOf) }))) : null;
  for (const [id, caller] of callers) {
    const { x, y, heading } = half.mine.get(id), news = Buffer.allocUnsafe(20);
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
  constructor(id, socket) { Object.assign(this, { id, socket }); }

  leave() {
    this.socket.destroy();
    if (callers.get(this.id) !== this) return;
    // It may be a copy that ends, and they play on with the other half.
    listenToAmoeba();
    if (callers.delete(this.id)) half.leave(this.id);
  }

  send(bytes) {
    this.socket.write(bytes);
    // Whoever does not listen for this long is not playing.
    if (this.socket.writableLength > MOST_UNSENT) this.leave();
  }

  // Frames may come in pieces, or several at once.
  hear(bytes) {
    this.unread = this.unread.length ? Buffer.concat([this.unread, bytes]) : bytes;
    while (this.unread.length >= 6) {
      const [head, second] = this.unread, length = second & 127;
      // Nothing a player has to say is longer, and a browser always masks it.
      if (length > 125 || !(second & 128)) return this.leave();
      if (this.unread.length < 6 + length) return;
      const mask = this.unread.subarray(2, 6), payload = Buffer.from(this.unread.subarray(6, 6 + length)).map((byte, at) => byte ^ mask[at & 3]);
      this.unread = this.unread.subarray(6 + length);
      const opcode = head & 15;
      if (opcode === 8) return this.leave();
      if (opcode === 9) this.send(frame(10, payload));
      if (opcode === 2 && length === 2) half.turn(this.id, payload.readUInt16BE());
      if (opcode === 2 && length === 3 && payload[0] === 1) half.paint(this.id, payload.readUInt16BE(1));
    }
  }
}

/** The last gap in this machine's time: how long it was, and when it ended. And how long the last ones were, for who wants to see it. */
let gap = [0, -Infinity], beat = now();
const gaps = [];
function feel() {
  const missed = now() - beat;
  beat = now();
  if (missed > MISSED) { gap = [missed, beat]; gaps.push(Math.round(missed)); gaps.splice(0, gaps.length - 20); }
}
setInterval(feel, BEAT);
/** How long a copy slept while she was made, and how long after that she learned what she is. */
let copied = null;
let due = now(), timer;
/** The first machine makes a tick when it is time and all have answered to the last one, or did not for too long. A half who hears nothing plays by herself. */
function pace() {
  clearTimeout(timer);
  feel();
  const late = now() - due;
  if (late < 0) return void (timer = setTimeout(pace, -late));
  listenToAmoeba();
  // What a copy makes of the next tick may be another world than the first machine's. So the last one is said again.
  const unsure = first && now() - gap[1] < DOUBT;
  if (!unsure && first && first.waits && late < PATIENCE) return void (timer = setTimeout(pace, PATIENCE - late));
  // Late is late: a tick that took too long is not made up for.
  due = Math.max(due + 1000 / TICKS, now());
  if (unsure) {
    move(half.mine, half.world);
    tell();
  } else if (first) {
    const { bytes, gone } = first.compose(now());
    left.push(...gone);
    for (const it of others.values()) if (it.socket.writableLength > 16 * MOST_UNSENT) it.socket.destroy(); else it.say('t', bytes);
    letIn();
    step();
  } else {
    if (link && now() - link.heard > SILENT) { linked = false; if (mother) call(); }
    if (!linked && (waits === null || now() - waits > 2000)) step();
  }
  // What has come meanwhile is heard before the next tick.
  timer = setTimeout(pace, Math.max(due - now(), 0));
}

const port = Number(process.argv[2] ?? 7000), linkAt = Number(process.argv[3] ?? 7300);
const server = createServer((request, response) => {
  if (request.url !== '/world') return response.writeHead(426, { Upgrade: 'websocket' }).end();
  const { tick, hash, many, score, tiles, owners, halves } = half.world;
  response.end(JSON.stringify({ tick, hash, half: half.number, linked: Boolean(first) || linked, mine: half.mine.size, many, score, tiles: createHash('sha1').update(tiles).digest('hex'), owners: [...owners], waiting: (halves.get(NOBODY)?.length ?? 0) / 14, open: half.world.open.size, heard, said, wholes, copied, gaps }));
});
server.on('upgrade', (request, socket) => {
  const key = request.headers['sec-websocket-key'], { remoteAddress: address, remotePort } = socket;
  // Whoever has hung up since they asked has no address any more.
  if (!key || !address) return socket.destroy();
  const accept = createHash('sha1').update(key + GUID).digest('base64');
  socket.setNoDelay();
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  const id = idOf(address.replace('::ffff:', ''), remotePort), caller = new Caller(id, socket);
  socket.on('data', (bytes) => caller.hear(bytes));
  for (const end of ['error', 'end', 'close']) socket.on(end, () => caller.leave());
  caller.send(frame(1, Buffer.from(JSON.stringify({ you: nameOf(id), ticks: TICKS }))));
  callers.set(id, caller);
  // Not Math.random, nor randomInt, which keeps some for later: both halves of a divided machine would go on with the same.
  const dice = randomBytes(6);
  half.enter(id, { x: dice.readUInt16BE(0), y: dice.readUInt16BE(2), heading: dice.readUInt16BE(4) });
});
await new Promise((done) => server.listen(port, '0.0.0.0', 4096, done));
await new Promise((done) => listen(join).listen(linkAt, '0.0.0.0', done));
console.log('open');
pace();
