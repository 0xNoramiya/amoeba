// SPDX-License-Identifier: Apache-2.0
// Callers of rig/asks, who say the room they want in every way a caller may. One line of JSON for each call: from which
// port, what came back and how it ended.
//   node words.mjs ADDRESS PORT each                    every way once, and one who never finishes: takes half a minute
//   node words.mjs ADDRESS PORT many ROOMS              one call for each room, from ports 30000 on, and before them
// one that names none
//   node words.mjs ADDRESS PORT steady A-SECOND SECONDS [LONG [FROM]]  calls all the while, for 50 rooms, and exactly
//                                                       so many: whoever falls behind makes the rest later. Only the
// sum is
//                                                       said. With LONG every other one has so many bytes behind the
// name,
//                                                       with FROM they come from the ports after that, one after the
// other.
//                                                       `late` is when those who took over 150 ms dialed, were answered
// and were served
//                                                       `behind` is how late this program itself was with a call at
// most: when it
//                                                       stands still, whoever is served meanwhile looks late too
//   node words.mjs ADDRESS PORT through A-SECOND SECONDS ROOMS [PATIENCE]  the same through something that may take
// longer than a minute,
//                                                       with a line for each call: the room, when it dialed, was
// answered
//                                                       and was over, and whether it was served. It has 150 s, or
// PATIENCE
//   node words.mjs ADDRESS PORT never MANY SECONDS      so many callers with a name of 7,900 letters that does not end
//   node words.mjs ADDRESS PORT busy MANY               so many callers at once, and one who says it slowly after them
import { connect } from 'node:net';
const [address, port, what, ...more] = process.argv.slice(2);
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

function call(way, pieces, { from, wait = 0, hangs = false, silent = 0, patience = 60000 } = {}) {
  const began = Date.now();
  return new Promise((done) => {
    const it = connect({ host: address, port, localPort: from, allowHalfOpen: true });
    let said = '',
      local,
      end = 'closed',
      answered;
    it.setNoDelay(true).setTimeout(patience, () => {
      end = 'nothing';
      local ??= it.localPort;
      it.destroy();
    });
    it.on('connect', async () => {
      local = it.localPort;
      answered = Date.now();
      // Meanwhile their kernel shows once a second that they are still there.
      if (silent) {
        it.setKeepAlive(true, 1000);
        await pause(silent);
      }
      for (const piece of pieces) {
        if (it.destroyed) return;
        it.write(piece);
        if (wait) await pause(wait);
      }
      if (hangs) it.end();
    });
    it.on('data', (bytes) => {
      said += bytes;
    });
    it.on('end', () => {
      it.end();
    });
    it.on('error', (error) => {
      end = error.code;
    });
    it.on('close', () => {
      done({
        way,
        port: local,
        first: said.split('\n')[0].slice(0, 80),
        bytes: said.length,
        again: Number(said.match(/\nagain=(\d+) /)?.[1]),
        end,
        ms: Date.now() - began,
        at: began,
        answered,
      });
    });
  });
}
const ask = (room) => `GET /room/${room} HTTP/1.1\r\n\r\n`;
const long = (room, more) => `GET /room/${room} ${'y'.repeat(more)}\r\n`;
const heard = (it, room) =>
  it.end === 'closed' && it.first.startsWith(`asked=GET /room/${room} yyy`) && it.bytes > 20000;
const served = (it, room) =>
  it.end === 'closed' && it.first === `asked=GET /room/${room} HTTP/1.1` && it.bytes === it.first.length + 20001;
const say = (it) => console.log(JSON.stringify(it));

