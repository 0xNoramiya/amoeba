// SPDX-License-Identifier: Apache-2.0
// Tries the site as visitors do, with real browsers, from wherever this runs.
//
//   SITE=https://... PLAYWRIGHT=/path/to/playwright-core node try.mjs WHAT [BROWSER] [SECONDS]
//
//   visit     one visitor cuts twice, with pictures in $SHOTS             desk or phone size with SIZE=390x844
//   many      twenty visitors at once, who all cut whenever they can
//   frantic   one who presses everything as fast as possible, next to two who play calmly
//   lost      one who hears nothing of the network for ten seconds: OFF and ON are the commands that do that
//   rude      connections that no browser makes: false addresses, long frames, too many
//
// It ends with 1 if a connection broke, a message was missing, or somebody was in no machine at the end.
import { execSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { connect } from 'node:tls';

const { SITE, PLAYWRIGHT, SHOTS, SIZE = '1280x800', OFF, ON } = process.env, [what, kind = 'chromium', seconds = '45'] = process.argv.slice(2);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms)), [width, height] = SIZE.split('x').map(Number), phone = width < 600;
const started = Date.now(), say = (...words) => console.log(((Date.now() - started) / 1000).toFixed(1).padStart(5), ...words);
let bad = 0;
const wrong = (...words) => { bad++; say('WRONG', ...words); };

/** Plays in the page: swims to the nearest crumb, and cuts when the machine is full. */
const play = (cuts) => {
  globalThis.seen = [];
  let last = null;
  globalThis.playing = setInterval(() => {
    if (me.cut && me.cut !== last) { last = me.cut; seen.push(last); }
    const self = bodies.find((it) => it.id === me.id);
    if (!self) return;
    const near = [...crumbs].sort((a, b) => Math.hypot(a[0] - self.x, a[1] - self.y) - Math.hypot(b[0] - self.x, b[1] - self.y))[0];
    if (near) { const [x, y] = onto(near[0], near[1]); pointer.on = true; pointer.x = x; pointer.y = y; }
    if (cuts && full && !asked && !dish.busy) document.getElementById('act').click();
  }, 250);
};
const tale = () => ({ here: me.letter, way: me.way.map((it) => 'ABCDEFGH'[it.letter]).join(''), opened: me.opened, broke: me.dropped, missing: me.missing, odd: me.odd, heard: me.heard, over: me.over?.kind ?? null, head: document.getElementById('say').innerText, usual: Math.round(usual()), sums: dish.sums, machines: dish.machines?.length,
  silent: [...silent, ...(Date.now() - lastHeard > 1500 ? [`${Date.now() - lastHeard} ms and still`] : [])], cuts: (globalThis.seen ?? []).map((it) => ({ moved: it.moved, gap: Math.round(it.gap), usual: Math.round(it.usual), gate: it.word?.gate, lost: it.word?.lost, by: it.by === me.id })) });
function judge(name, it, opened = 1) {
  say(name, JSON.stringify(it));
  if (it.opened !== opened) wrong(name, `opened ${it.opened} times`);
  if (it.broke || it.missing || it.odd) wrong(name, 'broke, missing or odd');
  if (it.here === null || it.over) wrong(name, 'is not playing');
  if (it.cuts.some((one) => one.lost)) wrong(name, 'somebody was cut off');
}

async function browser() {
  const its = (await import(`${PLAYWRIGHT}/index.mjs`))[kind], one = await its.launch();
  const page = async (slow = false) => {
    const context = await one.newContext({ viewport: { width, height }, deviceScaleFactor: phone && !slow ? 2 : 1, hasTouch: phone, ...(phone && kind !== 'firefox' ? { isMobile: true } : {}) }), it = await context.newPage();
    it.on('pageerror', (error) => wrong('error in the page:', error.message));
    it.on('console', (said) => said.type() === 'error' && say('console:', said.text().slice(0, 200)));
    // What the page says of its pauses is one thing. This is measured beside it, below the page's own code.
    await it.addInitScript(() => {
      const Real = WebSocket;
      globalThis.silent = []; globalThis.lastHeard = 0;
      globalThis.WebSocket = class extends Real { constructor(...all) { super(...all); let last = 0; this.addEventListener('message', () => { const now = Date.now(); if (last && now - last > 1500) silent.push(`${now - last} ms until ${new Date(now).toISOString().slice(11, 23)}`); lastHeard = last = now; }); } };
    });
    // Twenty pictures at sixty a second would measure this computer and not the site.
    if (slow) await it.addInitScript(() => { globalThis.requestAnimationFrame = (draw) => setTimeout(() => draw(performance.now()), 500); });
    return it;
  };
  return { page, close: () => one.close() };
}
const inside = (page) => page.waitForFunction(() => me.letter !== null && bodies.length > 0, null, { timeout: 90_000 });
const shot = (page, name) => SHOTS && page.screenshot({ path: `${SHOTS}/${name}.png` });

