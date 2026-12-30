// SPDX-License-Identifier: Apache-2.0
// People who write in the pads of an Etherpad server, for e2e/pads.py. They run in Etherpad's own image, with
// Etherpad's own code for what a browser does with a pad: its client's changeset tracker, and its socket.io client.
//   node --require tsx/cjs /tmp/pads.mjs ADDRESS PADS PEOPLE [EVERY]    PEOPLE in each pad. Each types a word every EVERY ms
//                                                                   (1000), and removes every fifth of its words again
// A word contains the pad, the person and a number, so it exists once. A person joins as the page of a pad does: it
// loads the page, begins the connection with polling and changes to a WebSocket. Nobody connects a second time: whoever
// is cut off stays cut off, and is reported. The program prints a line of JSON every second.
// On 127.0.0.1:8080:
//   /join    one more person enters each pad and types too
//   /ports   the local ports of the connections of each pad
//   /check   everybody stops typing and waits until all their edits are confirmed. A new reader opens each pad. Then
//            every text is compared with what was typed. Two of the pads are also exported as text, two others the next
//            time: Etherpad allows an address 10 exports in 90 seconds. Afterwards they type on
//   /end     ends the program
import { createServer, get } from 'node:http';
import { createRequire } from 'node:module';
const require = createRequire('/opt/etherpad-lite/src/node/server.ts'),
  { io } = require('socket.io-client'),
  { applyToAText, cloneAText, makeSplice } = require('../static/js/Changeset.ts'),
  { default: AttributePool } = require('../static/js/AttributePool.ts'),
  { makeChangesetTracker } = require('../static/js/changesettracker.ts');

const [address, pads, many, every = '1000'] = process.argv.slice(2),
  // Etherpad's client sends its changes at most twice a second (`commitDelay` in collab_client.ts).
  COMMIT = 500,
  now = () => performance.now(),
  sleep = (ms) => new Promise((done) => setTimeout(done, ms)),
  names = Array.from({ length: Number(pads) }, (_, nth) => `pad${String(nth).padStart(2, '0')}`),
  people = [],
  gone = [],
  bad = [];
let typing = true,
  exports = 0;
// Etherpad's tracker reads the person's author id from the page.
globalThis.window = { pad: { myUserInfo: {} } };

/** A request on a connection of its own. */
const fetched = (path, headers = {}) =>
  new Promise((done, failed) =>
    get({ host: address.split(':')[0], port: address.split(':')[1], path, headers, agent: false }, (answer) => {
      let text = '';
      answer.setEncoding('utf8').on('data', (more) => (text += more));
      answer.on('end', () => done({ status: answer.statusCode, headers: answer.headers, text }));
      answer.on('error', failed);
    }).on('error', failed),
  );

