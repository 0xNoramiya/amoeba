// SPDX-License-Identifier: Apache-2.0
// Connects the game to the server. What the machine sends goes to the game through receiveFrame(), and what the visitor
// does comes back through sendAction(). interface.d.ts describes both.
//
// Everything in a frame was sent by the machine or measured by this page on its own connection. When no messages
// arrive, nothing moves.
import { mountAmoeba } from './game.js';

const LETTERS = 'ABCDEFGH',
  R = 1000,
  DAY = 86400000;
const clock = () => performance.timeOrigin + performance.now();
const clamp = (it, low, high) => Math.min(high, Math.max(low, it));
const mix = (a, b, at) => a + (b - a) * at;

/* The connection */

// `opened` counts all connections this page has had, `missing` the message numbers that never arrived on any of them.
const me = { ws: null, isOpen: false, opened: 0, dropped: 0, missing: 0, odd: 0, heard: 0, sent: 0, taken: 0 };
let id = null, // the visitor's id in the machine. It is copied with the machine's memory, so it stays the same
  letter = null,
  line = null, // the connection as the page shows it
  gaps = [], // pauses between messages of the last 15 s
  names = new Map(),
  dish = { machines: [], busy: null, cuts: [] },
  seen = new Set(), // the cuts that the server has already reported
  asked = null,
  warned = null,
  outcome = null,
  moment = null, // the division just shown, as long as its longest pause may still come
  done = null, // the cut that is over for this page, though the machine still reports it
  history = [],
  way = [],
  over = null, // why the visitor is in no machine
  phase = 'waking',
  phaseAt = clock();

const touched = () => {
  phaseAt = clock();
};

function dial() {
  const ws = new WebSocket((location.protocol === 'https:' ? 'wss://' : 'ws://') + location.host + '/play');
  ws.binaryType = 'arraybuffer';
  me.ws = ws;
  ws.onopen = () => {
    if (ws !== me.ws) return;
    me.isOpen = true;
    me.opened++;
    me.heard = me.sent = me.taken = me.odd = 0;
    line = {
      openedAt: clock(),
      opens: me.opened,
      missing: me.missing,
      latest: [],
      usualMs: null,
      lastGap: null,
      burst: null,
    };
  };
  ws.onmessage = ({ data }) => {
    if (ws === me.ws) hear(data);
  };
  ws.onclose = ({ code, reason }) => {
    if (ws === me.ws) hungUp(code, reason);
  };
}

function hear(data) {
  const at = clock();
  let news = null,
    number,
    from;
  if (typeof data === 'string') {
    news = JSON.parse(data);
    number = news.n;
    from = LETTERS[news.m];
  } else {
    data = new DataView(data);
    number = data.getUint32(4, true);
    from = LETTERS[data.getUint8(1)];
  }
  if (number !== me.heard + 1) me.missing += Math.abs(number - me.heard - 1);
  me.heard = number;
  line.missing = me.missing;
  const last = line.latest.at(-1),
    message = { machine: from, number, at };
  line.latest.push(message);
  if (line.latest.length > 300) line.latest.shift();
  if (last) {
    gaps.push({ at, gap: at - last.at, cut: isCutting(at) });
    while (at - gaps[0].at > 15000) gaps.shift();
    if (number < 12 || number % 10 === 0) line.usualMs = average(gaps.filter((it) => !it.cut));
  }
  if (from !== letter) enters(from, message, at);
  else if (last && moment) later(last, message);
  if (news) told(news, message);
  else look(data, at);
  if (line.burst && !line.burst.took) {
    const { first, sent, odd } = line.burst;
    line.burst.heard = clamp(me.taken - first, 0, sent);
    line.burst.odd = me.odd - odd;
    if (line.burst.heard === sent) line.burst.took = at - line.burst.at;
  }
  // Shown at once and not with the next animation frame, so that the page changes with the message that causes it.
  show();
}

const average = (all) => (all.length ? all.reduce((sum, it) => sum + it.gap, 0) / all.length : null);
/** The length in ms below which 95% of the pauses on this connection are, without those during cuts. */
function usual() {
  const all = gaps
    .filter((it) => !it.cut)
    .map((it) => it.gap)
    .sort((a, b) => a - b);
  return all.length > 10 ? all[Math.floor(all.length * 0.95)] : 100;
}

