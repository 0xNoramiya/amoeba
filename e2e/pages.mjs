// SPDX-License-Identifier: Apache-2.0
// People with a real browser who write in the pads of an Etherpad server, for `e2e/pads.py pages`. The browser is an
// unmodified headless Chrome. This program tells it what to do over its debugging port: open a page, click, press keys.
//   node /tmp/pages.mjs BROWSER:PORT ADDRESS PAD...
// Each page has a browser context of its own, so it shares no connection and no cookie with another page. On
// 127.0.0.1:8080:
//   /open/N  opens N more pages of each pad, and returns for each whether the pad appeared and by which transport
//   /type    in every page a new word is typed. Returns for each pad which pages miss which words after 5 s
//   /state   the WebSockets that each page has opened and lost since it was opened
//   /end     ends the program
import { createServer } from 'node:http';

const [browser, address, ...pads] = process.argv.slice(2),
  sleep = (ms) => new Promise((done) => setTimeout(done, ms)),
  version = await (await fetch(`http://${browser}/json/version`)).json(),
  wire = new WebSocket(version.webSocketDebuggerUrl.replace(/^ws:\/\/[^/]+/, `ws://${browser}`)),
  asked = new Map(),
  pages = new Map();
let last = 0;
await new Promise((done, failed) => Object.assign(wire, { onopen: done, onerror: failed }));
wire.onmessage = ({ data }) => {
  const it = JSON.parse(data);
  if (it.id) {
    const { done, failed } = asked.get(it.id);
    asked.delete(it.id);
    return it.error ? failed(new Error(it.error.message)) : done(it.result);
  }
  const page = pages.get(it.sessionId);
  if (it.method === 'Network.webSocketCreated') page?.opened.push(it.params.url);
  if (it.method === 'Network.webSocketClosed') page.lost++;
};
const tell = (method, params = {}, sessionId) =>
  new Promise((done, failed) => {
    asked.set(++last, { done, failed });
    wire.send(JSON.stringify({ id: last, method, params, sessionId }));
  });

class Page {
  constructor(pad, nth) {
    Object.assign(this, { pad, name: `${pad}-${nth}`, opened: [], lost: 0, typed: 0 });
  }
  async open() {
    const { browserContextId } = await tell('Target.createBrowserContext'),
      { targetId } = await tell('Target.createTarget', { url: 'about:blank', browserContextId });
    this.session = (await tell('Target.attachToTarget', { targetId, flatten: true })).sessionId;
    pages.set(this.session, this);
    for (const domain of ['Network', 'Page', 'Runtime']) await this.tell(`${domain}.enable`);
    await this.tell('Emulation.setFocusEmulationEnabled', { enabled: true });
    await this.tell('Page.navigate', { url: `http://${address}/p/${this.pad}` });
    for (let tries = 0; tries < 100; tries++) {
      this.by = await this.look('window.pad?.collabClient && window.pad.socket?.io.engine?.transport.name');
      if (this.by === 'websocket' && (await this.text())) return this;
      await sleep(100);
    }
    return this;
  }
  tell(method, params) {
    return tell(method, params, this.session);
  }
  async look(expression) {
    const { result } = await this.tell('Runtime.evaluate', { expression, returnByValue: true });
    return result.value;
  }
  text() {
    return this.look(
      `document.querySelector('iframe[name=ace_outer]')?.contentDocument?.querySelector('iframe[name=ace_inner]')
        ?.contentDocument?.body?.innerText`,
    );
  }
  /** Clicks into the pad, goes to its end so as not to split a word of somebody else, and types a word. */
  async type() {
    const word = `${this.name}-${++this.typed}`;
    const at = await this.look(
      `(({ x, y, width }) => ({ x: x + width / 2, y: y + 40 }))(
        document.querySelector('iframe[name=ace_outer]').getBoundingClientRect())`,
    );
    for (const type of ['mousePressed', 'mouseReleased'])
      await this.tell('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
    const end = { key: 'End', code: 'End', windowsVirtualKeyCode: 35, modifiers: 2 };
    await this.tell('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...end, commands: ['MoveToEndOfDocument'] });
    await this.tell('Input.dispatchKeyEvent', { type: 'keyUp', ...end });
    for (const key of ` ${word} `) {
      await this.tell('Input.dispatchKeyEvent', { type: 'keyDown', text: key, key });
      await this.tell('Input.dispatchKeyEvent', { type: 'keyUp', key });
    }
    return word;
  }
}

const all = [],
  words = Object.fromEntries(pads.map((pad) => [pad, []])),
  of = (pad) => all.filter((it) => it.pad === pad);
/** Whether a page shows this word once, and no longer word that contains it. */
const shows = async (page, word) => ((await page.text()) ?? '').split(new RegExp(`\\b${word}\\b(?!-)`)).length === 2;
const orders = {
  open: async (many) => {
    const came = [];
    for (let nth = 0; nth < Number(many); nth++)
      for (const pad of pads) {
        const page = await new Page(pad, of(pad).length + 1).open();
        all.push(page);
        came.push([page.name, page.by ?? null]);
      }
    return Object.fromEntries(came);
  },
  type: async () => {
    // One after the other, as Etherpad mixes the letters of two people who type in the same place. Whoever is not in the
    // same pad any more is waited for 2 s.
    const shut = [];
    for (const page of all) {
      if (!(await page.text())) {
        shut.push(page.name);
        continue;
      }
      const word = await page.type();
      words[page.pad].push(word);
      for (let tries = 0; tries < 20; tries++) {
        if ((await Promise.all(of(page.pad).map((it) => shows(it, word)))).every(Boolean)) break;
        await sleep(100);
      }
    }
    let missing;
    for (let tries = 0; tries < 50; tries++) {
      missing = {};
      for (const page of all) {
        const seen = await Promise.all(words[page.pad].map((word) => shows(page, word))),
          these = words[page.pad].filter((_, nth) => !seen[nth]);
        if (these.length) missing[page.name] = these;
      }
      if (!Object.keys(missing).length) break;
      await sleep(100);
    }
    // A word that some pages of a pad have and others don't: these pages are not in the same pad any more.
    const apart = pads.flatMap((pad) =>
      words[pad].filter((word) => new Set(of(pad).map((it) => !!missing[it.name]?.includes(word))).size > 1),
    );
    return { pages: all.length, words: Object.values(words).flat().length, missing, apart, shut };
  },
  state: () => Object.fromEntries(all.map((it) => [it.name, { opened: it.opened.length, lost: it.lost }])),
  end: () => setTimeout(() => process.exit(), 100) && {},
};
createServer(async (request, answer) => {
  const [, what, much] = request.url.split('/');
  const did = await Promise.resolve(orders[what]?.(much) ?? { error: 'no such order' }).catch((error) => ({
    error: String(error.stack ?? error),
  }));
  answer.end(JSON.stringify(did));
}).listen(8080, '127.0.0.1', () => console.log('ready'));
