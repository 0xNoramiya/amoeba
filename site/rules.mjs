// SPDX-License-Identifier: Apache-2.0
// What the keeper decides, without doing any of it, so that it can be tried without a server.

/** So many machines at once, and so many visitors in all of them and from one address. */
export const MOST_MACHINES = 8, MOST_PEOPLE = 72, MOST_FROM_ONE = 24;

/** An address, as the machines name it: a part of a salted hash. */
const FROM = /^[0-9a-f]{12}$/;

/** The answer of a machine, as the keeper takes it. She runs what the whole world talks to, so whatever is not a number
 * where one belongs is left out, and nothing in it is ever a word for a command. */
export function report(said) {
  const number = (it) => (Number.isSafeInteger(it) && it >= 0 ? it : null), numbers = (it) => (Array.isArray(it) ? it.slice(0, 500).map(number).filter((one) => one !== null) : []);
  const many = Object.entries(typeof said?.many === 'object' && said.many ? said.many : {}).slice(0, 100);
  return {
    settled: number(said?.settled) ?? 0, wish: number(said?.wish), full: said?.full === true, people: numbers(said?.people), programs: numbers(said?.programs),
    left: (Array.isArray(said?.left) ? said.left.slice(0, 500) : []).map((it) => ({ id: number(it?.id), how: it?.how === 'bye' ? 'bye' : 'broke' })),
    many: Object.fromEntries(many.filter(([from, count]) => FROM.test(from) && number(count) !== null)), waits: FROM.test(said?.waits) ? said.waits : null,
  };
}

/** The letter that has not been used for the longest time. */
export function nextLetter(taken, last) {
  const free = Array.from({ length: MOST_MACHINES }, (_, at) => at).filter((at) => !taken.includes(at));
  return free.sort((one, other) => (last[one] ?? 0) - (last[other] ?? 0) || one - other)[0] ?? null;
}

/** Who was there before a division, is in neither half after it, and did not hang up. */
export function cutOff(before, halves, left) {
  const there = new Set(halves.flat()), bye = new Set(left.filter((it) => it.how === 'bye').map((it) => it.id));
  return before.filter((id) => !there.has(id) && !bye.has(id));
}

/** The daemon's reason without anything that names a machine or an address. */
export const plain = (why) => String(why).replace(/\b(mch|dsk|net|pnt|prt)_[0-9a-f]+/g, 'she').replace(/\b\d{1,3}(\.\d{1,3}){3}(:\d+)?\b/g, 'an address').replace(/\/[\w./-]{4,}/g, 'a file').replace(/^amoeba[^:]*: /, '').slice(0, 300);

export function reason(why) {
  if (/disk is too slow|too slow for|written after|not written|would take|last point of her took|has not begun/.test(why)) return 'disk';
  if (/memory left|no room|no memory|capacity/.test(why)) return 'room';
  if (/nobody|no callers|one caller|only one|one group|to move/.test(why)) return 'alone';
  return 'other';
}

/** Which machine goes to make room, when all places are taken and somebody wants to cut: one without people, never the
 * first. When there are people in all of them the cut has to wait, because nobody is cut off for another's wish. */
export const makesRoom = (machines) => machines.slice(1).find((it) => !it.leaving && it.people.length === 0) ?? null;

/** Otherwise the one with the fewest people gets no newcomers any more. Hers play on for as long as they like, and when the
 * last of them has gone, she goes too. One at a time. */
export const lastsLeast = (machines, waits) => (machines.some((it) => it.leaving) ? null : machines.slice(1).filter((it) => it !== waits).sort((one, other) => one.people.length - other.people.length)[0] ?? null);

/** The exception. Somebody has waited for a minute, and at least six machines are held by one address each time alone, which
 * is not their own: that is one visitor with many connections, who would keep everybody else from cutting. The smallest of
 * those machines is closed. People who share an address never lose their place to each other by this. */
export function heldByOne(machines, waits) {
  const held = {};
  for (const it of machines) { const from = Object.keys(it.many); if (from.length === 1 && from[0] !== waits) (held[from[0]] ??= []).push(it); }
  const theirs = Object.values(held).find((it) => it.length >= 6) ?? [];
  return theirs.filter((it) => it !== machines[0] && !it.leaving).sort((one, other) => one.people.length - other.people.length)[0] ?? null;
}

/** Seconds the server was awake today, by the days of UTC. A gap is time it slept. */
export function count(day, now, passed) {
  const today = new Date(now).toISOString().slice(0, 10);
  const same = day?.day === today ? day : { day: today, awake: 0 };
  return passed > 0 && passed < 120_000 ? { ...same, awake: same.awake + passed / 1000 } : same;
}
export const midnight = (now) => Math.floor(now / 86_400_000 + 1) * 86_400_000;

/** One day (UTC), such as 2027-01-03, on which the site may be open around the clock. `kept` dollars are for it. */
export function wholeDay(text) {
  if (!text) return null;
  const it = /^(\d{4}-\d\d-\d\d):(\d+(?:\.\d+)?)$/.exec(text), from = it && Date.parse(it[1]);
  if (!from) throw new Error(`not DAY:DOLLARS: ${text}`);
  return { from, until: from + 86_400_000, kept: Number(it[2]) };
}

/** Why the site is closed now, if it is, and when it opens again. Before the whole day, the money for it is left alone. */
export function limits({ hours, floor, whole }, now, awake, balance) {
  const today = whole && now >= whole.from && now < whole.until, before = whole && now < whole.from;
  const rest = today ? Infinity : hours * 3600 - awake;
  if (balance !== null && balance < floor) return { closed: 'money', opens: null, rest };
  if (before && balance !== null && balance < floor + whole.kept) return { closed: 'day', opens: whole.from, rest };
  return rest <= 0 ? { closed: 'day', opens: midnight(now), rest } : { closed: null, opens: null, rest };
}