/** The longest pause that ended in the last `within` milliseconds, and the messages before and after it. */
function longest(within, at) {
  const { latest } = line;
  let best = null;
  for (let i = latest.length - 1; i > 0 && latest[i].at > at - within; i--) {
    const pause = latest[i].at - latest[i - 1].at;
    if (!best || pause > best.pause) best = { before: latest[i - 1], after: latest[i], pause };
  }
  return best;
}
/** Describes the way from one message to another: the longest pause between them, and how many numbers are missing. */
function edge(before, after, pauseMs) {
  const between = line.latest.filter((it) => it.number > before.number && it.number <= after.number).length;
  return { before, after, pauseMs, opens: line.opens, missing: after.number - before.number - between };
}
/** A longer pause that begins within a second after the division still belongs to it. */
function later(last, message) {
  if (last.at > moment.at + 1000) {
    moment = null;
    return;
  }
  const pause = message.at - last.at;
  if (pause <= moment.edge.pauseMs) return;
  Object.assign(moment.edge, edge(moment.edge.before, message, pause));
  touched();
}

const nameOf = (who) =>
  who === undefined || who === null ? 'Someone' : who === id ? 'You' : names.get(who)?.name || 'Someone';

function changed(moved, from, to, at, before, after, pause, gone) {
  const it = {
    from,
    to,
    by: nameOf(asked?.by),
    at,
    moved,
    lost: null, // until the server has counted
    refused: false,
    other: others(gone),
    edge: edge(before, after, pause),
  };
  outcome = it;
  history.unshift(it);
  line.lastGap = it.edge;
  moment = { at, edge: it.edge };
  done = dish.busy;
  asked = null;
  lates = [];
  shift = null;
  touched();
}

/** Handles the first message of another machine. Without a new connection, only a division can cause it. */
function enters(to, message, at) {
  const from = letter;
  letter = to;
  if (from === null || way.at(-1)?.opened !== me.opened) {
    way.push({ letter: to, opened: me.opened });
    return;
  }
  way.push({ letter: to, opened: me.opened });
  // The pause isn't always right before this message. What the machine had written when it was copied is sent by the
  // copy first, still with the old letter. So the longest recent pause is taken.
  const { before, pause } = longest(1500, at);
  changed(true, from, to, at, before, message, pause, []);
}

/** The players in the other half, at their last known positions. */
function others(gone) {
  const them = shots.at(-1)?.them;
  return them ? gone.filter((one) => them.has(one)).map((one) => player(one, them.get(one))) : [];
}

function told(it, message) {
  for (const [who, name, person] of it.who ?? []) names.set(who, { name: person ? name : 'Bot ' + ++bots, person });
  if (it.you) {
    id = it.you;
    for (const cut of it.dish.cuts) seen.add(cut.at);
  }
  if (it.asked) asked = { by: it.asked, at: message.at };
  if (it.idle) warned = { until: message.at + it.idle * 1000 };
  if (it.parted) {
    if (outcome?.moved && message.at - outcome.at < 5000) outcome.other = others(it.parted);
    else {
      const { before, after, pause } = longest(4000, message.at);
      changed(false, letter, LETTERS[dish.busy?.next] ?? null, message.at, before, after, pause, it.parted);
    }
    const gone = new Set(it.parted);
    for (const shot of shots) shot.them = new Map([...shot.them].filter(([who]) => !gone.has(who)));
  }
  if (it.dish) {
    dish = it.dish;
    if (!dish.busy) done = null;
    for (const cut of dish.cuts) if (!seen.has(cut.at)) counted(cut);
    seen = new Set(dish.cuts.map((cut) => cut.at));
  }
}

