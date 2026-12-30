// SPDX-License-Identifier: Apache-2.0
// Answers while there is no machine: serves the same page, and reports how far the start of the first machine is. As
// soon as that machine is there, virtax's public port leads directly to it, and this program gets no more requests.
//
//   node door.mjs [PORT]
//
// It is the only part on the server itself that can be reached from the internet. So it runs as a user of its own
// without privileges, and gives no orders. It passes on only that a visitor has come, as the modification time of an
// empty file.
import { closeSync, openSync, readFileSync, utimesSync } from 'node:fs';
import { createServer } from 'node:http';
import { page as whole } from './page.mjs';
import { serve, strict } from './web.mjs';

const page = whole();
const NOW = `${process.env.SITE_RUN ?? '/run/amoeba-site'}/now.json`,
  COME = process.env.SITE_COME ?? '/run/amoeba-site-door/come';
const now = () => {
  try {
    return JSON.parse(readFileSync(NOW));
  } catch {
    return { phase: 'broken' };
  }
};
const come = () => {
  closeSync(openSync(COME, 'w'));
  utimesSync(COME, new Date(), new Date());
};
strict(createServer(serve(page, now, come)))
  .on('upgrade', (_, socket) => socket.destroy())
  .listen(Number(process.argv[2] ?? 30000), '0.0.0.0', () => console.log('open'));