class Person {
  constructor(pad, nth, reads = false) {
    Object.assign(this, { pad, nth, reads, name: `${pad}:${nth}`, there: null, rev: -1, typed: 0, words: new Map() });
    Object.assign(this, { committing: false, confirmed: 0, sent: 0, last: now(), silence: 0, wait: 0 });
    this.pool = new AttributePool();
    this.tracker = makeChangesetTracker(globalThis, this.pool, {
      withCallbacks: (_, use) =>
        use({
          setDocumentAttributedText: (text) => (this.text = cloneAText(text)),
          applyChangesetToDocument: (change) => (this.text = applyToAText(change, this.text, this.pool)),
        }),
    });
  }
  async enter() {
    const page = await fetched(`/p/${this.pad}`);
    if (page.status !== 200) throw new Error(`${this.name}: the page of the pad has status ${page.status}`);
    const cookie = (page.headers['set-cookie'] ?? []).map((it) => it.split(';')[0]).join('; ');
    this.socket = io(`http://${address}/`, {
      path: '/socket.io',
      query: { padId: this.pad },
      transports: ['polling', 'websocket'],
      reconnection: false,
      forceNew: true,
      extraHeaders: { cookie },
      auth: (tell) =>
        fetched('/pad-socket-token', { cookie }).then(
          ({ text }) => tell({ padSocketToken: JSON.parse(text).token }),
          (error) => this.leaves(`no token: ${error.message}`),
        ),
    });
    this.socket.on('connect', () => {
      this.socket.io.engine.on('packet', () => {
        const at = now();
        this.silence = Math.max(this.silence, at - this.last);
        this.last = at;
      });
      this.socket.emit('message', {
        component: 'pad',
        type: 'CLIENT_READY',
        padId: this.pad,
        userInfo: { colorId: null, name: this.name },
      });
    });
    this.socket.on('connect_error', (error) => this.leaves(error.message));
    this.socket.on('disconnect', (why, more) => this.leaves(`${why} ${more?.description?.message ?? ''}`.trim()));
    this.socket.on('message', (it) => this.hears(it));
    const since = now();
    while (!this.there || this.socket.io.engine.transport.name !== 'websocket') {
      if (this.there === false) throw new Error(this.why);
      if (now() - since > 30_000) throw new Error(`${this.name} did not get in within 30 s`);
      await sleep(20);
    }
  }
  leaves(why) {
    if (this.leaving || this.there === false) return;
    this.there = false;
    this.why = `${this.name}: ${why}`;
    gone.push(this.why);
  }
  hears(it) {
    if (it.type === 'CLIENT_VARS') {
      const { initialAttributedText, apool, rev } = it.data.collab_client_vars;
      this.author = it.data.userId;
      this.tracker.setBaseAttributedText(initialAttributedText, apool);
      Object.assign(this, { rev, there: true, last: now() });
    } else if (it.type === 'COLLABROOM' && it.data.type === 'NEW_CHANGES') {
      const { newRev, changeset, author = '', apool } = it.data;
      if (newRev !== this.rev + 1) bad.push(`${this.name} has revision ${this.rev}, and was sent ${newRev}`);
      this.rev = newRev;
      this.tracker.applyChangesToBase(changeset, author, apool);
    } else if (it.type === 'COLLABROOM' && it.data.type === 'ACCEPT_COMMIT') {
      if (it.data.newRev !== this.rev + 1)
        bad.push(`${this.name} has revision ${this.rev}, and its change became ${it.data.newRev}`);
      this.rev = it.data.newRev;
      this.tracker.applyPreparedChangesetToBase();
      this.wait = Math.max(this.wait, now() - this.sent);
      this.committing = false;
      this.confirmed++;
    } else if (it.disconnect || it.accessStatus) bad.push(`${this.name} was told ${JSON.stringify(it).slice(0, 200)}`);
  }
  change(at, removed, added) {
    const how = makeSplice(this.text.text, at, removed, added, [['author', this.author]], this.pool);
    this.text = applyToAText(how, this.text, this.pool);
    this.tracker.composeUserChangeset(how);
  }
  /** Types a word at the beginning of a random word, or removes one of its own. */
  types() {
    const { text } = this.text;
    if (++this.typed % 5 === 0) {
      const there = [...this.words].filter(([, it]) => it).map(([word]) => word),
        word = there[Math.floor(Math.random() * there.length)],
        at = text.indexOf(word);
      if (at < 0) bad.push(`${this.name} does not find its own ${word}`);
      else this.change(at, word.length, '');
      this.words.set(word, false);
      return;
    }
    const places = [0, ...text.matchAll(/ (?=[^\n])/g).map((it) => it.index + 1)],
      word = `${this.name}:${this.typed} `;
    this.change(places[Math.floor(Math.random() * places.length)], 0, word);
    this.words.set(word, true);
  }
  sends() {
    if (this.committing || now() - this.sent < COMMIT) return;
    window.pad.myUserInfo.userId = this.author;
    const { changeset, apool } = this.tracker.prepareUserChangeset();
    if (!changeset) return;
    Object.assign(this, { committing: true, sent: now() });
    this.socket.emit('message', {
      type: 'COLLABROOM',
      component: 'pad',
      data: { type: 'USER_CHANGES', baseRev: this.rev, changeset, apool },
    });
  }
  /** Lives until it is cut off: types, and sends what it typed. */
  async lives() {
    let next = now() + Math.random() * Number(every);
    while (this.there) {
      await sleep(20);
      if (!this.there) return;
      if (typing && now() >= next) {
        this.types();
        next = now() + Number(every) * (0.5 + Math.random());
      }
      this.sends();
    }
  }
  quits() {
    this.leaving = true;
    this.socket.disconnect();
  }
}

/** Enters one person in each of the pads, a few at a time. `refused` is told of those who do not get in. */
async function enter(nth, reads, refused = (_, error) => Promise.reject(error)) {
  const all = names.map((pad) => new Person(pad, nth, reads));
  for (let from = 0; from < all.length; from += 8)
    await Promise.all(all.slice(from, from + 8).map((it) => it.enter().catch((error) => refused(it, error))));
  return all;
}
const count = (text, word) => text.split(word).length - 1;

