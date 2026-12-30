// SPDX-License-Identifier: Apache-2.0
// Runs the site: creates the first machine when a visitor comes, divides machines when visitors ask for it, removes
// machines without visitors, and lets the server sleep when there are none at all. It is the only part that may give
// orders to Amoeba, virtax and boxd, and it accepts no connections. It asks the machines for their state (cell.mjs),
// and reads the time of one file to see whether a visitor has come while there was no machine (door.mjs).
import { execFile } from 'node:child_process';
import { appendFileSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { PACE, PROGRAMS as USUAL, page } from './page.mjs';
import * as rules from './rules.mjs';

const env = (name, or) => process.env[name] ?? or;
const RUN = env('SITE_RUN', '/run/amoeba-site'),
  STATE = env('SITE_STATE', '/var/lib/amoeba-site'),
  COME = env('SITE_COME', '/run/amoeba-site-door/come');
const IMAGE = 'public.ecr.aws/docker/library/node:24-alpine',
  LIVE = 'amoeba.site=live',
  BASE = 'amoeba.site=base';
const PORT = env('SITE_PORT', '30000'),
  PROGRAMS = Number(env('SITE_PROGRAMS', USUAL)),
  LIMITS = {
    hours: Number(env('SITE_HOURS', '8')),
    floor: Number(env('SITE_FLOOR', '5')),
    whole: rules.wholeDay(env('SITE_WHOLE_DAY', '')),
  };
// Seconds. EMPTY: how long everything stays when there are no visitors. LONELY: how long a half without visitors stays.
// IDLE: how long the server stays awake for a visitor who woke it and never came in.
const EMPTY = Number(env('SITE_EMPTY', '600')),
  LONELY = Number(env('SITE_LONELY', '25')),
  IDLE = Number(env('SITE_IDLE', '75'));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms)),
  clock = () => performance.now();
const stamp = () => new Date().toISOString();
const read = (name, or) => {
  try {
    return JSON.parse(readFileSync(`${STATE}/${name}.json`));
  } catch {
    return or;
  }
};
function write(path, it, mode = 0o644) {
  writeFileSync(`${path}.new`, JSON.stringify(it), { mode });
  renameSync(`${path}.new`, path);
}
/** Logs an event for the operator of the site. The log contains no address of a visitor. */
function log(what, more = {}) {
  const line = JSON.stringify({ at: stamp(), what, ...more });
  console.log(line);
  appendFileSync(`${STATE}/log.jsonl`, line + '\n');
}

function run(program, words, seconds = 30) {
  return new Promise((done, fail) =>
    execFile(program, words, { timeout: seconds * 1000, maxBuffer: 16 << 20 }, (error, out, err) =>
      error
        ? fail(
            new Error(
              `${program} ${words.slice(0, 3).join(' ')}: ${(err || out || error.message).trim().slice(0, 600)}`,
            ),
          )
        : done(out),
    ),
  );
}
const vx = (...words) => run('vx', words, 60);
const vxj = async (kind, verb, ...words) => JSON.parse(await vx(kind, verb, '--json', ...words));
const amoeba = async (seconds, ...words) =>
  Object.values(JSON.parse(await run('sudo', ['amoeba', '--json', ...words], seconds)))[0];
const ids = async (kind, label) => (await vxj(kind, 'list', '--label', label))[`${kind}s`].map((it) => it.id);
const made = async (kind, verb, ...words) => (await vxj(kind, verb, '--label', LIVE, ...words)).id;

/** The current state. `machines` begins with the first machine. */
let short = false,
  machines = [],
  phase = 'empty',
  steps = [],
  busy = null,
  came = 0,
  lastPeople = clock(),
  awakeSince = clock(),
  closing = null,
  forget = null,
  closed = null,
  opens = null;
let sums = read('sums', { since: stamp().slice(0, 10), cuts: 0, refused: 0, lost: 0, visitors: 0 }),
  cuts = [],
  day = read('day', null),
  last = clock(),
  wall = Date.now(),
  used = {},
  balance = null,
  looked = -Infinity;
let woke = 0;
const salt = randomBytes(12).toString('hex');
const met = new Set();
const people = () => machines.reduce((all, it) => all + it.people.length, 0);

