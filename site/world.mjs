// SPDX-License-Identifier: Apache-2.0
// The world inside one machine: a round dish in which people and programs swim and eat crumbs. What they eat fills the
// machine, and a full machine can be cut in two. This file uses no sockets, so it can be tested by itself.

export const RADIUS = 1000,
  TICKS = 20;
const SPEED = 6,
  BODY = 44,
  REACH = 62;
const PEOPLE = (
  'Daphnia Volvox Hydra Rotifer Stentor Euglena Cyclops Planaria Diatom Desmid Copepod Nostoc Ostracod Bryozoa Tubifex Spirogyra ' +
  'Vorticella Closterium Pandorina Heliozoa Synura Lacrymaria Ceratium Navicula Gonium Eudorina Zygnema Chara Azolla Lemna Argulus Triops'
).split(' ');

export class World {
  /** `swim`: how far a person swims in a tick. `reach`: from how far away they eat. Both have to match the size in
   * which the page draws people (PACE in page.mjs). */
  constructor(swim = 17, reach = REACH) {
    this.swim = swim;
    this.reach = reach;
    this.creatures = [];
    this.crumbs = [];
    /** How many crumbs were eaten in this machine since it was created or last cut. */
    this.fed = 0;
    this.need = 8;
  }

  get people() {
    return this.creatures.filter((it) => it.person);
  }

  enter(person) {
    const at = place(0.7),
      taken = new Set(this.creatures.map((it) => it.name)),
      free = PEOPLE.filter((name) => !taken.has(name));
    // The number is drawn from almost 32 bits, so that newcomers of two machines hardly ever get the same one. A
    // visitor with the same number would seem to be in both.
    const id = Math.floor(Math.random() * 0xffff_fffe) + 1;
    const name = person ? (free[Math.floor(Math.random() * free.length)] ?? `Daphnia ${id % 1000}`) : 'program';
    const it = { id, name, person, x: at.x, y: at.y, tx: at.x, ty: at.y, eaten: 0 };
    this.creatures.push(it);
    return it;
  }

  leave(it) {
    const at = this.creatures.indexOf(it);
    if (at >= 0) this.creatures.splice(at, 1);
  }

  /** Sets where a player wants to go. A point outside the dish is moved to its edge. */
  aim(it, x, y) {
    const far = Math.hypot(x, y) / (RADIUS - BODY);
    [it.tx, it.ty] = far > 1 ? [x / far, y / far] : [x, y];
  }

  /** The machine was cut: both halves start empty again, and each needs more crumbs the more people it has. */
  cut() {
    this.fed = 0;
    this.need = needs(this.people.length);
  }

  get full() {
    return this.fed >= this.need;
  }

  step() {
    for (const it of this.creatures) {
      const [dx, dy] = [it.tx - it.x, it.ty - it.y],
        far = Math.hypot(dx, dy),
        speed = Math.min(far / 3, it.person ? this.swim : SPEED);
      if (far > 1) {
        it.x += (dx / far) * speed;
        it.y += (dy / far) * speed;
      }
    }
    for (let i = 0; i < this.creatures.length; i++)
      for (let j = i + 1; j < this.creatures.length; j++) apart(this.creatures[i], this.creatures[j]);
    for (const it of this.creatures) {
      const far = Math.hypot(it.x, it.y) / (RADIUS - BODY);
      if (far > 1) {
        it.x /= far;
        it.y /= far;
      }
      const at = this.crumbs.findIndex(
        (crumb) => Math.hypot(crumb.x - it.x, crumb.y - it.y) < (it.person ? this.reach : REACH),
      );
      if (at < 0) continue;
      this.crumbs.splice(at, 1);
      it.eaten++;
      if (this.fed < this.need) this.fed++;
    }
    if (this.crumbs.length < 10 + Math.min(30, 2 * this.people.length)) this.crumbs.push(place(0.92));
  }

  /** For a machine that is a copy. The state of its random numbers was copied too, so without this both halves would
   * place their crumbs at the same points. */
  stir(times) {
    for (let i = 0; i < times; i++) Math.random();
  }
}

export const needs = (people) => 12 + 8 * Math.min(Math.max(people - 1, 0), 9);

function place(within) {
  const angle = Math.random() * 2 * Math.PI,
    far = Math.sqrt(Math.random()) * RADIUS * within;
  return { x: Math.cos(angle) * far, y: Math.sin(angle) * far };
}

function apart(one, other) {
  const [dx, dy] = [other.x - one.x, other.y - one.y],
    far = Math.hypot(dx, dy),
    close = 2 * BODY - far;
  if (close <= 0) return;
  const [ux, uy] = far > 0.01 ? [dx / far, dy / far] : [1, 0];
  for (const [it, way] of [
    [one, -1],
    [other, 1],
  ]) {
    it.x += ux * way * close * 0.25;
    it.y += uy * way * close * 0.25;
  }
}

/** The order in which the daemon sorts callers: by address and then by port, each as a number. */
const order = (one, other) => {
  const parts = (at) => at.split(/[.:]/).map(Number),
    [a, b] = [parts(one), parts(other)];
  for (let i = 0; i < 5; i++) if (a[i] !== b[i]) return a[i] - b[i];
  return 0;
};

/** Whether a caller will move: every second one does (`half` in crates/amoebad/src/family.rs). */
export const moves = (callers, who) => [...callers].sort(order).indexOf(who) % 2 === 1;

/** The visitor who cuts the machine has to be among those who move. If their place in the order does not move, one
 * program that comes before them in the order has to leave. Programs connect from a lower address than all visitors, so
 * there is such a program as long as there are any. Returns null if none has to leave, or if there is none. */
export function whoLeaves(callers, programs, who) {
  if (moves(callers, who)) return null;
  return (
    [...programs]
      .sort(order)
      .reverse()
      .find((it) => order(it, who) < 0) ?? null
  );
}
