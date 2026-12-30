// SPDX-License-Identifier: Apache-2.0
export const ink = '#211f22',
  paper = '#fffaf0';
export const paints = {
  A: ['#96dbfc', '#5abcf2', '#3395d4'],
  B: ['#bfa9fa', '#a58bec', '#7359b2'],
  C: ['#96ebbd', '#60dba3', '#30996c'],
  D: ['#ffae92', '#ff8f79', '#c75c50'],
  E: ['#f6adcf', '#ec84b6', '#b24980'],
  F: ['#8de3de', '#5acbc3', '#298e86'],
  G: ['#ffda79', '#fbb854', '#b77924'],
  H: ['#a8bafa', '#889ff2', '#516ac5'],
};
const tau = Math.PI * 2;
export const clamp = (n) => Math.min(1, Math.max(0, n));
const colors = ['#ff78a2', '#ac91ff', '#75dfab', '#ffa37c', '#f394ce', '#fcf5df'];
export function circle(c, x, y, r, color, edge, width = 2) {
  c.beginPath();
  c.arc(x, y, r, 0, tau);
  if (color) {
    c.fillStyle = color;
    c.fill();
  }
  if (edge) {
    c.strokeStyle = edge;
    c.lineWidth = width;
    c.stroke();
  }
}
function paint(c, path, fill, stroke = ink, width = 2) {
  if (fill) {
    c.fillStyle = fill;
    c.fill(path);
  }
  if (stroke) {
    c.lineWidth = width;
    c.strokeStyle = stroke;
    c.stroke(path);
  }
}
function oval(c, x, y, w, h, fill, stroke, width = 2) {
  c.beginPath();
  c.ellipse(x, y, w, h, 0, 0, tau);
  if (fill) {
    c.fillStyle = fill;
    c.fill();
  }
  if (stroke) {
    c.strokeStyle = stroke;
    c.lineWidth = width;
    c.stroke();
  }
}
function round(c, x, y, w, h, r, fill, stroke = ink, width = 2) {
  const path = new Path2D();
  path.roundRect(x, y, w, h, r);
  paint(c, path, fill, stroke, width);
}
function line(c, points, width = 2, color = ink) {
  c.beginPath();
  c.moveTo(points[0], points[1]);
  for (let i = 2; i < points.length; i += 2) c.lineTo(points[i], points[i + 1]);
  c.lineWidth = width;
  c.strokeStyle = color;
  c.stroke();
}
const food = new Path2D(
  'M-3.5-9 Q0-16.7 3.7-8.7L5.3-5.4 10.3-4.8Q16-4.1 12 .3L8.6 4 9.1 8.7Q10 14.4 4.5 11.3L0 9-4.4 11.3Q-10 14.3-9 8.4L-8.4 3.9-11.6.6Q-16-4  -10-4.8L-5.4-5.5Z',
);
const foodShadow = new Path2D('M-9 7Q-1 8 9-.5L8 4Q10 13 6 11L0 8-6 11Q-9 12-9 7');
export function star(c, x, y, r, angle = 0) {
  c.save();
  c.translate(x, y);
  c.scale(r / 13, r / 13);
  c.rotate(angle);
  paint(c, food, '#ffda36', null);
  paint(c, foodShadow, '#ffb627', null);
  paint(c, food, null, ink, Math.max(2.1, (1.45 * 13) / r));
  line(c, [-2.2, -4, -0.6, -7.4], 2.4, '#fff9c3');
  c.restore();
}
const germ = new Path2D(
  'M-30-12C-39-27-25-39-12-32C-4-42 14-39 20-29C36-31 41-16 34-6C45 4 39 19 30 20C31 35 15 39 7 32C-1 43-20 41-22 29C-35 32-44 18-35 9C-44 3-42-11-30-12Z',
);
const cheek = new Path2D('M-8 11Q0 19 8 10.5');
export function amoeba(c, x, y, r, t, dir, bite, variant = 0) {
  c.save();
  c.translate(x, y);
  c.scale(r / 40, r / 40);
  const wobble = Math.sin(t * 3.4 + variant) * 0.038 + bite * 0.1;
  c.rotate(Math.sin(t * 1.85) * 0.068 + dir.x * 0.105);
  c.scale(1 + wobble, 1 - wobble);
  c.save();
  c.translate(0, 3);
  paint(c, germ, ink, ink, 3.6);
  c.restore();
  paint(c, germ, colors[variant % 6], ink, 3.4);
  paint(c, new Path2D('M-17-25Q-29-30-27-20'), null, '#fff8ed', 4.4);
  circle(c, -4, -30, 2.3, '#fff8ed');
  const blink = Math.sin(t * 2.2 + variant) > 0.996;
  for (const side of [-1, 1]) {
    const ex = side * 10.3 + dir.x * 2,
      ey = -6 - side * 1.4;
    if (blink) line(c, [ex - 6, ey + 1, ex + 6, ey - 1], 3.6);
    else {
      oval(c, ex, ey, 10.5, 13.2, '#fffefa', ink, 2.9);
      oval(c, ex + dir.x * 3.8, ey + dir.y * 3.5, 4.7, 7, ink);
      circle(c, ex + dir.x * 3.8 + 1, ey + dir.y * 3.5 - 3.2, 1.5, '#fff');
    }
    oval(c, side * 20, 10, 5, 2.8, '#ee527d');
  }
  if (bite > 0.1) {
    oval(c, 1, 15, 6 + bite * 2, 3 + bite * 4, ink);
    oval(c, 1, 16 + bite * 3, 4, 1.8, '#ff8164');
  } else paint(c, cheek, null, ink, 3);
  c.restore();
}