/** Handles the server's report on a finished cut. */
function counted(cut) {
  const from = LETTERS[cut.from],
    to = LETTERS[cut.to] ?? null;
  if (cut.ok) {
    const it = history.find((one) => one.lost === null && one.from === from && (one.to === to || !one.to));
    if (!it) return;
    Object.assign(it, { to, lost: cut.lost, gate: cut.gate });
    if (it === outcome) touched();
  } else if (from === letter && cut.kind !== 'died') {
    outcome = {
      from,
      to,
      by: nameOf(asked?.by),
      at: clock(),
      moved: false,
      lost: 0,
      refused: true,
      other: [],
      edge: null,
      kind: cut.kind,
      why: cut.why,
    };
    history.unshift(outcome);
    asked = null;
    touched();
  }
}

function hungUp(code, reason) {
  // The connection was never established. There may be no machine any more, so the page asks for one again.
  if (code < 4000 && !me.isOpen) {
    leave();
    setTimeout(arrive, 700, true);
    return;
  }
  const kind =
    { 4001: 'held', 4002: 'idle', 4003: 'ended', 4005: 'full', 4006: 'crowded' }[code] ??
    (navigator.onLine === false ? 'network' : 'broke');
  if (code < 4000) me.dropped++;
  leave();
  end(kind, kind === 'ended' || kind === 'held' ? reason.replaceAll("'", '’') : null);
  // If the connection broke, the page reconnects by itself. If the server closed it for a reason, the visitor has to
  // press a button first: a page left open somewhere must not keep the server awake.
  const mine = over;
  const again = () => {
    if (over === mine) arrive();
  };
  if (kind === 'broke') setTimeout(again, 4000);
  if (kind === 'network') addEventListener('online', () => setTimeout(again, 700), { once: true });
  if (kind === 'ended') for (const after of [3000, 8000]) setTimeout(() => over === mine && hours(), after);
}
/** Closes the connection, and forgets everything that does not hold for the next one. */
function leave() {
  me.ws?.close();
  me.ws = null;
  me.isOpen = false;
  // The messages received on it stay visible, but its last cut must not look like one of the next connection.
  if (line) line.lastGap = null;
  letter = asked = warned = outcome = moment = done = null;
  dish = { machines: [], busy: null, cuts: [] };
  shots = [];
  lates = [];
  gaps = [];
  shift = null;
}
function end(kind, reason = null, opens = null) {
  over = { kind, reason, opens };
  touched();
}
/** After the server has closed the connection: asks whether the site is closed for today, and when it opens again. */
async function hours() {
  try {
    const it = await (await fetch('/now', { cache: 'no-store' })).json();
    if (it.phase === 'closed' && over?.kind === 'ended') shut(it);
  } catch {
    /* Without an answer the page goes on showing the reason that the server gave. */
  }
}
const shut = (it) =>
  it.closed === 'money' ? end('money') : end('closed', null, it.opens ?? Math.floor(clock() / DAY + 1) * DAY);

function say(bytes) {
  if (me.ws?.readyState !== 1) return;
  new DataView(bytes.buffer).setUint32(1, ++me.sent, true);
  me.ws.send(bytes);
  warned = null;
}
let wanted = null,
  aimed = null;
/** Sets where the visitor wants to go. At most sixteen targets a second are sent, but the latest one is never skipped,
 * unless it is almost the same as the one before. */
function aim(x, y) {
  const far = Math.max(1, Math.hypot(x, y));
  wanted = [(x / far) * R, (y / far) * R];
  steer();
}
function steer() {
  if (!wanted) return;
  const at = clock(),
    [x, y] = wanted;
  if (aimed && at - aimed.at < 60) return;
  wanted = null;
  if (aimed && aimed.opened === me.opened && Math.hypot(x - aimed.x, y - aimed.y) < 12) return;
  aimed = { x, y, at, opened: me.opened };
  const bytes = new Uint8Array(9),
    it = new DataView(bytes.buffer);
  bytes[0] = 1;
  it.setInt16(5, x, true);
  it.setInt16(7, y, true);
  say(bytes);
}
/** The keys were released: the player stops a little further on, at most 130 from the last known position. */
function halt() {
  const self = shots.at(-1)?.them.get(id);
  if (!self || !aimed) return;
  const [dx, dy] = [aimed.x - self.x, aimed.y - self.y],
    far = Math.hypot(dx, dy) || 1,
    rest = Math.min(far, 130);
  aim((self.x + (dx / far) * rest) / R, (self.y + (dy / far) * rest) / R);
}
const CUT = 2,
  HERE = 3;