function shown() {
  const sizes = machines.map((it) => ({
    letter: it.letter,
    people: it.people.length,
    programs: it.programs.length,
    from: it.from,
    born: it.wall,
    leaving: Boolean(it.leaving),
  }));
  const many = {};
  for (const it of machines)
    for (const [from, count] of Object.entries(it.many)) many[from] = (many[from] ?? 0) + count;
  return {
    machines: sizes,
    busy,
    cuts: cuts.slice(-8),
    sums,
    closes: closes(),
    full: people() >= rules.MOST_PEOPLE,
    short,
    many: Object.keys(many).filter((it) => many[it] >= rules.MOST_FROM_ONE),
    over: Object.keys(many).filter((it) => many[it] > rules.MOST_FROM_ONE),
    salt,
  };
}
/** The time at which today's hours are used up, once that is less than 5 minutes away. */
function closes() {
  const { rest } = rules.limits(LIMITS, Date.now(), day?.awake ?? 0, balance);
  return rest < 300 && phase === 'open' ? Math.round((Date.now() + rest * 1000) / 10_000) * 10_000 : null;
}
/** Writes the state for the door, which shows it to visitors while there is no machine, and for the programs. */
function publish() {
  write(`${RUN}/now.json`, {
    phase: closed ? 'closed' : phase,
    steps,
    closed,
    sums,
    slept: Date.now() - woke < 30_000,
    opens,
  });
  // How many callers would be cut off if this process ended now. The next keeper counts them as lost.
  write(`${RUN}/live.json`, {
    callers: phase === 'open' ? machines.reduce((all, it) => all + it.people.length + it.programs.length, 0) : 0,
  });
  write(`${RUN}/programs.json`, {
    at: phase === 'open' && machines[0] ? machines[0].address : null,
    want: phase === 'open' ? PROGRAMS : 0,
    hold: Boolean(busy),
  });
}

/** Sends a machine what it has to know, and reads its state from the answer. */
function ask(it, more = {}) {
  const body = JSON.stringify({ ...shown(), letter: it.letter, forget, ...more });
  return new Promise((done, fail) => {
    const call = request(
      {
        host: it.link,
        port: 7300,
        method: 'POST',
        agent: false,
        timeout: 1500,
        headers: { 'Content-Length': Buffer.byteLength(body) },
      },
      (answer) => {
        let said = '';
        answer.on('data', (some) => {
          said += some;
          if (said.length > 1 << 18) call.destroy(new Error('too long an answer'));
        });
        answer.on('end', () => {
          try {
            if (answer.statusCode !== 200) throw new Error(said.slice(0, 200));
            Object.assign(it, rules.report(JSON.parse(said)), { seen: clock() });
            done(it);
          } catch (error) {
            fail(error);
          }
        });
      },
    );
    call.on('timeout', () => call.destroy(new Error('no answer')));
    call.on('error', fail);
    call.end(body);
  });
}
const askAll = () =>
  Promise.all(machines.map((it) => ask(it, it.dismiss ? { dismiss: it.dismiss } : {}).catch(() => {})));

const nets = async (id) =>
  Object.fromEntries(
    (await vxj('machine', 'get', id)).shape.devices
      .filter((it) => it.kind === 'net')
      .map((it, at) => [it.name ?? `eth${at}`, it.address]),
  );
const member = (more) => ({
  people: [],
  programs: [],
  left: [],
  many: {},
  waits: null,
  settled: 0,
  wish: null,
  born: clock(),
  wall: Date.now(),
  lonely: null,
  seen: clock(),
  ...more,
});

async function step(what, work) {
  const it = { what, since: Date.now(), took: null };
  steps.push(it);
  publish();
  const started = clock(),
    result = await work();
  it.took = Math.round(clock() - started);
  publish();
  return result;
}

/** The server must not sleep while virtax runs machines: they would not come back afterwards. */
const setSleep = (seconds) => run('boxd', ['machine', 'config', 'set', 'auto-hibernate.timeout', String(seconds)], 30);

