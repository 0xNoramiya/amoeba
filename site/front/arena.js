// SPDX-License-Identifier: Apache-2.0
import { amoeba, circle, clamp, dish, ink, lettering, paper, robot, snip, star, youLabel } from './art.js';

const ease = (x) => {
  x = clamp(x);
  return x * x * (3 - 2 * x);
};
const mix = (a, b, r) => a + (b - a) * r;
const neutral = { x: 0.58, y: 0.08 };

export function fitCanvas(canvas) {
  const { width: w, height: h } = canvas.getBoundingClientRect();
  if (w <= 0 || h <= 0) return null;
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = Math.round(w * ratio);
  canvas.height = Math.round(h * ratio);
  const c = canvas.getContext('2d');
  c.setTransform(canvas.width / w, 0, 0, canvas.height / h, 0, 0);
  c.lineCap = 'round';
  c.lineJoin = 'round';
  return { c, w, h };
}

export class Arena {
  constructor(canvas) {
    this.canvas = canvas;
    this.look = neutral;
    this.bites = [];
    this.pointer = null;
    this.resize();
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(canvas);
  }
  resize() {
    const size = fitCanvas(this.canvas);
    if (!size) return;
    Object.assign(this, size);
    const { w, h } = size;
    const mobile = (this.mobile = matchMedia(
      '(max-aspect-ratio: 11/10) and (min-height: 501px), (max-width: 650px) and (orientation:portrait)',
    ).matches);
    this.r = Math.max(48, Math.min((h - (mobile ? 20 : 72)) * 0.475, w * (mobile ? 0.445 : 0.245), 440));
    this.center = { x: w / 2, y: h / 2 + (mobile ? 2 : -2), r: this.r };
    this.canvas.parentElement.style.setProperty('--radius', this.r + 'px');
    this.canvas.closest('main').style.setProperty('--radius', this.r + 'px');
    // Setting the size empties the canvas, and the browser may show it before the next frame is drawn.
    if (this.last) this.paint(...this.last);
  }
  point(x, y, force = false) {
    const rect = this.canvas.getBoundingClientRect();
    if (!this.active) return;
    const center = this.active;
    const dx = (x - center.x - rect.left) / center.r;
    const dy = (y - center.y - rect.top) / center.r / (1 - (center.pinch || 0) * Math.exp(-dx * dx * 13));
    if (!force && Math.hypot(dx, dy) > 1.02) return;
    return { x: dx, y: dy };
  }
  update(s, reset) {
    const { players, stars, you } = s.world;
    const me = players.find((p) => p.id === you);
    if (reset) {
      this.bites = [];
      this.arrival = null;
      this.home = null;
      this.lastBite = 0;
      this.look = neutral;
      this.previous = null;
      this.prevStars = null;
      this.pointer = null;
    }
    if (me && this.previous) {
      const dx = me.x - this.previous.x,
        dy = me.y - this.previous.y,
        d = Math.hypot(dx, dy);
      if (d > 0.0001) this.look = { x: dx / d, y: dy / d };
    }
    const ate = me && this.previous && me.eaten > this.previous.eaten;
    this.previous = me ? { ...me } : null;
    if (ate) this.lastBite = s.now;
    const foodIds = new Set(stars.map((p) => p.id));
    if (this.prevStars)
      for (const [id, p] of this.prevStars) {
        if (!foodIds.has(id))
          this.bites.push({ ...p, at: s.now, mine: ate && Math.hypot(p.x - me.x, p.y - me.y) < 0.3 });
      }
    this.prevStars = new Map(stars.map((p) => [p.id, p]));
    return ate;
  }
  paint(s, reduced) {
    if (!this.c) return;
    this.last = [s, reduced];
    const { c, w, h, center } = this;
    const t = reduced ? 0 : (s.now / 1000) % 10000;
    const { world, phase, cut, outcome, now } = s;
    c.clearRect(0, 0, w, h);
    const previous = this.active;
    this.active = null;
    if (phase === 'waking') {
      this.wake(s, t, reduced);
      return;
    }
    if (!['playing', 'copying', 'silence'].includes(phase)) return;
    if (outcome && !outcome.refused) {
      if (!this.arrival) this.arrival = previous || center;
      this.twins(s, reduced, t);
      return;
    }
    if (this.arrival) {
      if (previous) this.home = { ...previous, at: now };
      this.arrival = null;
    }
    const v = { ...center };
    if (this.home) {
      const f = reduced ? 1 : ease((now - this.home.at) / 510);
      for (const key of ['x', 'y', 'r']) v[key] = mix(this.home[key], center[key], f);
      if (f === 1) this.home = null;
    }
    this.active = v;
    // A silence without a cut is not drawn as a cut.
    const copying = phase === 'copying' && !!cut,
      silent = phase === 'silence',
      quiet = silent && !!cut;
    const forCut = cut ? (now - cut.at) / 1000 : 0;
    const closing = ease((now - s.phaseAt) / 440);
    v.pinch = reduced ? 0 : quiet ? 0.13 + 0.23 * closing : copying ? 0.13 * ease(forCut / 1.2) : 0;
    const clock = silent && !reduced ? (s.phaseAt / 1000) % 10000 : t;
    dish(c, v.x, v.y, v.r, clock, world.machine, v.pinch, !cut && world.eaten >= world.capacity);
    if (copying || quiet) {
      c.save();
      c.strokeStyle = ink;
      c.lineWidth = 3;
      c.setLineDash([8, 11]);
      c.beginPath();
      c.moveTo(v.x, v.y - v.r * 1.04);
      c.lineTo(v.x, v.y + v.r * 1.04);
      c.stroke();
      c.restore();
    }
    if (copying || quiet) {
      const step = reduced ? 0.1 : quiet ? 1 : Math.min(0.97, forCut / 2.55);
      v.snipY = v.y + v.r * (-0.92 + 1.84 * step);
    }
    this.people(s, v, world.players, clock, reduced, true);
  }
  people(s, v, players, t, reduced, active) {
    const { world, now } = s,
      { r, x, y } = v,
      { c } = this;
    const me = active && players.find((p) => p.id === world.you);
    const mini = r < 140;
    const many = players.length > 15;
    const u = mini ? r / 209 : Math.max(0.66, Math.min(1.12, r / 275));
    const px = (p) => x + r * p.x,
      py = (p) => y + r * p.y * (1 - (v.pinch || 0) * Math.exp(-p.x * p.x * 13));
    // The other half only shows its players at their last known positions. The page gets no updates from it.
    if (active) {
      for (const p of world.stars) {
        const seed = typeof p.id === 'number' ? p.id : p.x * 100;
        const wiggle = Math.sin(t * 2.1 + seed * 7);
        star(c, px(p), py(p) + wiggle * 1.7 * u, (13.3 + wiggle * 0.58) * u, 0.32 * Math.sin(t * 0.85 + seed * 1.7));
      }
      if (this.pointer && now - this.pointer.at < 500 && !reduced) {
        const f = (now - this.pointer.at) / 500;
        if (f > 0)
          circle(c, px(this.pointer), py(this.pointer), (5 + 24 * f) * u, null, 'rgba(255,255,245,' + (1 - f) + ')', 3);
      }
    }
    const small = many ? Math.min(r * 0.053, 14) : 24 * u;
    for (const p of players) {
      if (p === me) continue;
      const variant = p.variant || 0;
      const ax = px(p),
        ay = py(p) + 2.5 * u * Math.cos(t * 2 + variant * 4);
      if (p.bot) robot(c, ax, ay, small, t, variant);
      else {
        amoeba(c, ax, ay, small, t + variant, neutral, 0, variant || 3);
        if (!many && !mini && (!me || Math.hypot(px(p) - px(me), py(p) - py(me)) > r * 0.43)) {
          lettering(c, p.name.slice(0, 12), ax, ay + small + 12 * u, 14 * u, paper, 0, 'Sans');
        }
      }
    }
    if (!me) return;
    if (v.snipY) snip(c, v.x, v.snipY, Math.min(86, Math.max(50, v.r * 0.29)), t);
    const mx = px(me),
      my = py(me) + Math.sin(t * 2.7) * u * 1.9;
    const size = u * (many ? 32 : 41);
    const bite = clamp(1 - (now - this.lastBite) / 275);
    if (many) circle(c, mx, my, size + 4, paper);
    if (s.outcome && !s.outcome.refused && !reduced) {
      const f = clamp((s.now - s.outcome.at - 400) / 950);
      if (f > 0 && f < 1) {
        c.save();
        c.globalAlpha = Math.sin(f * Math.PI);
        for (let i = 0; i < 9; i++) {
          const a = (i * Math.PI * 2) / 9;
          const start = size * (1.05 + f * 0.8),
            end = start + size * 0.45;
          c.strokeStyle = paper;
          c.lineWidth = 3.7 * u;
          c.beginPath();
          c.moveTo(mx + Math.cos(a) * start, my + Math.sin(a) * start);
          c.lineTo(mx + Math.cos(a) * end, my + Math.sin(a) * end);
          c.stroke();
        }
        c.restore();
      }
    }
    amoeba(c, mx, my, size, t, this.look, reduced ? 0 : bite);
    this.bites = this.bites.filter((b) => now - b.at < 540);
    if (!reduced)
      for (const b of this.bites) {
        const f = clamp((now - b.at) / 540);
        const spread = 1 - (1 - f) ** 3;
        c.save();
        c.globalAlpha = 1 - f * f;
        for (let i = 0; i < 7; i++) {
          const a = i * 2.4;
          const d = (21 + spread * (i % 2 ? 48 : 34)) * u;
          circle(
            c,
            px(b) + d * Math.cos(a),
            py(b) + d * Math.sin(a) + f * f * 13,
            (1 - f) * 4 * u,
            i % 2 ? '#fffdf5' : '#ffda36',
            ink,
            1.2,
          );
        }
        if (b.mine) lettering(c, '+1', px(b) + 8, py(b) - 25 - 37 * spread, 24 * u);
        c.restore();
      }
    // Keep the callout inside the viewport even at the very top of the cell.
    if (my - size - 54 * u > 1 && me.y > -0.66) {
      youLabel(c, mx, my, size, Math.min(u, 0.95), me.x < -0.4 ? -1 : 1);
    } else lettering(c, 'You', mx, my + size + 19 * u, 22 * u, paper, -0.1);
  }
  twins(s, reduced, t) {
    const { outcome: o, world, now } = s;
    const { c, w, h, r, center: v, mobile } = this;
    const age = (now - o.at) / 1000;
    const enter = reduced ? 1 : ease(age / 0.83);
    const endR = Math.min(w * 0.206, h * (mobile ? 0.32 : h < 260 ? 0.24 : 0.307), r * 0.8);
    const dx = endR + (w < 700 ? 12 : Math.min(45, w * 0.04));
    const both = enter > 0.92;
    const groups = [];
    for (const active of [false, true]) {
      const id = active ? world.machine : o.moved ? o.from : o.to;
      const sign = id === o.from ? -1 : 1;
      const bounce = reduced ? 0 : Math.sin(Math.PI * clamp((age - 0.83) / 0.38));
      const p = {
        x: w / 2 + sign * (dx * enter + endR * bounce * 0.055),
        y: v.y,
        r: mix(this.arrival.r, endR, enter),
        pinch: (1 - enter) * (this.arrival.pinch || 0),
      };
      if (active) this.active = p;
      c.save();
      if (enter < 1) {
        c.beginPath();
        c.rect(sign < 0 ? 0 : w / 2, 0, w / 2, h);
        c.clip();
      }
      dish(c, p.x, p.y, p.r, t, id, p.pinch);
      c.restore();
      groups.push({ active, p, id, sign });
    }
    // Only the membranes are clipped, so that all players stay visible during the cut.
    for (const { active, p, id, sign } of groups) {
      const players = active ? world.players : o.other;
      this.people(s, p, players, t, reduced, active);
      if (both) {
        const font = Math.min(27, Math.max(15, endR * 0.147));
        lettering(c, 'Machine ' + id, p.x, p.y - endR - 4, font, paper, sign * 0.055);
        if (!active && !players.length) lettering(c, 'Empty', p.x, p.y, 16);
      }
    }
    if (both && o.moved) {
      // The short arrow connects the actual source to the visitor's new half.
      const room = dx - endR;
      c.save();
      c.translate(w / 2, v.y);
      const scale = Math.min(1, room / 43);
      c.scale(scale, scale);
      c.beginPath();
      c.moveTo(-27, -4);
      c.quadraticCurveTo(-6, 7, 27, -4);
      c.moveTo(15, -13);
      c.lineTo(28, -4);
      c.lineTo(19, 10);
      c.strokeStyle = ink;
      c.lineWidth = 4 / Math.max(0.5, scale);
      c.stroke();
      c.restore();
    }
    if (!reduced && age < 2.95 && !o.lost) {
      const f = clamp((age - 0.36) / 2.59);
      c.save();
      c.globalAlpha = clamp(f * 18) * (1 - f ** 2);
      for (let i = 0; i < (mobile ? 47 : 80); i++) {
        const dir = i % 2 ? 1 : -1;
        const speed = (i * 5.37531) % 1;
        const x = w * 0.5 + dir * (0.05 + speed * 0.53) * w * (1 - (1 - f) ** 3);
        const y = h * 0.53 - (0.34 + 0.85 * ((i * 0.6789) % 1)) * h * f * 2.4 + h * 2.25 * f * f;
        const midDist = Math.abs(w * 0.5 - x);
        if (midDist < dx + endR * 0.52 && y < h * (mobile ? 0.265 : 0.17)) continue;
        if (midDist < Math.min(w * 0.415, 360) && y > h * (mobile ? 0.74 : 0.82)) continue;
        if (Math.abs(midDist - dx) < endR * 1.05 && Math.abs(y - v.y) < endR * 1.07 + 17) continue;
        if (i % 9 === 0) star(c, x, y, 9, f * 8);
        else {
          c.save();
          c.translate(x, y);
          c.rotate(f * 11 + i * 7.1);
          c.fillStyle = ['#ff749e', '#ffd035', '#a289ff', '#61dfb2', ink][i % 5];
          c.fillRect(-3, -6, 6, 12);
          c.restore();
        }
      }
      c.restore();
    }
  }
  wake(s, t, reduced) {
    const { c, w, h } = this;
    const n = s.startup.length;
    const v = { x: w / 2, y: h * 0.62, r: Math.min(h * 0.25, w * 0.285) * (reduced ? 1 : 0.66 + 0.11 * n) };
    dish(c, v.x, v.y, v.r, t, 'A');
    amoeba(c, v.x, v.y, v.r * 0.43, t, neutral, 0);
    for (let i = 0; i < 3; i++) {
      const a = t * 0.72 + (i * 2 * Math.PI) / 3;
      star(c, v.x + v.r * 0.72 * Math.sin(a), v.y + v.r * 0.72 * Math.cos(a), Math.min(15, v.r * 0.113), a);
    }
  }
}