const short = (kind) => {
  const bytes = new Uint8Array(5);
  bytes[0] = kind;
  say(bytes);
};

/* Arriving */

// How long the server took for its first answer, which is the page itself. If it was asleep, this is the time it took
// to wake up.
const nav = performance.getEntriesByType('navigation')[0];
let state = null,
  arrived = performance.timeOrigin,
  began = null,
  first = null,
  tries = 0,
  calls = 0,
  woke = nav ? nav.responseStart - nav.requestStart : 0;

async function arrive(goesOn = false) {
  const mine = ++calls;
  if (calls > 1 && !goesOn) arrived = clock();
  over = null;
  state = null;
  first = null;
  began = null;
  tries = 0;
  touched();
  for (let wait = 350; ; wait = Math.min(wait * 1.15, 2500)) {
    if (document.hidden) await new Promise((go) => document.addEventListener('visibilitychange', go, { once: true }));
    if (mine !== calls) return;
    try {
      const asks = clock(),
        answer = await fetch('/come', { method: 'POST', cache: 'no-store' });
      if (!answer.ok) throw new Error(String(answer.status));
      const it = await answer.json();
      if (mine !== calls) return;
      if (!state && mine > 1) woke = clock() - asks;
      state = it;
      tries = 0;
      if (it.phase === 'open') {
        began = clock();
        return dial();
      }
      if (it.phase === 'closed') return shut(it);
    } catch {
      if (mine !== calls) return;
      tries++;
    }
    if (clock() - arrived > 150000) return end('late');
    await new Promise((go) => setTimeout(go, wait));
  }
}
const steps = {
  awake: 'Keeping the server awake',
  disk: 'Making a disk',
  machine: 'Starting machine A',
  program: 'Starting the game',
  open: 'Opening the door',
};
/** The steps of the start so far, and how long each took according to the server. */
function startup() {
  const slept = state?.slept,
    note = slept ? 'The server was asleep.' : null;
  const all = slept ? [{ label: 'Waking the server', took: woke, note }] : [];
  for (const it of state?.steps ?? []) all.push({ label: steps[it.what] ?? 'Working', took: it.took, note });
  if (tries > 2) all.push({ label: 'No answer yet', note: 'We keep trying.', bad: true });
  else if (state?.phase === 'broken')
    all.push({ label: 'Cleaning up', note: 'The machine failed. Everyone in it was cut off.', bad: true });
  else if (state?.phase === 'closing') all.push({ label: 'Cleaning up' });
  else if (began) all.push({ label: 'Connecting', took: first && first - began });
  else if (!all.length) all.push({ label: 'Calling the server' });
  if (first) all.push({ label: 'Ready', at: first });
  all[0].at = arrived;
  return all;
}

/* The world as the machine sends it */

let shots = [], // the world as of each of the last messages
  lates = [],
  shift = null,
  bots = 0,
  shown = []; // the players in the last frame
function look(data, at) {
  const flags = data.getUint8(2),
    ticks = data.getUint32(12, true),
    [count, crumbs] = [data.getUint16(20, true), data.getUint16(22, true)];
  me.odd = data.getUint8(3);
  me.taken = data.getUint32(8, true);
  if (!(flags & 2) && asked && at - asked.at > 1500 && !dish.busy) asked = null;
  const them = new Map(),
    stars = [];
  let offset = 24;
  for (let i = 0; i < count; i++, offset += 10) {
    const eaten = data.getUint16(offset + 8, true);
    them.set(data.getUint32(offset, true), {
      x: data.getInt16(offset + 4, true),
      y: data.getInt16(offset + 6, true),
      eaten: eaten & 0x7fff,
      person: eaten >> 15 === 1,
    });
  }
  for (let i = 0; i < crumbs; i++, offset += 4) {
    const [x, y] = [data.getInt16(offset, true), data.getInt16(offset + 2, true)];
    stars.push({ id: x + ',' + y, x: x / R, y: y / R });
  }
  shots.push({
    time: ticks * 50,
    them,
    stars,
    fed: data.getUint16(16, true),
    need: data.getUint16(18, true),
    full: !!(flags & 1),
    machine: letter,
  });
  if (shots.length > 60) shots.shift();
  lates.push({ at, late: at - ticks * 50 });
  while (at - lates[0].at > 4000) lates.shift();
  first ??= at;
}
const player = (who, it) => ({
  id: who,
  name: nameOf(who),
  bot: !it.person,
  variant: who === id ? 0 : it.person ? 1 + (who % 5) : who % 5,
  x: it.x / R,
  y: it.y / R,
  eaten: it.eaten,
});

