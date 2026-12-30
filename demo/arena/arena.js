// SPDX-License-Identifier: Apache-2.0
// Game rooms: one at each port, and as many more at any port as players ask for by name. One thread, 30 ticks a second
// for all of them, and every player can bump into every other in the same room, so the more players there are the
// longer a tick takes. It would divide without knowing anything of it, and then half its players hanging up at once is
// a bad day like any other. All it does for it is not to call them gone: see isElsewhere.
//
//   node arena.js [PORT [ROOMS [WATCHERS]]]     the first room is at PORT, the next at the port after it
//
// Whoever calls at port WATCHERS plays no part, and is told of the first room. For this one the program does help: a
// room that is watched cannot be halved with its watchers, so in a daughter it stands still, and she watches the first
// machine's herself, as one caller, and passes on what she hears. Its players must stay with the first machine (--pin).
//
// Whoever asks for /room/NAME is let into the room of that name, and whoever asks for anything else into the port's
// own.
// /rooms says how many are in each room that has a name.
// Speaks WebSocket. First a text: {"you": "ADDRESS:PORT", "ticks": 30}, the number it wants to make a second. Then,
// each tick, 14 bytes: the tick's number and how many players are in this room (32 bits each, the highest byte first),
// and where you are (x, y, heading, 16 bits each). And when somebody in this room is gone, before that a text:
// {"gone": ["ADDRESS:PORT"]}, by what they are called in their own first text.
// A player may steer by sending a heading, 2 bytes.
// A watcher gets the same texts, and each tick its number and how many players there are (32 bits each), and where each
// of them is (x and y, 16 bits each).
import { createHash } from 'node:crypto';
import { readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';

const TICKS = 30,
  SIZE = 65536,
  SPEED = 180,
  REACH = 220,
  TURN = 65536;
const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const MOST_UNSENT = 1 << 20;
let tick = 0;

// A machine that divides finds word of whom its other half has, before their connections end here. They play on there.
const WORD = process.env.AMOEBA_MOVED ?? '/run/amoeba/moved';
let elsewhere = new Set(),
  read;
function isElsewhere(name) {
  const word = statSync(WORD, { throwIfNoEntry: false }),
    which = `${word?.ino} ${word?.mtimeMs}`;
  if (word && which !== read) {
    read = which;
    elsewhere = new Set(JSON.parse(readFileSync(WORD)).callers);
  }
  // Only once: later somebody may call from the same address again.
  return elsewhere.delete(name);
}

// A daughter finds word of being one before anybody hears her, and of where the first machine is once she can call
// there.
const BORN = process.env.AMOEBA_BORN ?? '/run/amoeba/born';
let born, source;
function isDaughter() {
  const word = statSync(BORN, { throwIfNoEntry: false }),
    which = `${word?.ino} ${word?.mtimeMs}`;
  if (word && which !== born) {
    born = which;
    source?.close();
    const { first } = JSON.parse(readFileSync(BORN));
    if (first) watch(first, which);
  }
  return Boolean(word);
}

// Until she is somebody else's daughter.
function watch(first, which) {
  if (which !== born) return;
  source = new WebSocket(`ws://${first}:${watchersAt}/`);
  source.binaryType = 'arraybuffer';
  // The first text is for her, and says who she is.
  source.onmessage = () => {
    source.onmessage = ({ data }) => pass(typeof data === 'string' ? 1 : 2, Buffer.from(data));
  };
  source.onclose = () => setTimeout(watch, 200, first, which);
}

// The same to every watcher, so it is put together once.
function pass(opcode, payload) {
  const bytes = frame(opcode, payload);
  for (const watcher of [...watchers]) watcher.send(bytes);
}

function frame(opcode, payload) {
  const { length } = payload;
  return Buffer.concat([
    Buffer.from(length < 126 ? [0x80 | opcode, length] : [0x80 | opcode, 126, length >> 8, length & 255]),
    payload,
  ]);
}

class Player {
  constructor(room, socket, name) {
    this.room = room;
    this.socket = socket;
    this.name = name;
    this.x = Math.random() * SIZE;
    this.y = Math.random() * SIZE;
    this.heading = Math.random() * TURN;
    this.unread = Buffer.alloc(0);
  }

  leave() {
    const players = this.room;
    const at = players.indexOf(this);
    if (at < 0) return;
    players[at] = players.at(-1);
    players.pop();
    this.socket.destroy();
    if (players !== watchers && !isElsewhere(this.name)) players.gone.push(this.name);
  }

  say(opcode, payload) {
    this.send(frame(opcode, payload));
  }

  send(bytes) {
    this.socket.write(bytes);
    // Whoever does not listen for this long is not playing.
    if (this.socket.writableLength > MOST_UNSENT) this.leave();
  }

  // Frames may come in pieces, or several at once.
  hear(bytes) {
    this.unread = Buffer.concat([this.unread, bytes]);
    while (this.unread.length >= 6) {
      const [first, second] = this.unread;
      const length = second & 127;
      // Nothing a player has to say is longer, and a browser always masks it.
      if (length > 125 || !(second & 128)) return this.leave();
      if (this.unread.length < 6 + length) return;
      const mask = this.unread.subarray(2, 6);
      const payload = Buffer.from(this.unread.subarray(6, 6 + length)).map((byte, at) => byte ^ mask[at & 3]);
      this.unread = this.unread.subarray(6 + length);
      const opcode = first & 15;
      if (opcode === 8) return this.leave();
      if (opcode === 9) this.say(10, payload);
      if (opcode === 2 && length === 2) this.heading = payload.readUInt16BE();
    }
  }
}

function move(players) {
  for (const player of players) {
    const angle = (player.heading / TURN) * 2 * Math.PI;
    player.x += Math.cos(angle) * SPEED;
    player.y += Math.sin(angle) * SPEED;
    if (player.x < 0 || player.x >= SIZE || player.y < 0 || player.y >= SIZE) {
      player.x = Math.min(Math.max(player.x, 0), SIZE - 1);
      player.y = Math.min(Math.max(player.y, 0), SIZE - 1);
      player.heading = (player.heading + TURN / 2) % TURN;
    }
  }
  for (let i = 0; i < players.length; i++) {
    const one = players[i];
    for (let j = i + 1; j < players.length; j++) {
      const other = players[j];
      const x = one.x - other.x,
        y = one.y - other.y;
      if (x * x + y * y < REACH * REACH) [one.heading, other.heading] = [other.heading, one.heading];
    }
  }
}

function tell(players) {
  // A thousand names fit in 16 bits of length. Should more go at once, the others are told of in the next tick.
  const gone = players.gone.splice(0, 1000),
    bad = gone.length ? Buffer.from(JSON.stringify({ gone })) : null;
  for (const player of [...players]) {
    if (bad) player.say(1, bad);
    const news = Buffer.allocUnsafe(14);
    news.writeUInt32BE(tick, 0);
    news.writeUInt32BE(players.length, 4);
    // 65535.5 is a place in the arena, and does not fit in 16 bits.
    news.writeUInt16BE(Math.floor(player.x), 8);
    news.writeUInt16BE(Math.floor(player.y), 10);
    news.writeUInt16BE(Math.floor(player.heading), 12);
    player.say(2, news);
  }
  if (players !== rooms[0] || !watchers.length) return;
  if (bad) pass(1, bad);
  const news = Buffer.allocUnsafe(8 + 4 * players.length);
  news.writeUInt32BE(tick, 0);
  news.writeUInt32BE(players.length, 4);
  players.forEach(({ x, y }, at) => {
    news.writeUInt16BE(Math.floor(x), 8 + 4 * at);
    news.writeUInt16BE(Math.floor(y), 10 + 4 * at);
  });
  pass(2, news);
}

let due = performance.now();
function play() {
  tick = (tick + 1) >>> 0;
  const watched = watchersAt && isDaughter() ? rooms[0] : null;
  for (const room of [...rooms, ...named.values()]) {
    if (room === watched) continue;
    move(room);
    tell(room);
  }
  // Late is late: a tick that took too long is not made up for.
  due = Math.max(due + 1000 / TICKS, performance.now());
  setTimeout(play, due - performance.now());
}

// Its players, and the names of those who left since the last tick.
const empty = () => Object.assign([], { gone: [] });
const named = new Map();
function roomOf(path) {
  const name = /^\/room\/([^ /?]+)/.exec(path)?.[1];
  if (name && !named.has(name)) named.set(name, empty());
  return named.get(name);
}

function open(port, own = empty()) {
  const server = createServer((request, response) => {
    if (request.url !== '/rooms') return response.writeHead(426, { Upgrade: 'websocket' }).end();
    const rooms = [...named].filter(([, players]) => players.length).map(([name, players]) => [name, players.length]);
    response.end(JSON.stringify(Object.fromEntries(rooms)));
  });
  server.on('upgrade', (request, socket) => {
    const key = request.headers['sec-websocket-key'];
    // Whoever has hung up since they asked has no address any more.
    const { remoteAddress: address, remotePort } = socket;
    if (!key || !address) return socket.destroy();
    const accept = createHash('sha1')
      .update(key + GUID)
      .digest('base64');
    socket.setNoDelay();
    socket.write(
      `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );
    const room = roomOf(request.url) ?? own;
    const player = new Player(room, socket, `${address.replace('::ffff:', '')}:${remotePort}`);
    socket.on('data', (bytes) => player.hear(bytes));
    for (const end of ['error', 'end', 'close']) socket.on(end, () => player.leave());
    player.say(1, Buffer.from(JSON.stringify({ you: player.name, ticks: TICKS })));
    room.push(player);
  });
  return new Promise((done) => server.listen(port, '0.0.0.0', 4096, () => done(own)));
}

const first = Number(process.argv[2] ?? 7000),
  count = Number(process.argv[3] ?? 1),
  watchersAt = Number(process.argv[4] ?? 0);
const watchers = [];
const rooms = await Promise.all(Array.from({ length: count }, (_, at) => open(first + at)));
if (watchersAt) await open(watchersAt, watchers);
console.log('open');
play();