if (what === 'each') {
  const one = ask('one');
  const calls = [
    call('at once', [one], { from: 41001 }),
    call('in pieces', ['GE', 'T /ro', 'om/on', 'e HTTP/1.1\r\n', '\r\n'], { from: 41002, wait: 50 }),
    call('byte by byte', [...one], { from: 41003, wait: 5 }),
    call('much at once', [`GET /room/one ${'y'.repeat(480)}\r\n`], { from: 41004 }),
    call('no room', ['POST /else HTTP/1.1\r\n\r\n'], { from: 41005 }),
    call('no word', [], { from: 41006, hangs: true }),
    call('never finished', ['GET /room/on'], { from: 41007 }),
    call('silent at first', [one], { from: 41010, silent: 4500 }),
    call('ends with the name', ['GET /room/one'], { from: 41008, hangs: true }),
  ];
  // As soon as the server has hung up, from the same port.
  calls.push(
    (async () => {
      const all = [];
      while (all.length < 20) {
        const it = await call('again', [ask('one')], { from: 41009 });
        // The caller's own kernel is not done with the connection before: that was no call.
        if (it.end === 'EADDRNOTAVAIL') await pause(1);
        else all.push(it);
      }
      return {
        way: 'again',
        port: 41009,
        of: all.length,
        served: all.filter((it) => served(it, 'one')).length,
        slowest: Math.max(...all.map((it) => it.ms)),
        ends: [...new Set(all.map((it) => it.end))],
      };
    })(),
  );
  (await Promise.all(calls)).forEach(say);
} else if (what === 'many') {
  const rooms = Array.from({ length: Number(more[0]) }, (_, at) => at);
  const none = await call('many', ['POST /else HTTP/1.1\r\n\r\n'], { from: 29999 });
  say({ room: null, port: none.port, served: none.first === 'asked=POST /else HTTP/1.1', end: none.end, ms: none.ms });
  for (const room of rooms) {
    const it = await call('many', [ask(room)], { from: 30000 + room });
    say({ room, port: it.port, served: served(it, room), again: it.again, end: it.end, ms: it.ms });
  }
} else if (what === 'never') {
  const [many, seconds] = more.map(Number),
    sum = { callers: 0, refused: 0 };
  // The short ones fill what is left when no long one fits.
  const all = Array.from(
    { length: many + 300 },
    (_, at) =>
      new Promise((done) => {
        const it = connect({ host: address, port }, () => {
          sum.callers++;
          it.write('GET /room/' + 'x'.repeat(at < many ? 7900 : 10));
        });
        it.on('error', () => {
          sum.refused++;
        });
        it.on('close', done);
        setTimeout(() => it.destroy(), seconds * 1000);
      }),
  );
  await Promise.all(all);
  say(sum);
} else if (what === 'through') {
  const [rate, seconds, rooms, patience = 150] = more.map(Number),
    start = Date.now(),
    open = [];
  for (let n = 0; n < rate * seconds; n++) {
    const wait = start + (n * 1000) / rate - Date.now();
    if (wait > 0) await pause(wait);
    const room = n % rooms;
    open.push(
      call('through', [ask(room)], { patience: patience * 1000 }).then((it) =>
        say({ room, at: it.at, answered: it.answered, over: it.at + it.ms, served: served(it, room), end: it.end }),
      ),
    );
  }
  await Promise.all(open);
} else if (what === 'busy') {
  const many = Array.from({ length: Number(more[0]) }, () => call('at once', [ask('one')]));
  await pause(1500);
  // Longer than their kernel waits before it says something again: they are told that they were heard.
  const slow = await call('slowly', ['GET /ro', 'om/one HTTP/1.1\r\n\r\n'], { from: 41011, wait: 700 }),
    all = await Promise.all(many);
  say(slow);
  say({
    way: 'at once',
    of: all.length,
    served: all.filter((it) => served(it, 'one')).length,
    ends: [...new Set(all.map((it) => it.end))],
  });
} else {
  const [rate, seconds, size = 0, from = 0] = more.map(Number),
    sum = { calls: 0, served: 0, behind: 0, failed: [] },
    late = [],
    took = [],
    open = new Set();
  const start = Date.now(),
    all = Math.round(rate * seconds);
  for (let n = 0; n < all; n++) {
    const wait = start + (n * 1000) / rate - Date.now();
    if (wait > 0) await pause(wait);
    sum.behind = Math.max(sum.behind, Math.round(Date.now() - start - (n * 1000) / rate));
    const one = (async () => {
      const it = await call(
        'steady',
        n % 2 ? [size ? long(n % 50, size) : ask(n % 50)] : ['GET /ro', `om/${n % 50} HTTP/1.1\r\n\r\n`],
        { wait: n % 2 ? 0 : 5, from: from ? from + n : undefined },
      );
      sum.calls++;
      took.push(it.ms);
      if (it.ms > 150) late.push([it.at, it.answered, it.at + it.ms]);
      if (n % 2 && size ? heard(it, n % 50) : served(it, n % 50)) sum.served++;
      else if (sum.failed.length < 10) sum.failed.push(it);
    })();
    open.add(one);
    one.then(() => open.delete(one));
  }
  await Promise.all(open);
  took.sort((a, b) => a - b);
  const share = (part) => took[Math.floor(part * (took.length - 1))];
  say({
    ...sum,
    p50: share(0.5),
    p99: share(0.99),
    slowest: share(1),
    over_a_second: took.filter((ms) => ms > 1000).length,
    over_three: took.filter((ms) => ms > 3000).length,
    late,
    seconds: Math.round((Date.now() - start) / 1000),
  });
}