async function open() {
  phase = 'making';
  steps = [];
  cuts = [];
  publish();
  const began = clock();
  await step('awake', () => setSleep(0));
  // A copy of a disk is ready at once. The image itself has to be downloaded only once in the site's life.
  const disk = await step('disk', async () => {
    let [base] = await ids('disk', BASE);
    if (!base) {
      base = (await vxj('disk', 'from-image', '--label', BASE, IMAGE)).id;
      await vx('disk', 'wait', base);
    }
    const copy = await made('disk', 'copy', base);
    await vx('disk', 'wait', copy);
    return copy;
  });
  const id = await step('machine', async () => {
    const [one, other] = [await made('network', 'create'), await made('network', 'create')];
    const it = await made(
      'machine',
      'create',
      disk,
      '--name',
      'site',
      '--cpus',
      '1',
      '--memory',
      '256MiB',
      '--net',
      `eth0=${one}`,
      '--net',
      `eth1=${other}`,
      '--service',
      'amoeba',
      '--',
      'sh',
      '-c',
      'while [ ! -e /go ]; do sleep 0.05; done; exec node /cell.mjs "$@"',
      'sh',
      '7000',
      '7300',
      ...PACE,
    );
    await vx('machine', 'wait', it, 'running');
    return it;
  });
  const at = await nets(id),
    it = member({ id, letter: 0, from: null, address: at.eth0, link: at.eth1 });
  await step('program', async () => {
    writeFileSync(`${RUN}/index.html`, page());
    const files = ['cell.mjs', 'world.mjs', 'socket.mjs', 'web.mjs'].map((name) => [
      name,
      fileURLToPath(new URL(name, import.meta.url)),
    ]);
    await Promise.all(
      [...files, ['index.html', `${RUN}/index.html`]].map(([name, from]) =>
        vx('machine', 'fs', 'write', id, `/${name}`, '--input', from, '--mode', '644'),
      ),
    );
    await vx('machine', 'exec', id, '--', 'touch', '/go');
    for (const until = clock() + 15_000; ; await sleep(50))
      try {
        await ask(it);
        break;
      } catch (error) {
        if (clock() > until) throw error;
      }
  });
  await step('open', async () => {
    await amoeba(30, 'adopt', id, '--port', '7000', '--net', 'eth0', '--written-within', '5');
    await vx('port', 'allocate', 'ports', 'tcp', '--port', PORT, '--label', LIVE, '--to', `${id}:eth0:7000`);
  });
  machines = [it];
  used = { 0: Date.now() };
  lastPeople = clock();
  phase = 'open';
  publish();
  log('open', { ms: Math.round(clock() - began), steps: steps.map((one) => [one.what, one.took]) });
}

/** Removes every machine of the site, whether the keeper or the daemon created it, and whatever state it is in. */
async function clean() {
  for (const port of await ids('port', LIVE)) await vx('port', 'release', port).catch(() => {});
  const first = await ids('machine', LIVE),
    remove = async (id) => {
      await vx('machine', 'stop', '--force', '--wait', id).catch(() => {});
      await vx('machine', 'remove', id).catch(() => {});
    };
  for (const mother of first) {
    // The daemon has labelled the daughters, and everything it created for them, with this machine's id.
    const label = `amoeba.family=${mother}`;
    await Promise.all((await ids('machine', label)).map(remove));
    for (const kind of ['point', 'disk', 'network'])
      for (const id of await ids(kind, label)) await vx(kind, 'remove', id).catch(() => {});
  }
  await Promise.all(first.map(remove));
  for (const kind of ['point', 'disk', 'network'])
    for (const id of await ids(kind, LIVE)) await vx(kind, 'remove', id).catch(() => {});
  const rest = await ids('machine', LIVE);
  if (rest.length) throw new Error(`${rest.length} machines could not be removed`);
}

async function close(why, words) {
  const callers = { people: people(), programs: machines.reduce((all, it) => all + it.programs.length, 0) };
  phase = 'closing';
  busy = null;
  publish();
  // The closing message goes first and gets time to arrive: without the port, nothing reaches the visitors any more.
  await Promise.all(machines.map((it) => ask(it, { closing: words }).catch(() => {})));
  await sleep(1200);
  await clean();
  machines = [];
  met.clear();
  phase = 'empty';
  steps = [];
  awakeSince = clock();
  if ((await vxj('machine', 'list')).machines.length === 0) await setSleep(3600);
  publish();
  log('closed', { why, ...callers });
}

