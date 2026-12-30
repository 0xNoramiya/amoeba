// SPDX-License-Identifier: Apache-2.0
// One caller's WebSocket, on the bare connection: it has to go on in a copy of the machine as if nothing had been.
// Every message has a number, both ways, so that both ends can say whether one is missing or came twice.
import { createHash } from 'node:crypto';

const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
export const TEXT = 1,
  BINARY = 2,
  LONGEST = 125;
// Who does not read gets no more once so much waits for them, and goes on where they are when they read again.
const UNSENT = 48 << 10;
// So many messages a second are heard of one caller, and so many at once. The rest waits in their own connection:
// whoever floods is slowed down, not cut off, and takes no time from the others.
const EACH_SECOND = 200,
  AT_ONCE = 2500;

export function frame(opcode, payload) {
  const { length } = payload;
  const head = length < 126 ? [0x80 | opcode, length] : [0x80 | opcode, 126, length >> 8, length & 255];
  if (length > 65535) throw new Error('too long for one frame');
  return Buffer.concat([Buffer.from(head), payload]);
}

export function accept(request, socket) {
  const key = request.headers['sec-websocket-key'];
  if (typeof key !== 'string' || key.length !== 24) return false;
  socket.setNoDelay();
  socket.write(
    `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${createHash(
      'sha1',
    )
      .update(key + GUID)
      .digest('base64')}\r\n\r\n`,
  );
  return true;
}

export class Caller {
  /** `hear` gets each message with its number already looked at, `gone` how it ended: 'bye' or 'broke'. */
  constructor(socket, hear, gone) {
    Object.assign(this, { socket, hear, gone });
    this.name = `${socket.remoteAddress?.replace('::ffff:', '')}:${socket.remotePort}`;
    /** Messages said to them, the highest number heard of them, and how many were not the next one. */
    this.said = 0;
    this.heard = 0;
    this.odd = 0;
    this.unread = Buffer.alloc(0);
    this.budget = AT_ONCE;
    this.filled = performance.now();
    socket.on('data', (bytes) => {
      this.unread = Buffer.concat([this.unread, bytes]);
      this.read();
    });
    for (const [end, how] of [
      ['end', 'bye'],
      ['error', 'broke'],
      ['close', 'broke'],
    ])
      socket.on(end, () => this.end(how));
  }

  end(how) {
    if (this.over) return;
    this.over = true;
    this.socket.destroy();
    this.gone(how);
  }

  /** Says why, and hangs up. */
  close(code, why) {
    if (this.over) return;
    const words = Buffer.from(why);
    this.socket.write(frame(8, Buffer.concat([Buffer.from([code >> 8, code & 255]), words])));
    this.over = true;
    this.socket.end();
    // Who never hangs up from their side is not waited for.
    setTimeout(() => this.socket.destroy(), 3000).unref();
    this.gone('bye');
  }

  get slow() {
    return this.socket.writableLength > UNSENT;
  }

  text(it) {
    this.said++;
    this.socket.write(frame(TEXT, Buffer.from(JSON.stringify({ ...it, n: this.said }))));
  }

  /** `bytes` has room for the number at its fifth byte. */
  binary(bytes) {
    bytes.writeUInt32LE(++this.said, 4);
    this.socket.write(frame(BINARY, bytes));
  }

  read() {
    if (this.over || this.waits) return;
    const now = performance.now();
    this.budget = Math.min(AT_ONCE, this.budget + ((now - this.filled) / 1000) * EACH_SECOND);
    this.filled = now;
    while (this.unread.length >= 2) {
      const [first, second] = this.unread,
        length = second & 127;
      // Nothing the page says is longer, it says it in one frame, and a browser always masks it.
      if (length > LONGEST || !(second & 128) || !(first & 128) || first & 0x70)
        return this.close(1009, 'No frame here is longer than 125 bytes, or in pieces.');
      if (this.unread.length < 6 + length) return;
      if (this.budget < 1) return this.wait();
      this.budget--;
      const mask = this.unread.subarray(2, 6),
        payload = Buffer.from(this.unread.subarray(6, 6 + length));
      for (let at = 0; at < length; at++) payload[at] ^= mask[at & 3];
      this.unread = this.unread.subarray(6 + length);
      const opcode = first & 15;
      if (opcode === 8) return this.end('bye');
      if (opcode === 9) this.socket.write(frame(10, payload));
      if (opcode === BINARY && length >= 5) {
        const number = payload.readUInt32LE(1);
        if (number !== this.heard + 1) this.odd++;
        this.heard = Math.max(this.heard, number);
        this.hear(payload);
      }
      if (this.over) return;
    }
  }

  wait() {
    this.waits = true;
    this.socket.pause();
    setTimeout(() => {
      this.waits = false;
      if (this.over) return;
      this.socket.resume();
      this.read();
    }, 100);
  }
}
