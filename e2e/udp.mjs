// SPDX-License-Identifier: Apache-2.0
// A UDP server and its callers, for e2e/udp.py.
//   node udp.mjs serve PORT                        answers, and sends a "beat" twice a second to all callers of `ask`
//   node udp.mjs ask ADDRESS PORT SECONDS          one caller, which listens for SECONDS and prints which messages it
//                                                  got, from which address, and how often
//   node udp.mjs silent ADDRESS PORT SECONDS...    whether an answer still arrives after a silence of SECONDS: for a
//                                                  new caller, and for one that had answers before
//   node udp.mjs again ADDRESS PORT SECONDS...     whether a caller that sends again after a silence of SECONDS has the
//                                                  same address and port at the server
import { createSocket } from 'node:dgram';

const [what, ...words] = process.argv.slice(2),
  socket = createSocket('udp4');
if (what === 'serve') {
  const callers = new Map();
  socket.on('message', (said, { address, port }) => {
    const wait = Number(String(said)) * 1000;
    if (!wait) callers.set(`${address}:${port}`, [port, address]);
    setTimeout(() => socket.send(`you are ${address}:${port}`, port, address), wait);
  });
  setInterval(() => {
    for (const [port, address] of callers.values()) socket.send('beat', port, address);
  }, 500);
  socket.bind(Number(words[0]), () => console.log('serving'));
} else if (what === 'ask') {
  const [address, port, seconds] = words,
    heard = {};
  socket.on('message', (said, from) => {
    const what = `${from.address}:${from.port} ${said}`;
    heard[what] = (heard[what] ?? 0) + 1;
  });
  socket.send('0', Number(port), address);
  setTimeout(() => {
    console.log(JSON.stringify(heard));
    process.exit();
  }, seconds * 1000);
} else if (what === 'again') {
  const [address, port, ...waits] = words;
  const who = (one) =>
    new Promise((done) => {
      one.once('message', (said) => done(String(said)));
      one.send('0.01', Number(port), address);
      setTimeout(() => done('no answer'), 3000);
    });
  const answers = await Promise.all(
    waits.map(async (seconds) => {
      const one = createSocket('udp4'),
        first = await who(one);
      await new Promise((done) => setTimeout(done, seconds * 1000));
      const then = await who(one);
      return [`${seconds} s`, first === then ? 'the same' : `another: ${first}, then ${then}`];
    }),
  );
  console.log(Object.fromEntries(answers));
  process.exit();
} else {
  const [address, port, ...waits] = words;
  const heard = (one, wait) =>
    new Promise((done) => {
      one.once('message', () => done(true));
      setTimeout(() => done(false), wait);
    });
  const say = async (one, seconds) => {
    one.send(String(seconds), Number(port), address);
    return heard(one, seconds * 1000 + 3000);
  };
  const answers = await Promise.all(
    [0, 3].flatMap((before) =>
      waits.map(async (seconds) => {
        const one = createSocket('udp4');
        // Not 0: the server would then send this caller its beats from there on.
        for (let nth = 0; nth < before; nth++) await say(one, 0.1);
        return [`${seconds} s${before ? ', known' : ''}`, (await say(one, seconds)) ? 'arrives' : 'is lost'];
      }),
    ),
  );
  console.log(Object.fromEntries(answers));
  process.exit();
}