const doings = {
  async visit() {
    const { page, close } = await browser(), it = await page(), began = Date.now();
    await it.goto(SITE, { timeout: 60_000 });
    say(`page after ${Date.now() - began} ms`);
    await it.waitForTimeout(700);
    await shot(it, `${kind}-${width}-0`);
    await inside(it);
    say(`inside after ${Date.now() - began} ms`);
    await it.evaluate(play, false);
    for (let i = 1; i <= 2; i++) {
      await it.waitForFunction(() => full && !asked && !dish.busy, null, { timeout: 60_000 });
      const before = await it.evaluate(() => seen.length);
      await shot(it, `${kind}-${width}-${i}a`);
      await (phone && kind !== 'firefox' ? it.tap('#act') : it.click('#act'));
      await it.waitForFunction((n) => seen.length > n || notice?.kind === 'refused', before, { timeout: 40_000 });
      await it.waitForTimeout(2500);
      await shot(it, `${kind}-${width}-${i}b`);
      say(await it.evaluate(() => document.getElementById('words').innerText.replace(/\s+/g, ' ')));
    }
    await it.evaluate(() => document.getElementById('what').click());
    await it.waitForTimeout(400);
    await shot(it, `${kind}-${width}-3`);
    judge('visitor', await it.evaluate(tale));
    await close();
  },

  async many() {
    const { page, close } = await browser(), all = await Promise.all(Array.from({ length: 20 }, () => page(true)));
    await Promise.all(all.map(async (it) => { await it.goto(SITE, { timeout: 60_000 }); await inside(it); await it.evaluate(play, true); }));
    say('twenty are inside');
    // In a machine that gets no newcomers any more, some people take the offer to go. They count as new visitors.
    const went = Array(20).fill(0);
    await Promise.all(all.map((it, at) => it.exposeFunction('went', () => { went[at]++; })));
    if (process.env.POLITE) await Promise.all(all.map((it) => it.evaluate(() => setInterval(() => { const way = document.querySelector('[data-leave]'); if (way && Math.random() < 0.15) { went(); way.click(); } }, 1000))));
    for (const until = Date.now() + seconds * 1000; Date.now() < until; await sleep(5000)) say(JSON.stringify(await all[0].evaluate(() => dish.machines.map((it) => `${'ABCDEFGH'[it.letter]}${it.people}+${it.programs}`).join(' ') + (dish.short ? ' SHORT' : ''))));
    await shot(all[0], 'many');
    const tales = await Promise.all(all.map((it) => it.evaluate(tale)));
    tales.forEach((it, at) => judge(`visitor ${at + 1}`, it, 1 + went[at]));
    const gaps = tales.flatMap((it) => it.cuts.filter((one) => one.moved).map((one) => one.gap)).sort((a, b) => a - b);
    say(`moved ${gaps.length} times, pauses ${gaps[0]} to ${gaps.at(-1)} ms, half below ${gaps[gaps.length >> 1]} ms`, JSON.stringify(tales[0].sums));
    await close();
  },

  async frantic() {
    const { page, close } = await browser(), calm = [await page(true), await page(true)], it = await page();
    for (const one of [...calm, it]) { await one.goto(SITE, { timeout: 60_000 }); await inside(one); }
    for (const one of calm) await one.evaluate(play, false);
    await it.evaluate(play, true);
    await it.evaluate(() => {
      let presses = 0;
      globalThis.pressed = () => presses;
      setInterval(() => {
        for (let i = 0; i < 5; i++) {
          const all = [...document.querySelectorAll('button')].filter((one) => one.id !== 'drop' || Math.random() < 0.004), one = all[Math.floor(Math.random() * all.length)];
          one.click(); presses++; amoeba.cut();
          dispatchEvent(new KeyboardEvent('keydown', { key: ['ArrowUp', 'ArrowLeft', 'Enter', 'Escape'][presses % 4] }));
        }
        dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowUp' })); dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowLeft' }));
      }, 10);
    });
    await sleep(seconds * 1000);
    await shot(it, 'frantic');
    const end = await it.evaluate(tale);
    say('frantic', await it.evaluate(() => pressed()), 'presses', JSON.stringify(end));
    if (end.broke) wrong('the frantic one was cut off without wanting it');
    for (const [at, one] of calm.entries()) judge(`calm ${at + 1}`, await one.evaluate(tale));
    await close();
  },

  async lost() {
    const { page, close } = await browser(), it = await page();
    await it.goto(SITE, { timeout: 60_000 });
    await inside(it);
    await it.evaluate(play, false);
    await sleep(6000);
    say('off'); execSync(OFF);
    for (let i = 1; i <= 5; i++) { await sleep(2000); say(await it.evaluate(() => document.getElementById('say').innerText)); if (i === 4) await shot(it, 'lost'); }
    execSync(ON); say('on');
    const back = Date.now(), heard = await it.evaluate(() => me.heard);
    await it.waitForFunction((n) => me.heard > n + 5 || me.opened > 1, heard, { timeout: 60_000 });
    say(`heard again ${Date.now() - back} ms after the network was back`);
    await sleep(6000);
    await shot(it, 'lost-after');
    judge('visitor', await it.evaluate(tale));
    await close();
  },

  async rude() {
    const { host } = new URL(SITE);
    // As the page does: somebody has come, and then it waits for a machine. Without one there is nobody to be rude to.
    await fetch(new URL('/come', SITE), { method: 'POST' });
    for (const until = Date.now() + 60_000; (await (await fetch(new URL('/now', SITE))).json()).phase !== 'open'; await sleep(500)) if (Date.now() > until) throw new Error('no machine within a minute');
    const call = (more = '', path = '/play') => new Promise((done) => {
      const it = { status: null, code: null, bytes: 0, ended: false }, socket = connect({ host, port: 443, servername: host, ALPNProtocols: ['http/1.1'] }, () => socket.write(`GET ${path} HTTP/1.1\r\nHost: ${host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n${more}\r\n`));
      it.socket = socket;
      socket.on('error', () => {}); socket.on('close', () => { it.ended = true; });
      socket.on('data', (bytes) => {
        if (it.status === null) { it.status = Number(bytes.toString('latin1', 9, 12)); setTimeout(() => done(it), 700); }
        it.bytes += bytes.length;
        const at = bytes.indexOf(Buffer.from([0x88]));
        if (at >= 0 && bytes.length >= at + 4 && bytes[at + 1] < 126 && at + 2 + bytes[at + 1] === bytes.length) it.code = bytes.readUInt16BE(at + 2);
      });
      setTimeout(() => done(it), 10_000);
    });
    const calm = await call();
    say('calm', calm.status);
    const elsewhere = await call('Origin: https://example.org\r\n');
    say("another site's page", elsewhere.status);
    if (elsewhere.status === 101) wrong("another site's page may use the places");
    for (const [name, bytes] of [['a frame of 60,000 bytes', Buffer.concat([Buffer.from([0x82, 0xfe, 0xea, 0x60, 0, 0, 0, 0]), Buffer.alloc(60_000)])], ['a frame in pieces', Buffer.from([0x02, 0x82, 0, 0, 0, 0, 1, 1])], ['no mask', Buffer.from([0x82, 2, 1, 1])], ['noise', randomBytes(5000)]]) {
      const it = await call(); it.socket.write(bytes); await sleep(1200);
      say(name, 'ended', it.ended, 'code', it.code);
      if (!it.ended && it.code === null) wrong(name, 'was not hung up on');
      it.socket.destroy();
    }
    const crowd = await Promise.all(Array.from({ length: 40 }, (_, at) => call(`X-Real-IP: 10.1.1.${at}\r\nX-Forwarded-For: 10.1.1.${at}\r\nCF-Connecting-IP: 10.1.1.${at}\r\n`)));
    await sleep(6000);
    const stay = crowd.filter((it) => !it.ended && it.code === null).length;
    say(`forty with forged addresses at once: ${stay} stay`);
    if (stay > 24) wrong('a visitor can pretend to be many addresses');
    const before = calm.bytes;
    await sleep(1500);
    if (calm.ended || calm.bytes === before) wrong('the calm one was cut off');
    for (const it of [...crowd, calm]) it.socket.destroy();
  },
};
await doings[what]();
say(bad ? `${bad} WRONG` : 'all well');
process.exit(bad ? 1 : 0);
