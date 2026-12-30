// SPDX-License-Identifier: Apache-2.0
// A server with state, and its callers. Each room has a number, in memory and in a file, and callers add to it.
//   node keeps.mjs serve PORT
//   node keeps.mjs stay ADDRESS PORT ROOMS   a caller in each room adds 1 ten times a second until the file /stop
//                                            exists. Prints the last number each caller got: {"room": number}
//   node keeps.mjs ask ADDRESS PORT ROOMS    prints what a newcomer to each room gets:
//                                            {"room": [in memory, in the file]}
import { closeSync, existsSync, fsyncSync, mkdirSync, openSync, readFileSync, writeSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { createInterface } from 'node:readline';
const [what, ...words] = process.argv.slice(2);

if (what === 'serve') {
  const rooms = new Map();
  mkdirSync('/kept', { recursive: true });
  createServer((caller) => {
    let room;
    caller.on('error', () => {});
    createInterface({ input: caller })
      .on('error', () => {})
      .on('line', (line) => {
        room ??= line.match(/^GET \/room\/(\w+)/)?.[1];
        if (!line.startsWith('add ')) return;
        const number = (rooms.get(room) ?? 0) + Number(line.slice(4));
        rooms.set(room, number);
        if (line !== 'add 0') {
          const file = openSync(`/kept/${room}`, 'w');
          writeSync(file, `${number}`);
          fsyncSync(file);
          closeSync(file);
        }
        const kept = existsSync(`/kept/${room}`) ? Number(readFileSync(`/kept/${room}`, 'utf8')) : 0;
        caller.write(`${JSON.stringify([number, kept])}\n`);
      });
  }).listen(Number(words[0]));
} else {
  const [address, port, many] = words;
  const heard = {};
  await Promise.all(
    Array.from(
      { length: Number(many) },
      (_, at) =>
        new Promise((done, failed) => {
          const room = `r${at}`,
            it = connect(Number(port), address);
          it.setTimeout(20000, () => failed(new Error(`${room} hears nothing`))).on('error', failed);
          it.write(`GET /room/${room}\nadd ${what === 'stay' ? 1 : 0}\n`);
          createInterface({ input: it })
            .on('error', () => {})
            .on('line', (line) => {
              const [number, kept] = JSON.parse(line);
              if (what === 'stay' && number !== (heard[room] ?? number - 1) + 1)
                failed(new Error(`${room} was at ${heard[room]} and is at ${number}`));
              heard[room] = what === 'stay' ? number : [number, kept];
              if (what === 'stay' && !existsSync('/stop')) setTimeout(() => it.write('add 1\n'), 100);
              else {
                it.end();
                done();
              }
            });
        }),
    ),
  );
  console.log(JSON.stringify(heard));
}