/** The world a moment ago, interpolated between two messages. When no messages arrive all players stand still, because
 * their positions are not known then. */
function world(at) {
  const last = shots.at(-1),
    all = lates.map((it) => it.late).sort((a, b) => a - b);
  const best = all[0] ?? 0,
    slack = clamp((all[Math.floor(all.length * 0.9)] ?? 0) - best + 55, 60, 420);
  // The delay behind the present changes slowly, so that players don't jump when the network's delay changes.
  shift = shift === null || Math.abs(best + slack - shift) > 700 ? best + slack : shift + (best + slack - shift) * 0.05;
  const time = at - shift;
  let i = shots.length - 1;
  while (i > 0 && shots[i].time > time) i--;
  const one = all.length ? shots[i] : last,
    other = shots[shots.indexOf(one) + 1] ?? one,
    part = other === one ? 0 : clamp((time - one.time) / (other.time - one.time), 0, 1);
  shown = [...other.them].map(([who, to]) => {
    const from = one.them.get(who) ?? to;
    return player(who, { ...from, x: mix(from.x, to.x, part), y: mix(from.y, to.y, part) });
  });
  return { machine: letter, you: id, capacity: one.need, eaten: one.fed, players: shown, stars: one.stars };
}

const isSame = (a, b) => a && b && a.from === b.from && a.next === b.next;
const isMine = () => dish.busy && LETTERS[dish.busy.from] === letter && !isSame(dish.busy, done);
/** Whether this machine is being cut, or a cut was asked for that does not have to wait. */
const isCutting = (at) => !!(isMine() || (asked && !waiting(at)));
function waiting(at) {
  if (!asked || isMine()) return null;
  if (dish.busy && !isSame(dish.busy, done)) return { for: 'turn', machine: LETTERS[dish.busy.from] };
  return dish.machines.length >= 8 && at - asked.at > 1500 ? { for: 'room', machine: null } : null;
}

let resumed = 0,
  silence = null; // how long it is or was, and whether messages arrive again
function phaseOf(at) {
  if (over) return over.kind;
  if (!line || !shots.length) return 'waking';
  const silent = at - line.latest.at(-1).at,
    cutting = isCutting(at);
  // Far away from the server, messages arrive in bunches, one round trip apart. That does not count as silence.
  if (silent > (cutting ? Math.max(220, 1.3 * usual()) : Math.max(1600, 4 * usual()))) {
    resumed = 0;
    silence = { ms: silent, over: false };
    return 'silence';
  }
  // The first messages after a silence can still be the old machine's. So the silence isn't over before the new machine
  // has sent something. If that doesn't happen within 600 ms, it was only a pause in the network.
  if (phase === 'silence' && cutting) {
    if (!resumed) {
      resumed = at;
      silence = { ms: longest(1500, at).pause, over: true };
    }
    if (at - resumed < 600) return 'silence';
  }
  silence = null;
  return cutting ? 'copying' : 'playing';
}

