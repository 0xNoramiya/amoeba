// SPDX-License-Identifier: Apache-2.0
// The WebSocket of one caller, written directly on the TCP connection, because it has to go on unchanged in a copy of
// the machine. Messages are numbered in both directions, so that both ends can tell whether one is missing or came
// twice.
import { createHash } from 'node:crypto';

const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
export const TEXT = 1,
  BINARY = 2,
  LONGEST = 125;
// A caller that does not read gets no more updates of the world once this many bytes are unsent. When it reads again,
// it continues with the current state.
const UNSENT = 48 << 10;
// The most messages that are read from one caller in a second, and in one burst. The rest waits in that caller's
// connection. So a caller that floods the machine is slowed down and not cut off, and takes no time from the others.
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
  /** `hear` gets each message after its number was checked. `gone` gets how the connection ended: 'bye' or 'broke'. */
  constructor(socket, hear, gone) {
    Object.assign(this, { socket, hear, gone });
    this.name = `${socket.remoteAddress?.replace('::ffff:', '')}:${socket.remotePort}`;
    /** How many messages were sent to the caller, the highest number received from it, and how many of its messages did
     * not have the next number. */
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

  /** Sends the reason, and closes the connection. */
  close(code, why) {
    if (this.over) return;
    const words = Buffer.from(why);
    this.socket.write(frame(8, Buffer.concat([Buffer.from([code >> 8, code & 255]), words])));
    this.over = true;
    this.socket.end();
    // A client that never closes its side is not waited for.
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

  /** `bytes` must have room for the message's number (32 bits) at offset 4. */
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
      // The page sends no longer messages and no fragmented ones, and browsers always mask their frames.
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
