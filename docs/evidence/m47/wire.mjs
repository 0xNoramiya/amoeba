// SPDX-License-Identifier: Apache-2.0
// wire.mjs LISTEN TARGETHOST TARGETPORT: passes connections on and prints each request with the number of its connection
import net from 'node:net';
const [l, h, p] = process.argv.slice(2);
let n = 0;
net
  .createServer((c) => {
    const id = ++n,
      t = net.connect(+p, h);
    let k = 0,
      up = false;
    c.on('data', (d) => {
      if (!up) {
        const s = d.toString('latin1');
        const m = /^(GET|POST|HEAD) (\S+)/.exec(s);
        if (m) {
          k++;
          const ref = /\r\nreferer: (\S+)/i.exec(s)?.[1] ?? '-';
          console.log(
            JSON.stringify({
              id,
              k,
              len: d.length,
              what: m[1] + ' ' + m[2].slice(0, 90),
              ref: ref.replace(/^http:..[^/]*/, ''),
              up: /\r\nupgrade: websocket/i.test(s),
            }),
          );
          up = /\r\nupgrade: websocket/i.test(s);
        }
      }
      t.write(d);
    });
    t.on('data', (d) => c.write(d));
    c.on('close', () => {
      console.log(JSON.stringify({ id, closed: true }));
      t.destroy();
    });
    t.on('close', () => c.destroy());
    c.on('error', () => {});
    t.on('error', () => {});
  })
  .listen(+l, '0.0.0.0', () => console.log('up'));