let last = null;
/** Everything the page shows at this moment. It reads the clock only once, or its parts could contradict each other. */
function frame() {
  const now = clock(),
    is = phaseOf(now),
    cutting = isCutting(now);
  if (is !== phase) {
    phase = is;
    touched();
  }
  if (outcome && !outcome.lost && now - outcome.at > 7900) outcome = null;
  if (outcome && cutting) outcome = null;
  const inside = phase === 'playing' || phase === 'copying' || phase === 'silence';
  if (inside) last = world(now);
  const since = asked?.at ?? cutAt;
  const cut =
    inside && cutting
      ? {
          from: letter,
          to: isMine() ? LETTERS[dish.busy.next] : null,
          by: nameOf(asked?.by),
          at: since,
          slow: now - since > 7000,
        }
      : null;
  if (!cutting) cutAt = now;
  if (cut?.to !== copying) {
    copying = cut?.to;
    touched();
  }
  if (dish.closes !== closes) {
    closes = dish.closes;
    touched();
  }
  return {
    now,
    phaseAt,
    phase,
    silence,
    reason: over?.reason ?? null,
    startup: startup(),
    again: calls > 1,
    availableAt: over?.opens ?? null,
    world: inside ? last : null,
    machines: machines(),
    connection: line,
    cut,
    waiting: waiting(now),
    outcome,
    history,
    idleUntil: warned?.until ?? null,
    closes: closes ?? null,
    stats: {
      splits: dish.sums?.cuts ?? 0,
      refused: dish.sums?.refused ?? 0,
      lost: dish.sums?.lost ?? 0,
      since: dish.sums?.since ?? '',
    },
  };
}
let cutAt = 0,
  copying,
  closes = null;
/** The machines as the server last reported them. That report comes a moment after the first message of a new machine,
 * so the visitor's own machine is added if it is missing. */
function machines() {
  const all = dish.machines.map((it) => ({
    id: LETTERS[it.letter],
    parent: LETTERS[it.from] ?? null,
    bornAt: it.born,
    humans: it.people,
    bots: it.programs,
    closing: it.leaving,
  }));
  if (letter && !all.some((it) => it.id === letter))
    all.push({
      id: letter,
      parent: outcome?.from ?? null,
      bornAt: outcome?.at ?? clock(),
      humans: 0,
      bots: 0,
      closing: false,
    });
  const here = all.find((it) => it.id === letter);
  if (here && last) {
    here.bots = last.players.filter((it) => it.bot).length;
    here.humans = last.players.length - here.bots;
  }
  return all;
}

/* The front end */

const receiveFrame = mountAmoeba(sendAction);
function show() {
  receiveFrame(frame());
}
export function sendAction(action) {
  if (action.type === 'swim') return aim(action.x, action.y);
  if (action.type === 'halt') return halt();
  if (action.type === 'split') short(CUT);
  if (action.type === 'dismiss') {
    outcome = null;
    touched();
  }
  if (action.type === 'reconnect') {
    leave();
    arrive();
  }
  if (action.type === 'burst' && me.ws && !(line.burst && !line.burst.took)) {
    line.burst = { at: clock(), sent: 2000, first: me.sent, heard: 0, odd: me.odd, took: null };
    for (let i = 0; i < 2000; i++) short(HERE);
  }
  show();
}
// A visitor who only reads or scrolls is still there too. Once they have been asked, any input keeps their place.
for (const what of ['pointerdown', 'pointermove', 'keydown', 'wheel'])
  addEventListener(what, () => warned && short(HERE), { capture: true, passive: true });

let drawn = 0;
function draw() {
  // Requested first, so that an error in one frame does not stop all later ones.
  requestAnimationFrame(draw);
  steer();
  show();
  drawn++;
}
// Reconnects after 60 s without a message: a phone that has changed its network may never learn that the old connection
// is dead. This is a timer, so that it also runs while the page isn't drawn.
setInterval(() => {
  if (me.ws && line?.latest.length && !document.hidden && clock() - line.latest.at(-1).at > 60000)
    sendAction({ type: 'reconnect' });
}, 1000);
// For try.mjs, which reads the state of the page here.
globalThis.amoeba = {
  me,
  way,
  history,
  usual,
  cut: () => short(CUT),
  sendAction,
  frame,
  get newest() {
    return shots.at(-1);
  },
  get dish() {
    return dish;
  },
  get asked() {
    return asked;
  },
  get drawn() {
    return drawn;
  },
};
arrive();
requestAnimationFrame(draw);
