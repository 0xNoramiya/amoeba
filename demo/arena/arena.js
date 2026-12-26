// SPDX-License-Identifier: Apache-2.0
// A game room. One thread, 30 ticks a second, and every player can bump into every other, so the more players there are
// the longer a tick takes. It knows nothing of machines that divide: half its players hanging up at once is a bad day
// like any other.
//
//   node arena.js [PORT]
//
// Speaks WebSocket. First a text: {"you": "ADDRESS:PORT"}. Then, each tick, 14 bytes: the tick's number and how many
// players are here (32 bits each, the highest byte first), and where you are (x, y, heading, 16 bits each).
// A player may steer by sending a heading, 2 bytes.
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';

const TICKS = 30, SIZE = 65536, SPEED = 180, REACH = 220, TURN = 65536;
const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const MOST_UNSENT = 1 << 20;
const players = [];
let tick = 0;

class Player {
  constructor(socket) {
    this.socket = socket;
    this.x = Math.random() * SIZE;
    this.y = Math.random() * SIZE;
    this.heading = Math.random() * TURN;
    this.unread = Buffer.alloc(0);
  }

  leave() {
    const at = players.indexOf(this);
    if (at < 0) return;
    players[at] = players.at(-1);
    players.pop();
    this.socket.destroy();
  }

  say(opcode, payload) {
    this.socket.write(Buffer.concat([Buffer.from([0x80 | opcode, payload.length]), payload]));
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

function move() {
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
      const x = one.x - other.x, y = one.y - other.y;
      if (x * x + y * y < REACH * REACH) [one.heading, other.heading] = [other.heading, one.heading];
    }
  }
}

function tell() {
  for (const player of [...players]) {
    const news = Buffer.allocUnsafe(14);
    news.writeUInt32BE(tick, 0);
    news.writeUInt32BE(players.length, 4);
    // 65535.5 is a place in the arena, and does not fit in 16 bits.
    news.writeUInt16BE(Math.floor(player.x), 8);
    news.writeUInt16BE(Math.floor(player.y), 10);
    news.writeUInt16BE(Math.floor(player.heading), 12);
    player.say(2, news);
  }
}

let due = performance.now();
function play() {
  tick = (tick + 1) >>> 0;
  move();
  tell();
  // Late is late: a tick that took too long is not made up for.
  due = Math.max(due + 1000 / TICKS, performance.now());
  setTimeout(play, due - performance.now());
}

const server = createServer((request, response) => response.writeHead(426, { Upgrade: 'websocket' }).end());
server.on('upgrade', (request, socket) => {
  const key = request.headers['sec-websocket-key'];
  if (!key) return socket.destroy();
  const accept = createHash('sha1').update(key + GUID).digest('base64');
  socket.setNoDelay();
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  const player = new Player(socket);
  socket.on('data', (bytes) => player.hear(bytes));
  for (const end of ['error', 'end', 'close']) socket.on(end, () => player.leave());
  player.say(1, Buffer.from(JSON.stringify({ you: `${socket.remoteAddress.replace('::ffff:', '')}:${socket.remotePort}` })));
  players.push(player);
});
server.listen(Number(process.argv[2] ?? 7000), '0.0.0.0', 4096, () => console.log('open'));
play();