async function check() {
  typing = false;
  const since = now(),
    here = () => people.filter((it) => it.there),
    busy = () => here().filter((it) => it.committing || it.tracker.hasUncommittedChanges());
  while (busy().length && now() - since < 30_000) await sleep(50);
  const unconfirmed = busy().map((it) => it.name);
  await sleep(500);
  const exported = [exports++, exports++].map((nth) => names[nth % names.length]),
    unread = [],
    readers = await enter('reader', true, (it, error) => {
      unread.push(error.message);
      // What the first person sees is compared with the others instead.
      it.shut = people.find((one) => one.pad === it.pad && one.there);
    }),
    result = { typed: 0, removed: 0, missing: [], twice: [], back: [], strange: [], differ: [], unconfirmed, unread };
  for (const reader of readers) {
    const of = people.filter((it) => it.pad === reader.pad),
      { text } = (reader.shut ?? reader).text,
      { rev } = reader.shut ?? reader;
    for (const it of of)
      for (const [word, there] of it.words) {
        const seen = count(text, word);
        result[there ? 'typed' : 'removed']++;
        // A person that was cut off does not know whether its last change arrived.
        if (seen > 1) result.twice.push(word.trim());
        else if (there && !seen && it.there) result.missing.push(word.trim());
        else if (!there && seen && it.there) result.back.push(word.trim());
      }
    for (const [word] of text.matchAll(/pad\d+:\w+:\d+ /g))
      if (!of.some((it) => it.words.has(word))) result.strange.push(`${word}in ${reader.pad}`);
    for (const it of of)
      if (it.there && (it.text.text !== text || it.rev !== rev))
        result.differ.push(`${it.name} at revision ${it.rev}, the reader at ${rev}`);
    if (exported.includes(reader.pad)) {
      const { status, text: file } = await fetched(`/p/${reader.pad}/export/txt`);
      if (status !== 200) result.differ.push(`no export of ${reader.pad}: ${status}`);
      else if (file.trimEnd() !== text.trimEnd()) result.differ.push(`the export of ${reader.pad}`);
    }
    if (!reader.shut) reader.quits();
  }
  result.took = Math.round(now() - since);
  for (const it of ['missing', 'twice', 'back', 'strange', 'differ', 'unconfirmed', 'unread'])
    result[it] = { many: result[it].length, first: result[it].slice(0, 5) };
  typing = true;
  return result;
}

const orders = {
  '/join': async () => {
    const all = await enter(people.length / names.length, false);
    people.push(...all);
    all.forEach((it) => it.lives());
    return { people: people.filter((it) => it.there).length };
  },
  '/ports': () =>
    Object.fromEntries(
      names.map((pad) => [
        pad,
        people
          .filter((it) => it.there && it.pad === pad)
          .map((it) => it.socket.io.engine.transport.ws._socket.localPort),
      ]),
    ),
  '/check': check,
  '/end': () => {
    setTimeout(() => process.exit(), 100);
    return {};
  },
};
for (let nth = 0; nth < Number(many); nth++) people.push(...(await enter(nth, false)));
people.forEach((it) => it.lives());
createServer(async (request, answer) => {
  const did = await Promise.resolve(orders[request.url]?.() ?? { error: 'no such order' }).catch((error) => ({
    error: String(error.message ?? error),
  }));
  answer.end(JSON.stringify(did));
}).listen(8080, '127.0.0.1');

let second = 0;
setInterval(() => {
  const most = (what) => {
    const longest = Math.max(0, ...people.filter((it) => it.there).map((it) => it[what]));
    for (const it of people) it[what] = 0;
    return Math.round(longest);
  };
  for (const it of people) if (it.there) it.silence = Math.max(it.silence, now() - it.last);
  const confirmed = people.reduce((sum, it) => sum + it.confirmed, 0);
  for (const it of people) it.confirmed = 0;
  console.log(
    JSON.stringify({
      second: ++second,
      at: Date.now(),
      there: people.filter((it) => it.there).length,
      gone: gone.length,
      why: gone.slice(0, 5),
      bad: bad.length,
      what: bad.slice(0, 5),
      confirmed,
      silence: most('silence'),
      wait: most('wait'),
    }),
  );
}, 1000);
