// SPDX-License-Identifier: Apache-2.0
// The program in the machine that visitors play in and divide. It is one process that keeps everything in memory. When
// its machine is divided there are two copies of it, and each goes on with half of the callers.
//
//   node cell.mjs [PORT [KEEPER [SWIM REACH]]]     visitors connect to PORT, and the keeper, on the server, to KEEPER
//
// It serves the page, and a WebSocket at /play. A visitor can send three things: where they want to swim, that they
// want to cut the machine, and that they are still there. The keeper asks each machine for its state a few times a
// second. Of what visitors send, it learns only the number of the one who wants to cut. This program opens no
// connections itself.
import { createHash } from 'node:crypto';
import { readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { serve, strict } from './web.mjs';
import { accept, Caller } from './socket.mjs';
import { TICKS, whoLeaves, World } from './world.mjs';

const PORT = Number(process.argv[2] ?? 7000),
  KEEPER = Number(process.argv[3] ?? 7300);
// Milliseconds. After ASKED without a message a visitor is asked whether they are still there, after SOONER if somebody
// is waiting for a machine. WARNED later they are disconnected.
const ASKED = Number(process.env.ASKED ?? 180_000),
  SOONER = ASKED / 2,
  WARNED = 60_000;
// The keeper counts the visitors of all machines, but only a few times a second. These limits apply in between.
const MOST = 120,
  MOST_FROM_ONE = 24,
  TOO_MANY = 'There are as many visitors from your address as there may be at once.';
const page = readFileSync(new URL('index.html', import.meta.url), 'utf8');
const world = new World(...process.argv.slice(4, 6).map(Number)),
  callers = new Set(),
  left = [];
/** The keeper's last message: all machines, and the cut in progress. `letter` is this machine's. */
let dish = { machines: [], busy: null, cuts: [] },
  letter = 0,
  wish = null,
  prepared = false,
  going = false,
  settled = 0,
  ticks = 0,
  generation = 0;

/** A file that Amoeba writes for the program. `read` returns its content if it is new, and null otherwise. */
class Word {
  constructor(path) {
    this.path = path;
  }
  read() {
    const file = statSync(this.path, { throwIfNoEntry: false }),
      which = file && `${file.ino} ${file.mtimeMs}`;
    if (!which || which === this.which) return null;
    this.which = which;
    return JSON.parse(readFileSync(this.path));
  }
}
const born = new Word(process.env.AMOEBA_BORN ?? '/run/amoeba/born'),
  moved = new Word(process.env.AMOEBA_MOVED ?? '/run/amoeba/moved');

function listenToAmoeba() {
  // From here on this program runs in a daughter. The keeper announced the daughter's letter before the division.
  // Amoeba writes this file twice, the second time with more addresses. That is not a second birth.
  const birth = born.read();
  if (birth && birth.generation !== generation) {
    generation = birth.generation;
    if (dish.busy) {
      letter = dish.busy.next;
      world.stir(1 + 7 * letter);
      began();
    }
  }
  const word = moved.read();
  if (!word) return;
  // These callers go on in the other half. Their connections here are copies that end in a moment.
  const others = new Set(word.callers),
    gone = [...callers].filter((it) => others.has(it.caller.name));
  for (const it of gone) {
    callers.delete(it);
    it.caller.over = true;
    world.leave(it.body);
  }
  world.cut();
  if (letter === dish.busy?.from) began();
  tell({ parted: gone.map((it) => it.body.id) });
  settled++;
}
function began() {
  wish = null;
  prepared = false;
}

/** Every text message also contains the letter of the machine that sends it, like the binary ones. */
const say = (one, it) => one.caller.text({ ...it, m: letter }),
  tell = (it) => {
    for (const one of callers) say(one, it);
  };
const who = (bodies) => ({ who: bodies.map(({ id, name, person }) => [id, name, person ? 1 : 0]) });
const from = (address) => createHash('sha256').update(`${dish.salt} ${address}`).digest('hex').slice(0, 12);

function come(request, socket) {
  const { origin, host } = request.headers,
    url = new URL(request.url, 'http://here'),
    no = (status) => socket.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
  socket.on('error', () => {});
  if (url.pathname !== '/play') return no('404 Not Found');
  // Pages of other sites must not use up the places here.
  if (origin && origin.replace(/^https?:\/\//, '') !== host) return no('403 Forbidden');
  if (!accept(request, socket)) return no('400 Bad Request');
  const person = url.searchParams.get('as') !== 'program',
    address = from(request.headers['x-real-ip'] ?? socket.remoteAddress);
  const it = { person, from: address, since: Date.now(), heard: performance.now() };
  it.caller = new Caller(
    socket,
    (payload) => hear(it, payload),
    (how) => gone(it, how),
  );
  const same = [...callers].filter((one) => one.person && one.from === address).length;
  if (person && (dish.full || callers.size >= MOST))
    return it.caller.close(4005, 'Every place is taken. Try again in a minute.');
  if (person && (dish.many?.includes(address) || same >= MOST_FROM_ONE)) return it.caller.close(4006, TOO_MANY);
  if (dish.closing) return it.caller.close(4003, dish.closing);
  it.body = world.enter(person);
  callers.add(it);
  say(it, {
    you: it.body.id,
    since: it.since,
    ticks: TICKS,
    dish: shown(),
    ...who([...callers].map((one) => one.body)),
  });
  for (const one of callers) if (one !== it) say(one, who([it.body]));
}

function gone(it, how) {
  if (!it.body || !callers.has(it)) return;
  listenToAmoeba();
  if (!callers.delete(it)) return;
  world.leave(it.body);
  left.push({ id: it.body.id, how, at: Date.now() });
  if (wish === it.body.id && !prepared) wish = null;
}

const AIM = 1,
  CUT = 2;
function hear(it, payload) {
  it.heard = performance.now();
  it.asked = null;
  if (!it.body) return;
  if (payload[0] === AIM && payload.length === 9) world.aim(it.body, payload.readInt16LE(5), payload.readInt16LE(7));
  // The first visitor who asks may cut, and only when the machine is full.
  if (payload[0] === CUT && it.person && wish === null && world.full && !going && !dish.busy?.mine) {
    wish = it.body.id;
    tell({ asked: wish });
  }
}

/** Sends the world. All callers get the same bytes except for the message's number and the counts of what they sent. */
function show() {
  const { creatures, crumbs } = world,
    news = Buffer.alloc(24 + 10 * creatures.length + 4 * crumbs.length);
  news.set([1, letter, (world.full ? 1 : 0) | (wish === null ? 0 : 2)]);
  news.writeUInt32LE(ticks, 12);
  [world.fed, world.need, creatures.length, crumbs.length].forEach((it, at) => news.writeUInt16LE(it, 16 + 2 * at));
  let at = 24;
  for (const it of creatures) {
    news.writeUInt32LE(it.id, at);
    news.writeInt16LE(Math.round(it.x), at + 4);
    news.writeInt16LE(Math.round(it.y), at + 6);
    news.writeUInt16LE(Math.min(it.eaten, 32767) | (it.person ? 0x8000 : 0), at + 8);
    at += 10;
  }
  for (const it of crumbs) {
    news.writeInt16LE(Math.round(it.x), at);
    news.writeInt16LE(Math.round(it.y), at + 2);
    at += 4;
  }
  for (const { caller } of callers) {
    if (caller.slow) continue;
    news[3] = Math.min(caller.odd, 255);
    news.writeUInt32LE(caller.heard, 8);
    caller.binary(Buffer.from(news));
  }
}

let due = performance.now();
function tick() {
  listenToAmoeba();
  ticks++;
  world.step();
  show();
  if (ticks % TICKS === 0) look();
  due = Math.max(due + 1000 / TICKS, performance.now());
  setTimeout(tick, due - performance.now());
}

/** Once a second: finds visitors who have sent nothing for long, because they left or forgot the page. They are asked
 * before they are disconnected. This happens sooner when somebody waits for a machine and all are taken. */
function look() {
  const now = performance.now(),
    allowed = dish.short ? SOONER : ASKED;
  for (const it of callers) {
    if (!it.person) continue;
    if (it.asked && now - it.asked > WARNED)
      it.caller.close(
        4002,
        `You did nothing for ${Math.round((now - it.heard) / 60_000)} minutes, so your place is free again.`,
      );
    else if (now - it.heard > allowed && !it.asked) {
      it.asked = now;
      say(it, { idle: WARNED / 1000 });
    }
  }
  while (left.length && Date.now() - left[0].at > 30_000) left.shift();
}

/** The part of `dish` that is sent to visitors. */
const shown = () => {
  const { salt, many, over, dismiss, forget, closing, busy, ...it } = dish;
  return { ...it, busy: busy && { from: busy.from, next: busy.next }, letter };
};
let told = '';

/** Handles a message of the keeper. The answer is all that the keeper learns about this machine. */
function obey(said) {
  letter = said.letter;
  const mine = said.busy?.from === letter;
  dish = { ...said, busy: said.busy && { ...said.busy, mine } };
  if (mine && said.busy.ready && !prepared) {
    prepared = true;
    const it = [...callers].find((one) => one.body.id === said.busy.by),
      names = [...callers].map((one) => one.caller.name);
    const leaves =
      it &&
      whoLeaves(
        names,
        [...callers].filter((one) => !one.person).map((one) => one.caller.name),
        it.caller.name,
      );
    [...callers]
      .find((one) => one.caller.name === leaves)
      ?.caller.close(4004, 'Somebody else has to be the second one.');
  }
  if (!mine && prepared) began();
  // A machine that gets no more newcomers is not cut any more either.
  going = said.machines.some((it) => it.letter === letter && it.leaving);
  if (going) began();
  // The cut was refused, so the visitor may ask again.
  if (said.forget === wish) began();
  if (said.dismiss)
    for (const it of callers)
      if (!it.person || said.dismiss.people) it.caller.close(it.person ? 4001 : 4004, said.dismiss.why);
  // Too many visitors from one address: the last to arrive go first, one at a time, until the limit is met.
  for (const from of said.over ?? [])
    [...callers]
      .filter((it) => it.person && it.from === from)
      .at(-1)
      ?.caller.close(4006, TOO_MANY);
  if (said.closing) for (const it of callers) it.caller.close(4003, said.closing);
  const now = JSON.stringify(shown());
  if (now !== told) {
    told = now;
    tell({ dish: shown() });
  }
  const people = [...callers].filter((it) => it.person),
    many = {};
  for (const it of people) many[it.from] = (many[it.from] ?? 0) + 1;
  return {
    letter,
    settled,
    wish,
    full: world.full,
    people: people.map((it) => it.body.id),
    programs: [...callers].filter((it) => !it.person).map((it) => it.body.id),
    left,
    many,
    waits: [...callers].find((it) => it.body.id === wish)?.from ?? null,
  };
}

const visitors = strict(createServer(serve(page, () => ({ phase: 'open' }))));
visitors.on('upgrade', (request, socket) => {
  try {
    come(request, socket);
  } catch {
    socket.destroy();
  }
});
visitors.listen(PORT, '0.0.0.0', 1024);
createServer((request, response) => {
  let said = '';
  request.on('data', (more) => {
    said += more;
  });
  request.on('end', () => {
    try {
      response.writeHead(200, { Connection: 'close' }).end(JSON.stringify(obey(JSON.parse(said))));
    } catch (error) {
      response.writeHead(500, { Connection: 'close' }).end(String(error));
    }
  });
}).listen(KEEPER, '0.0.0.0', () => console.log('open'));
tick();