export function robot(c, x, y, r, t, i) {
  c.save();
  c.translate(x, y);
  c.scale(r / 24, r / 24);
  c.rotate(Math.sin(t * 1.2 + i * 8) * 0.13 + [-0.21, 0.08, 0.25, -0.12, 0.15][i % 5]);
  const color = colors[1 + (i % 5)];
  const weight = r < 13 ? 3.3 : 2.55;
  line(c, [1, -10, 2, -21], weight);
  circle(c, 2, -22, 3.1, color, ink, weight * 0.9);
  for (const side of [-1, 1]) {
    round(c, side * 20 - 3, -4, 6, 11, 3, color, ink, weight);
    round(c, side * 10 - 3, 13, 6, 6, 3, ink);
  }
  round(c, -19, -13, 38, 29, 10, ink, ink, weight);
  round(c, -19, -14, 38, 28, 10, color, ink, weight);
  round(c, -13, -7.2, 26, 15, 6.8, ink, null);
  const blink = Math.sin(t * 2.1 + i * 8) > 0.986;
  for (const side of [-1, 1]) {
    oval(c, side * 5.5 + Math.sin(t * 1.6 + i) * 1.45, 0.5, 2.2, blink ? 0.9 : 3.5, paper);
  }
  c.restore();
}

function radius(a, t) {
  return (
    1 +
    0.02 * Math.cos(5 * a + t * 0.6) +
    0.013 * Math.sin(8 * a - t * 0.65) +
    0.012 * Math.sin(3 * a - t * 0.55) +
    0.006 * Math.cos(13 * a + t * 0.6)
  );
}
function rim(t, r, pinch = 0, a1 = 0, a2 = tau) {
  const path = new Path2D();
  const segments = Math.max(6, Math.ceil((165 * (a2 - a1)) / tau));
  for (let i = 0; i <= segments; i++) {
    const a = a1 + ((a2 - a1) * i) / segments;
    const v = radius(a, t) * r;
    const x = Math.cos(a),
      y = Math.sin(a);
    path.lineTo(x * v * (1 + pinch * 0.08), y * v * (1 - pinch * Math.exp(-x * x * 13)));
  }
  if (a2 - a1 >= tau - 0.001) path.closePath();
  return path;
}
const freckles = Array.from({ length: 116 }, (_, i) => {
  const r = 0.91 * Math.sqrt(((i + 1) * 0.63571) % 1),
    a = i * 2.4;
  return [Math.sin(a) * r, Math.cos(a) * r, 1 + ((i * 31.83) % 3)];
});
function cytoplasm(c, r, t, color) {
  const u = r / 300;
  c.save();
  c.scale(u, u);
  const [, , deep] = color;
  for (let i = 0; i < freckles.length; i++) {
    const [dx, dy, size] = freckles[i];
    const x = dx * 300 + Math.cos(i * 2.77 + t * 0.38) * 4,
      y = dy * 300 + Math.sin(i + t * 0.28) * 6;
    if (i % 9 === 0) {
      circle(c, x, y, 2 + size * 2.7, '#ffffff18');
      circle(c, x, y, 2 + size * 2.7, null, deep + '62', 1.7);
      circle(c, x - size, y - size, Math.max(1.8, size * 0.81), '#ffffffba');
      if (i % 2 === 0) circle(c, x + 11, y + 7, 3, null, deep + '50', 1.5);
    } else if (i % 7 === 0) {
      const ax = Math.cos(i) * 7,
        ay = Math.sin(i) * 7;
      line(c, [x, y, x + ax, y + ay], 4.4, deep + '55');
      if (i % 3 === 0) line(c, [x + ay, y - ax, x + ax + ay, y + ay - ax], 3.5, deep + '4d');
    } else circle(c, x, y, size * 0.89, i % 4 === 0 ? '#ffffffb8' : deep + '58');
  }
  c.restore();
}
export function dish(c, x, y, r, t, id, pinch = 0, ready = false) {
  c.save();
  c.translate(x, y);
  const colors = paints[id] || paints.A;
  const body = rim(t, r, pinch),
    u = r / 300,
    edge = Math.min(4.3, Math.max(2.6, 3.9 * u));
  c.save();
  c.translate(1.5 * u, 7 * u);
  paint(c, body, ink, ink, edge);
  c.restore();
  paint(c, body, colors[1], ink, edge);
  c.save();
  c.clip(body);
  c.save();
  c.translate(-3 * u, -7 * u);
  paint(c, rim(t + 0.06, r * 0.948, pinch), colors[0], null);
  c.restore();
  cytoplasm(c, r, t, colors);
  for (const [a, b, w, dist] of [
    [3.71, 4.045, 10, 0.952],
    [4.106, 4.147, 9, 0.952],
    [3.58, 3.622, 8, 0.948],
    [5.42, 5.62, 6, 0.95],
    [1.99, 2.15, 5, 0.947],
    [0.35, 0.41, 6, 0.961],
  ]) {
    paint(c, rim(t, r * dist, pinch, a, b), null, '#fffdf0ee', w * u);
  }
  if (ready) {
    c.setLineDash([6 * u, 12 * u]);
    paint(c, rim(t, r * 0.97, pinch), null, '#fffff5', 4 * u);
    c.setLineDash([]);
  }
  c.restore();
  c.restore();
}
export function lettering(c, txt, x, y, size, bg = paper, angle = 0, face = 'Dyna') {
  c.save();
  c.translate(x, y);
  c.rotate(angle);
  c.font = '700 ' + size + 'px ' + face + ', sans-serif';
  c.textAlign = 'center';
  c.textBaseline = 'middle';
  c.strokeStyle = bg;
  c.lineWidth = size * 0.28;
  c.strokeText(txt, 0, 0);
  c.fillStyle = ink;
  c.fillText(txt, 0, 0);
  c.restore();
}
export function youLabel(c, x, y, r, scale, side = 1) {
  c.save();
  c.translate(x, y);
  const u = scale;
  c.scale(u, u);
  const h = r / u;
  c.translate(0, -h - 5);
  c.save();
  c.scale(side, 1);
  const arrow = new Path2D('M-37-26Q-13-27-8-4M-19-11-8-3-3-15');
  paint(c, arrow, null, ink, 3.4);
  c.restore();
  lettering(c, 'You', -55 * side, -33, 27, paper, -0.16 * side);
  c.restore();
}
export function snip(c, x, y, size, t) {
  c.save();
  c.translate(x, y);
  c.scale(size / 60, size / 60);
  c.rotate(0.21);
  for (const k of [-1, 1]) {
    c.save();
    c.rotate(k * 0.24 * Math.sin(t * 15));
    const blade = new Path2D(`M${k * 15}-20L${-k * 18}34Q${-k * 7}33 ${-k * 2}15L${k * 20}-18Z`);
    paint(c, blade, '#fff', ink, 3.3);
    circle(c, k * 16, -19, 11, '#ff80a0', ink, 3.4);
    circle(c, k * 16, -19, 4.8, paper, ink, 2.6);
    c.restore();
  }
  circle(c, 1, 3, 3.5, ink);
  c.restore();
}
