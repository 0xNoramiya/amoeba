// SPDX-License-Identifier: Apache-2.0
// The programs that play along. They keep a lone visitor company, and give every machine enough callers to divide. They
// are callers like all others, with TCP connections of their own, which are divided too. They identify themselves as
// programs, and the page shows them as such.
//
//   node programs.mjs FILE FROM     FILE has the keeper's instructions, FROM is the address the programs connect from
import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { connect } from 'node:net';

const [FILE, FROM] = process.argv.slice(2),
  all = new Set();
const tally = { opened: 0, asked: 0, broke: 0 };
let wanted = { at: null, want: 0, hold: true },
  next = 0;

class Program {
  constructor(address) {
    Object.assign(this, {
      address,
      number: 0,
      unread: Buffer.alloc(0),
      open: false,
      lazy: Math.random(),
      heard: Date.now(),
    });
    this.socket = connect({ host: address, port: 7000, localAddress: FROM });
    this.socket.setNoDelay();
    this.socket.on('connect', () =>
      this.socket.write(
        `GET /play?as=program HTTP/1.1\r\nHost: here\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n\r\n`,
      ),
    );
    this.socket.on('data', (bytes) => this.read(bytes));
    this.socket.on('error', () => {});
    this.socket.on('close', () => {
      all.delete(this);
      if (this.open && !this.bye) tally.broke++;
    });
  }
  say(opcode, payload) {
    const mask = randomBytes(4),
      head = Buffer.from([0x80 | opcode, 0x80 | payload.length]);
    this.socket.write(Buffer.concat([head, mask, payload.map((byte, at) => byte ^ mask[at & 3])]));
  }
  read(bytes) {
    // There is no internet between these programs and the machines, so a pause logged here arose on the server.
    const paused = Date.now() - this.heard;
    if (this.id && paused > 500)
      console.log(JSON.stringify({ paused, letter: this.letter, until: new Date().toISOString() }));
    this.heard = Date.now();
    this.unread = Buffer.concat([this.unread, bytes]);
    if (!this.open) {
      const end = this.unread.indexOf('\r\n\r\n');
      if (end < 0) return;
      if (!this.unread.subarray(0, 12).equals(Buffer.from('HTTP/1.1 101'))) return this.socket.destroy();
      this.open = true;
      tally.opened++;
      this.unread = this.unread.subarray(end + 4);
    }
    while (this.unread.length >= 2) {
      const opcode = this.unread[0] & 15,
        short = this.unread[1],
        [length, head] =
          short < 126 ? [short, 2] : [this.unread.length >= 4 ? this.unread.readUInt16BE(2) : Infinity, 4];
      if (this.unread.length < head + length) return;
      const payload = this.unread.subarray(head, head + length);
      this.unread = this.unread.subarray(head + length);
      if (opcode === 8) {
        this.bye = true;
        tally.asked++;
        this.socket.end();
        return;
      }
      if (opcode === 1 && !this.id) this.id = JSON.parse(payload).you;
      if (opcode === 2) {
        this.letter = payload[1];
        this.look(payload);
      }
    }
  }
  /** Swims to one of the three nearest crumbs, not always to the nearest, so that some are left for the visitors. */
  look(news) {
    if (Date.now() < (this.until ?? 0)) return;
    this.until = Date.now() + 700 + 900 * this.lazy;
    const [bodies, crumbs] = [news.readUInt16LE(20), news.readUInt16LE(22)],
      places = [];
    let me;
    for (let i = 0; i < bodies; i++)
      if (news.readUInt32LE(24 + 10 * i) === this.id)
        me = [news.readInt16LE(28 + 10 * i), news.readInt16LE(30 + 10 * i)];
    for (let i = 0; i < crumbs; i++)
      places.push([news.readInt16LE(24 + 10 * bodies + 4 * i), news.readInt16LE(26 + 10 * bodies + 4 * i)]);
    if (!me) return;
    places.sort((a, b) => Math.hypot(a[0] - me[0], a[1] - me[1]) - Math.hypot(b[0] - me[0], b[1] - me[1]));
    const [x, y] = places[Math.floor(Math.random() * Math.min(3, places.length))] ?? [
      me[0] * 0.5 + (Math.random() - 0.5) * 600,
      me[1] * 0.5 + (Math.random() - 0.5) * 600,
    ];
    const said = Buffer.alloc(9);
    said[0] = 1;
    said.writeUInt32LE(++this.number, 1);
    said.writeInt16LE(Math.round(x), 5);
    said.writeInt16LE(Math.round(y), 7);
    this.say(2, said);
  }
}

let told = '',
  due = 0;
setInterval(() => {
  try {
    wanted = JSON.parse(readFileSync(FILE));
  } catch {
    wanted = { at: null, want: 0, hold: true };
  }
  for (const it of all) if (it.address !== wanted.at || Date.now() - it.heard > 30_000) it.socket.destroy();
  // No program joins while a machine is divided, because the keeper has already worked out which callers move.
  if (wanted.at && !wanted.hold && all.size < wanted.want && Date.now() > next) {
    all.add(new Program(wanted.at));
    next = Date.now() + (all.size < wanted.want / 2 ? 20 : 400);
  }
  const now = JSON.stringify({ here: [...all].filter((it) => it.open).length, ...tally });
  if (now !== told && Date.now() > due) {
    console.log((told = now));
    due = Date.now() + 10_000;
  }
}, 50);