async function cut(mother) {
  const by = mother.wish,
    next = rules.nextLetter(
      machines.map((it) => it.letter),
      used,
    ),
    started = clock();
  const [before, there, settled] = [[...mother.people], [...mother.people, ...mother.programs], mother.settled];
  busy = { from: mother.letter, next, by, ready: true, since: Date.now() };
  publish();
  await askAll();
  await sleep(250);
  await askAll();
  const it = { at: Date.now(), from: mother.letter, to: next, ok: false };
  try {
    // While the division runs, the keeper only goes on asking the machines for their state.
    let over = false;
    const divided = amoeba(60, 'divide', mother.id, '--written-within', '5').finally(() => {
      over = true;
    });
    divided.catch(() => {});
    while (!over) {
      await Promise.race([divided.catch(() => {}), sleep(400)]);
      await askAll();
    }
    const d = await divided,
      at = await nets(d.daughter);
    const daughter = member({ id: d.daughter, letter: next, from: mother.letter, link: at.eth1 });
    machines.push(daughter);
    used[next] = Date.now();
    busy = null;
    for (const until = clock() + 6000; clock() < until; await sleep(60)) {
      await askAll();
      if (daughter.settled > settled && mother.settled > settled) break;
    }
    const lost = rules.cutOff(
      there,
      [mother.people, mother.programs, daughter.people, daughter.programs],
      [...mother.left, ...daughter.left],
    );
    const lostPeople = lost.filter((id) => before.includes(id)).length;
    Object.assign(it, {
      ok: true,
      moved: d.moved,
      stayed: d.stayed,
      gate: Math.round(d.gate_shut_ms),
      lost: lost.length,
      people: lostPeople,
    });
    sums = { ...sums, cuts: sums.cuts + 1, lost: sums.lost + lost.length };
    log('cut', {
      ...it,
      took: Math.round(clock() - started),
      steps: d.steps.map(([what, ms]) => [what, Math.round(ms)]),
      strays: d.strays_left,
      remarks: d.remarks.map(rules.plain),
      presser: daughter.people.includes(by) ? 'moved' : 'stayed',
    });
  } catch (error) {
    const why = rules.plain(error.message.replace(/^sudo amoeba --json \w+: /, ''));
    Object.assign(it, { why, kind: rules.reason(why) });
    sums = { ...sums, refused: sums.refused + 1 };
    log('refused', { ...it, took: Math.round(clock() - started), raw: error.message.slice(0, 600) });
  }
  it.took = Math.round(clock() - started);
  busy = null;
  forget = by;
  cuts.push(it);
  write(`${STATE}/sums.json`, sums);
  publish();
  await askAll();
  forget = null;
}

/** Retires a daughter. It gets no newcomers from here on, and the daemon removes it as soon as it has no callers. The
 * keeper does not wait for that. */
async function retire(it, people = false) {
  it.leaving = true;
  amoeba(3600, 'retire', it.id, '--drain').then(
    () => {
      machines = machines.filter((one) => one !== it);
      log('retired', { letter: it.letter, people });
    },
    (error) => {
      it.leaving = false;
      it.dismiss = null;
      if (machines.includes(it)) log('not retired', { letter: it.letter, why: rules.plain(error.message) });
    },
  );
  await sleep(150);
  it.dismiss = people
    ? {
        people,
        why: 'Most of the machines were held from your address alone, and somebody else has waited for one for a minute.',
      }
    : { people, why: 'Nobody plays here any more.' };
  await ask(it, { dismiss: it.dismiss }).catch(() => {});
}

async function isWellKept() {
  if (clock() - looked < 600_000) return;
  looked = clock();
  try {
    balance = JSON.parse(await run('boxd', ['manage', 'billing', '--json'], 20)).balance_micro / 1e6;
  } catch (error) {
    log('no balance', { why: error.message.slice(0, 200) });
  }
}

/** Lets the server sleep, but only if there is no machine on it and nobody is logged in. */
async function goToSleep() {
  const running = (await vxj('machine', 'list')).machines.length,
    guests = (await run('who', [])).split('\n').filter(Boolean).length;
  if (running || guests) {
    awakeSince = clock();
    return log('stays awake', { machines: running, guests });
  }
  await setSleep(3600);
  log('sleeps', { today: Math.round(day.awake), balance });
  write(`${STATE}/day.json`, day);
  const since = Date.now();
  let slept = true;
  await run('boxd', ['machine', 'hibernate', '-y'], 60).catch((error) => {
    if (Date.now() - since < 60_000) ((slept = false), log('did not sleep', { why: error.message.slice(0, 200) }));
  });
  // Waits for the sleep to be over. The wall clock then jumps ahead by the time that the server slept.
  for (const until = clock() + 20_000; clock() < until && Date.now() - since < 25_000 && comes() < since;)
    await sleep(50);
  awakeSince = last = clock();
  wall = Date.now();
  looked = -Infinity;
  if (slept) woke = Date.now();
  log('awake', { slept: Math.round((Date.now() - since) / 1000) });
}

const comes = () => statSync(COME, { throwIfNoEntry: false })?.mtimeMs ?? 0;

