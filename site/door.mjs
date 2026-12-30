// SPDX-License-Identifier: Apache-2.0
// Answers while there is no machine: the same page, and how far the first machine is. As soon as one is there, virtax's
// public port leads past this program and into her, and it is not asked any more.
//
//   node door.mjs [PORT]
//
// It is the one part on the server itself that the whole world talks to. So it runs as a user of its own who may do
// nothing, gives no orders, and passes on nothing but that somebody has come: the time of one empty file.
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
