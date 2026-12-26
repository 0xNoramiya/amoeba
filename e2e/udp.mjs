// SPDX-License-Identifier: Apache-2.0
//   node udp.mjs serve PORT                        answers, and tells everybody who ever asked something twice a second
//   node udp.mjs ask ADDRESS PORT SECONDS          one caller, who listens so long and says whom they heard, and how often
//   node udp.mjs silent ADDRESS PORT SECONDS...    after how long a silence an answer still arrives
import { createSocket } from 'node:dgram';

const [what, ...words] = process.argv.slice(2), socket = createSocket('udp4');
if (what === 'serve') {
  const callers = new Map();
  socket.on('message', (said, { address, port }) => {
    const wait = Number(String(said)) * 1000;
    if (!wait) callers.set(`${address}:${port}`, [port, address]);
    setTimeout(() => socket.send(`you are ${address}:${port}`, port, address), wait);
  });
  setInterval(() => { for (const [port, address] of callers.values()) socket.send('beat', port, address); }, 500);
  socket.bind(Number(words[0]), () => console.log('serving'));
} else if (what === 'ask') {
  const [address, port, seconds] = words, heard = {};
  socket.on('message', (said, from) => {
    const what = `${from.address}:${from.port} ${said}`;
    heard[what] = (heard[what] ?? 0) + 1;
  });
  socket.send('0', Number(port), address);
  setTimeout(() => { console.log(JSON.stringify(heard)); process.exit(); }, seconds * 1000);
} else {
  const [address, port, ...waits] = words;
  const answers = await Promise.all(waits.map((seconds) => new Promise((done) => {
    const one = createSocket('udp4');
    one.on('message', () => { one.close(); done([seconds, 'arrives']); });
    one.send(seconds, Number(port), address);
    setTimeout(() => done([seconds, 'is lost']), seconds * 1000 + 3000);
  })));
  console.log(Object.fromEntries(answers));
  process.exit();
}