async function look() {
  const now = clock();
  day = rules.count(day, Date.now(), now - last);
  // The server slept without an order of the keeper. The visitor who woke it has IDLE seconds to come in.
  if (Date.now() - wall > now - last + 10_000) {
    awakeSince = now;
    woke = Date.now();
    log('awake', { slept: Math.round((Date.now() - wall) / 1000) });
  }
  last = now;
  wall = Date.now();
  await isWellKept();
  ({ closed, opens } = rules.limits(LIMITS, Date.now(), day.awake, balance));
  if (phase === 'empty') {
    if (!closed && comes() > came && Date.now() - comes() < 20_000) {
      came = comes();
      return open();
    }
    if (now - awakeSince > (closed ? 30 : IDLE) * 1000) return goToSleep();
    return sleep(150);
  }
  await askAll();
  if (machines[0] && now - machines[0].seen > 8000) {
    log('first machine lost');
    return close('lost', 'The first machine does not answer any more. That ends every connection.');
  }
  for (const it of machines.slice(1))
    if (now - it.seen > 8000 && !it.leaving) {
      machines = machines.filter((one) => one !== it);
      // If the machine only fails to answer the keeper, its visitors may stay, but it gets no newcomers.
      amoeba(3600, 'retire', it.id, '--drain').catch(() => {});
      sums = { ...sums, lost: sums.lost + it.people.length + it.programs.length };
      cuts.push({
        at: Date.now(),
        from: it.letter,
        to: null,
        ok: false,
        kind: 'died',
        lost: it.people.length + it.programs.length,
        people: it.people.length,
      });
      log('machine lost', { letter: it.letter, people: it.people.length, programs: it.programs.length });
    }
  for (const id of machines.flatMap((it) => it.people))
    if (!met.has(id)) {
      met.add(id);
      sums = { ...sums, visitors: (sums.visitors ?? 0) + 1 };
    }
  if (people()) lastPeople = now;
  if (closed)
    return close(
      closed,
      closed === 'day'
        ? `Today's hours are over. It opens again at ${new Date(opens).toISOString().slice(0, 16).replace('T', ' ')}, UTC.`
        : 'The money for this is used up.',
    );
  if (now - lastPeople > EMPTY * 1000) return close('nobody', 'Nobody was here for ten minutes.');
  for (const it of machines) {
    it.lonely = it.people.length ? null : (it.lonely ?? now);
    it.asked = it.wish === null ? null : (it.asked ?? now);
  }
  const [first] = machines
    .filter((it) => it.asked !== null && !it.leaving)
    .sort((one, other) => one.asked - other.asked);
  if (first && first.people.length + first.programs.length > 1) {
    if (machines.length < rules.MOST_MACHINES) return cut(first);
    const goes = rules.makesRoom(machines);
    if (goes) return retire(goes);
    const held = now - first.asked > 60_000 ? rules.heldByOne(machines, first.waits) : null;
    if (held) return retire(held, true);
    const last = rules.lastsLeast(machines, first);
    if (last) return retire(last);
  }
  short = Boolean(first) && machines.length >= rules.MOST_MACHINES;
  const [empty] = machines
    .slice(1)
    .filter((it) => !it.leaving && it.lonely !== null && now - it.lonely > LONELY * 1000);
  if (empty) return retire(empty);
  await sleep(200);
}

for (const signal of ['SIGTERM', 'SIGINT'])
  process.on(signal, async () => {
    log('told to stop');
    setTimeout(() => process.exit(1), 50_000);
    await close('stopped', 'The site is being changed. Try again in a minute.').catch((error) =>
      log('failed', { why: error.message }),
    );
    process.exit(0);
  });
log('begins');
try {
  const { callers } = JSON.parse(readFileSync(`${RUN}/live.json`));
  if (callers) {
    sums = { ...sums, lost: sums.lost + callers };
    write(`${STATE}/sums.json`, sums);
    log('cut off when the keeper died', { callers });
  }
} catch {
  /* The file does not exist at the first start. */
}
await clean().catch((error) => log('failed', { why: error.message }));
came = comes() > Date.now() - 20_000 ? 0 : comes();
publish();
for (let saved = clock(); ;) {
  try {
    await look();
  } catch (error) {
    log('failed', { why: error.message.slice(0, 600) });
    if (phase !== 'open') {
      phase = 'broken';
      publish();
      await sleep(2000);
      await clean().catch(() => {});
      machines = [];
      phase = 'empty';
      awakeSince = clock();
    }
    await sleep(500);
  }
  publish();
  if (clock() - saved > 10_000) {
    saved = clock();
    write(`${STATE}/day.json`, day);
    write(`${STATE}/sums.json`, sums);
  }
}
