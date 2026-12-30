// SPDX-License-Identifier: Apache-2.0
// A game server with several rooms: one at each port, and any number of further rooms that players ask for by name at
// any port. One thread runs 30 ticks a second for all rooms. Every player can collide with every other in the same
// room, so a tick takes longer the more players there are. The program needs no knowledge of divisions: to it, a
// division looks as if half of its players had hung up at once. Its only concession is that it does not report the
// players who moved as gone: see isElsewhere.
//
//   node arena.js [PORT [ROOMS [WATCHERS]]]     the first room is at PORT, the next at the port after it
//
// Callers at port WATCHERS do not play. They get the state of the first room. Here the program does take part in a
// division: a watched room cannot be halved together with its watchers. So a daughter stops this room, connects to the
// first machine as a single watcher, and relays what it receives. The room's players must stay with the first machine
// (--pin).
//
// A request for /room/NAME enters the room of that name, any other request the port's own room.
// /rooms returns the number of players in each named room.
// The protocol is WebSocket. First comes a text, {"you": "ADDRESS:PORT", "ticks": 30}, with the intended ticks per
// second. Then each tick sends 14 bytes: the tick's number and the number of players in this room (32 bits each, big
// endian), and the player's own x, y and heading (16 bits each). If players have left this room, a text precedes it:
// {"gone": ["ADDRESS:PORT"]}, with the names from their own first texts.
// A player steers by sending a heading, 2 bytes.
// A watcher gets the same texts. Each tick it gets the tick's number and the number of players (32 bits each), and the
// position of each player (x and y, 16 bits each).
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

// After a division each half finds a file that lists the callers of the other half, before their connections end here.
// Those players continue there.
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
  // Each entry counts once: later another caller may have the same address and port.
  return elsewhere.delete(name);
}

// This file tells a machine that it is a daughter. It is there before any packet of the daughter reaches a caller. The
// first machine's address is added as soon as the daughter can connect to it.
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

// Reconnects until the machine is a daughter of another division (`born` has changed).
function watch(first, which) {
  if (which !== born) return;
  source = new WebSocket(`ws://${first}:${watchersAt}/`);
  source.binaryType = 'arraybuffer';
  // The first text is for this connection only: it contains this machine's own name.
  source.onmessage = () => {
    source.onmessage = ({ data }) => pass(typeof data === 'string' ? 1 : 2, Buffer.from(data));
  };
  source.onclose = () => setTimeout(watch, 200, first, which);
}

// Every watcher gets the same bytes, so the frame is built once.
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
    // A player that leaves this much unread is no longer playing.
    if (this.socket.writableLength > MOST_UNSENT) this.leave();
  }

  // A chunk may contain part of a frame, or several frames.
  hear(bytes) {
    this.unread = Buffer.concat([this.unread, bytes]);
    while (this.unread.length >= 6) {
      const [first, second] = this.unread;
      const length = second & 127;
      // No message of a player is longer, and a browser always masks its frames.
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
  // A thousand names fit into a frame with a 16-bit length. If more leave at once, the rest follow in the next tick.
  const gone = players.gone.splice(0, 1000),
    bad = gone.length ? Buffer.from(JSON.stringify({ gone })) : null;
  for (const player of [...players]) {
    if (bad) player.say(1, bad);
    const news = Buffer.allocUnsafe(14);
    news.writeUInt32BE(tick, 0);
    news.writeUInt32BE(players.length, 4);
    // A coordinate can be 65535.5, which does not fit in 16 bits.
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
  // A tick that took too long is not made up for.
  due = Math.max(due + 1000 / TICKS, performance.now());
  setTimeout(play, due - performance.now());
}

// A room: the array of its players, and in `gone` the names of those who left since the last tick.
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
    // If the caller has hung up since its request, the socket has no address any more.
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
