// SPDX-License-Identifier: Apache-2.0
// Tests the site from outside, as visitors use it, with real browsers.
//
//   SITE=https://... PLAYWRIGHT=/path/to/playwright-core node try.mjs WHAT [BROWSER] [SECONDS]
//
//   visit     one visitor cuts twice. Screenshots go to $SHOTS. The page has desktop size, or phone size with
//             SIZE=390x844. With VIDEO=DIRECTORY the visitor cuts once, and the visit is recorded
//   many      twenty visitors at once, who all cut whenever they can
//   frantic   one visitor who presses everything as fast as possible, next to two who play calmly
//   lost      one visitor without a network for ten seconds. OFF and ON are the commands that turn it off and on
//   rude      connections that no browser makes: forged addresses, invalid frames, too many connections
//   states    all states that local.mjs can produce, with SITE=http://127.0.0.1:8080 and LOCAL=http://127.0.0.1:8081. A
//             list of states can be given in place of SECONDS. No number from this case is one of the real site
//
// It exits with 1 if a connection broke, a message was missing, or a visitor was in no machine at the end.
import { execSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { connect } from 'node:tls';

const { SITE, PLAYWRIGHT, SHOTS, SIZE = '1280x800', VIDEO, OFF, ON, LOCAL } = process.env,
  [what, kind = 'chromium', seconds = '45'] = process.argv.slice(2);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms)),
  [width, height] = SIZE.split('x').map(Number),
  phone = width < 600;
const started = Date.now(),
  say = (...words) => console.log(((Date.now() - started) / 1000).toFixed(1).padStart(5), ...words);
let bad = 0;
const wrong = (...words) => {
  bad++;
  say('WRONG', ...words);
};

/** Functions for reading the page. */
const eyes = () => {
  const el = (id) => document.getElementById(id),
    mode = () => el('app')?.dataset.mode,
    letters = 'ABCDEFGH';
  const plain = (it) => it.innerText.replace(/\s+/g, ' ').trim(),
    seen = (...all) =>
      all
        .map(el)
        .filter((it) => it.checkVisibility())
        .map(plain)
        .join(' | ');
  globalThis.eye = {
    mode,
    inside: () => Boolean(globalThis.amoeba) && ['playing', 'copying', 'silence'].includes(amoeba.frame().phase),
    /** Whether the visitor can see and press the button. */
    mayCut: () =>
      el('split').getAttribute('aria-disabled') === 'false' &&
      el('split').checkVisibility() &&
      ['ready', 'refused'].includes(mode()),
    button: () => '#split',
    refused: () => mode() === 'refused',
    say: () =>
      seen(
        'headline',
        'explain',
        'sequence',
        'hint',
        'splitLabel',
        'goalText',
        'notice',
        'gate',
        'linkState',
        'lastCut',
      ),
    facts: () => '#proof',
    dish: () => amoeba.dish,
    /** The position of the nearest crumb on the screen. */
    near: () => {
      const world = amoeba.frame().world,
        self = world?.players.find((it) => it.id === world.you);
      if (!self) return null;
      const it = [...world.stars].sort(
        (a, b) => Math.hypot(a.x - self.x, a.y - self.y) - Math.hypot(b.x - self.x, b.y - self.y),
      )[0];
      if (!it) return null;
      const box = el('arena').getBoundingClientRect(),
        r = parseFloat(getComputedStyle(el('stage')).getPropertyValue('--radius'));
      return [box.left + box.width / 2 + it.x * r, box.top + box.height / 2 + it.y * r];
    },
    swim: () => {
      const at = eye.near();
      if (!at) return;
      el('arena').dispatchEvent(
        new PointerEvent('pointermove', { pointerType: 'mouse', clientX: at[0], clientY: at[1], bubbles: true }),
      );
    },
    /** What the page reports about its own connection. */
    tale: () => {
      const more = {
        silent: [...silent, ...(Date.now() - lastHeard > 1500 ? [`${Date.now() - lastHeard} ms and still`] : [])],
        moments: moments.map(({ at, ...it }) => it),
      };
      const it = amoeba.frame(),
        over = ['waking', 'playing', 'copying', 'silence'].includes(it.phase) ? null : it.phase;
      return {
        here: it.world?.machine ?? null,
        way: amoeba.way.map((one) => one.letter).join(''),
        opened: amoeba.me.opened,
        broke: amoeba.me.dropped,
        missing: amoeba.me.missing,
        odd: amoeba.me.odd,
        heard: amoeba.me.heard,
        over,
        head: eye.say(),
        usual: Math.round(amoeba.usual()),
        people: it.machines.reduce((all, one) => all + one.humans, 0),
        sums: amoeba.dish.sums,
        machines: it.machines.length,
        cuts: [...it.history]
          .reverse()
          .filter((one) => !one.refused)
          .map((one) => ({
            moved: one.moved,
            gap: Math.round(one.edge.pauseMs),
            gate: one.gate,
            lost: one.lost,
            by: one.by === 'You',
          })),
        ...more,
      };
    },
  };
};
/** Plays in the page: swims to the nearest crumb, and cuts when the machine is full. */
const play = (cuts) => {
  globalThis.playing = setInterval(() => {
    if (!eye.inside()) return;
    eye.swim();
    if (cuts && eye.mayCut()) document.querySelector(eye.button()).click();
    // After a while the visitor closes the view of the two halves and plays on.
    if (cuts && eye.mode() === 'result' && Math.random() < 0.1) document.getElementById('again').click();
  }, 250);
};
const tale = () => eye.tale();
/** Records when each message came and from which machine, below the page's own code. So the pause that the page shows,
 * and the moment in which it shows the move, can be checked independently. */
const below = () => {
  const Real = WebSocket;
  globalThis.silent = [];
  globalThis.lastHeard = 0;
  globalThis.moments = [];
  globalThis.WebSocket = class extends Real {
    constructor(...all) {
      super(...all);
      let last = 0,
        letter = null,
        came = [];
      this.addEventListener('message', ({ data }) => {
        const now = Date.now(),
          at = performance.now(),
          from = 'ABCDEFGH'[typeof data === 'string' ? JSON.parse(data).m : new Uint8Array(data)[1]],
          number = typeof data === 'string' ? JSON.parse(data).n : new DataView(data).getUint32(4, true);
        if (last && now - last > 1500)
          silent.push(`${now - last} ms until ${new Date(now).toISOString().slice(11, 23)}`);
        lastHeard = last = now;
        came = [...came.filter((it) => at - it.at < 6000), { at, from, number }];
        const it = moments.at(-1);
        // Another message came, and the page has not shown the move yet.
        if (it && it.after === null && document.getElementById('app')) it.behind++;
        if (it && at - it.at < 3000 && came.length > 1 && came.at(-2).at < it.at + 1000)
          it.pause = Math.max(it.pause, Math.round(at - came.at(-2).at));
        if (letter !== null && from !== letter) {
          const pauses = came
            .slice(1)
            .map((one, i) => ({ pause: one.at - came[i].at, at: one.at }))
            .filter((one) => one.at > at - 1500)
            .map((one) => one.pause);
          moments.push({
            from: letter,
            to: from,
            number,
            pause: Math.round(Math.max(...pauses)),
            at,
            behind: 0,
            after: null,
          });
        }
        letter = from;
      });
    }
  };
  // The page has to show the move with the first message of the new machine.
  addEventListener('DOMContentLoaded', () =>
    new MutationObserver(() => {
      const it = moments.at(-1);
      if (it && it.after === null && document.getElementById('app')?.dataset.mode === 'result') {
        it.after = Math.round((performance.now() - it.at) * 10) / 10;
        setTimeout(() => {
          it.shown = document.getElementById('sequence').innerText.replace(/\s+/g, ' ');
        }, 1500);
      }
    }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['data-mode'] }),
  );
};
function judge(name, it, opened = 1) {
  say(name, JSON.stringify(it));
  if (it.opened !== opened) wrong(name, `opened ${it.opened} times`);
  if (it.broke || it.missing || it.odd) wrong(name, 'broke, missing or odd');
  if (it.here === null || it.over) wrong(name, 'is not playing');
  if (it.cuts.some((one) => one.lost)) wrong(name, 'somebody was cut off');
  // The page has to show what was measured independently, and at once.
  const moved = it.cuts.filter((one) => one.moved);
  if (opened === 1 && moved.length !== it.moments.length)
    wrong(name, `says it moved ${moved.length} times, and did ${it.moments.length} times`);
  else if (opened === 1)
    it.moments.forEach((one, at) => {
      if (Math.abs(one.pause - moved[at].gap) > 20) wrong(name, `says ${moved[at].gap} ms, and it was ${one.pause}`);
    });
  // A cut takes longer than 30 messages, so a visitor cannot be in a third machine sooner.
  it.moments.forEach((one, at) => {
    if (at && one.number - it.moments[at - 1].number < 30 && one.number > it.moments[at - 1].number)
      wrong(name, `was in ${one.from} for only ${one.number - it.moments[at - 1].number} messages`);
  });
  for (const one of it.moments)
    if (one.behind) wrong(name, `showed the new machine ${one.behind} messages after her first one`);
}

async function browser() {
  const its = (await import(`${PLAYWRIGHT}/index.mjs`))[kind],
    one = await its.launch();
  const page = async (slow = false) => {
    const context = await one.newContext({
        viewport: { width, height },
        deviceScaleFactor: phone && !slow ? 2 : 1,
        hasTouch: phone,
        ...(VIDEO ? { recordVideo: { dir: VIDEO, size: { width, height } } } : {}),
        ...(phone && kind !== 'firefox' ? { isMobile: true } : {}),
      }),
      it = await context.newPage();
    it.on('pageerror', (error) => wrong('error in the page:', error.message));
    it.on('console', (said) => said.type() === 'error' && say('console:', said.text().slice(0, 200)));
    await it.addInitScript(below);
    await it.addInitScript(eyes);
    // Twenty pages drawn sixty times a second would measure this computer and not the site.
    if (slow)
      await it.addInitScript(() => {
        globalThis.requestAnimationFrame = (draw) => setTimeout(() => draw(performance.now()), 500);
      });
    return it;
  };
  return { page, close: () => one.close() };
}
const inside = (page) => page.waitForFunction(() => eye.inside(), null, { timeout: 90_000 });
const shot = (page, name) => SHOTS && page.screenshot({ path: `${SHOTS}/${name}.png` });

const doings = {
  async visit() {
    const { page, close } = await browser(),
      it = await page(),
      began = Date.now();
    await it.goto(SITE, { timeout: 60_000 });
    say(`page after ${Date.now() - began} ms`);
    await it.waitForTimeout(700);
    await shot(it, `${kind}-${width}-0`);
    await inside(it);
    say(`inside after ${Date.now() - began} ms`);
    await it.evaluate(play, false);
    for (let i = 1; i <= (VIDEO ? 1 : 2); i++) {
      await it.waitForFunction(() => eye.mayCut(), null, { timeout: 60_000 });
      const before = await it.evaluate(() => eye.tale().cuts.length),
        button = await it.evaluate(() => eye.button());
      await shot(it, `${kind}-${width}-${i}a`);
      await (phone && kind !== 'firefox' ? it.tap(button) : it.click(button));
      await it.waitForFunction((n) => eye.tale().cuts.length > n || eye.refused(), before, { timeout: 40_000 });
      await it.waitForTimeout(2500);
      await shot(it, `${kind}-${width}-${i}b`);
      say(await it.evaluate(() => eye.say()));
    }
    await it.evaluate(() => document.querySelector(eye.facts()).click());
    await it.waitForTimeout(400);
    await shot(it, `${kind}-${width}-3`);
    judge('visitor', await it.evaluate(tale));
    await it.context().close(); // Without this the video has no end.
    await close();
  },

  async many() {
    const { page, close } = await browser(),
      all = await Promise.all(Array.from({ length: 20 }, () => page(true)));
    await Promise.all(
      all.map(async (it) => {
        await it.goto(SITE, { timeout: 60_000 });
        await inside(it);
        await it.evaluate(play, true);
      }),
    );
    say('twenty are inside');
    // In a machine that gets no more newcomers, some visitors accept the offer to go to another one. They reconnect,
    // and count as new visitors.
    const went = Array(20).fill(0);
    await Promise.all(
      all.map((it, at) =>
        it.exposeFunction('went', () => {
          went[at]++;
        }),
      ),
    );
    if (process.env.POLITE)
      await Promise.all(
        all.map((it) =>
          it.evaluate(() =>
            setInterval(() => {
              const way = document.querySelector('[data-leave], #leave');
              if (way?.checkVisibility() && Math.random() < 0.15) {
                went();
                way.click();
              }
            }, 1000),
          ),
        ),
      );
    for (const until = Date.now() + seconds * 1000; Date.now() < until; await sleep(5000))
      say(
        JSON.stringify(
          await all[0].evaluate(
            () =>
              eye
                .dish()
                .machines.map((it) => `${'ABCDEFGH'[it.letter]}${it.people}+${it.programs}`)
                .join(' ') + (eye.dish().short ? ' SHORT' : ''),
          ),
        ),
      );
    await shot(all[0], 'many');
    const tales = await Promise.all(all.map((it) => it.evaluate(tale)));
    tales.forEach((it, at) => judge(`visitor ${at + 1}`, it, 1 + went[at]));
    const gaps = tales.flatMap((it) => it.cuts.filter((one) => one.moved).map((one) => one.gap)).sort((a, b) => a - b);
    say(
      `moved ${gaps.length} times, pauses ${gaps[0]} to ${gaps.at(-1)} ms, half below ${gaps[gaps.length >> 1]} ms`,
      JSON.stringify(tales[0].sums),
    );
    const after = tales.flatMap((it) => it.moments.map((one) => one.after ?? 0)).sort((a, b) => a - b),
      usual = tales.map((it) => it.usual).sort((a, b) => a - b);
    say(
      `shown ${after[0]} to ${after.at(-1)} ms after the new machine's first message, half below ${after[after.length >> 1]} ms; nineteen of twenty messages came within ${usual[0]} to ${usual.at(-1)} ms`,
    );
    // All visitors in the machines are these pages, unless the site has other visitors too.
    say('people', Math.max(...tales.map((it) => it.people)), 'on', tales.length, 'pages');
    await close();
  },

  async frantic() {
    const { page, close } = await browser(),
      calm = [await page(true), await page(true)],
      it = await page();
    for (const one of [...calm, it]) {
      await one.goto(SITE, { timeout: 60_000 });
      await inside(one);
    }
    for (const one of calm) await one.evaluate(play, false);
    await it.evaluate(play, true);
    await it.evaluate(() => {
      let presses = 0;
      globalThis.pressed = () => presses;
      globalThis.pressing = setInterval(() => {
        for (let i = 0; i < 5; i++) {
          const all = [...document.querySelectorAll('button')].filter(
              (one) => !['drop', 'reconnect', 'leave', 'retry'].includes(one.id) || Math.random() < 0.004,
            ),
            one = all[Math.floor(Math.random() * all.length)];
          if (one.id !== 'native' && one.id !== 'copy') one.click();
          presses++;
          amoeba.cut();
          dispatchEvent(
            new KeyboardEvent('keydown', {
              key: ['ArrowUp', 'ArrowLeft', 'Enter', 'Escape', ' ', 'm', 'h'][presses % 7],
            }),
          );
        }
        dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowUp' }));
        dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowLeft' }));
      }, 10);
    });
    await sleep(seconds * 1000);
    await shot(it, 'frantic');
    const end = await it.evaluate(tale);
    say('frantic', await it.evaluate(() => pressed()), 'presses', JSON.stringify(end));
    if (end.broke) wrong('the frantic one was cut off without wanting it');
    // Whatever was pressed, the page has to play again once the pressing stops.
    await it.evaluate(() => clearInterval(pressing));
    const stopped = Date.now();
    let plays = false;
    while (!plays && Date.now() - stopped < 15_000) {
      await sleep(200);
      plays = await it.evaluate(() => {
        return amoeba.me.ws?.readyState === 1 && eye.dish().machines.length > 0;
      });
    }
    if (plays) say('plays again', Date.now() - stopped, 'ms after the last press');
    else wrong('the frantic page does not come back');
    for (const [at, one] of calm.entries()) judge(`calm ${at + 1}`, await one.evaluate(tale));
    await close();
  },

  async lost() {
    const { page, close } = await browser(),
      it = await page();
    await it.goto(SITE, { timeout: 60_000 });
    await inside(it);
    await it.evaluate(play, false);
    await sleep(6000);
    say('off');
    execSync(OFF);
    for (let i = 1; i <= 5; i++) {
      await sleep(2000);
      say(await it.evaluate(() => eye.say()));
      if (i === 4) await shot(it, 'lost');
    }
    execSync(ON);
    say('on');
    const back = Date.now(),
      heard = await it.evaluate(() => eye.tale().heard);
    await it.waitForFunction((n) => eye.tale().heard > n + 5 || eye.tale().opened > 1, heard, { timeout: 60_000 });
    say(`heard again ${Date.now() - back} ms after the network was back`);
    await sleep(6000);
    await shot(it, 'lost-after');
    judge('visitor', await it.evaluate(tale));
    await close();
  },

  async rude() {
    const { host } = new URL(SITE);
    // Like the page, this reports a visitor and then waits for a machine, because the case needs one.
    await fetch(new URL('/come', SITE), { method: 'POST' });
    for (
      const until = Date.now() + 60_000;
      (await (await fetch(new URL('/now', SITE))).json()).phase !== 'open';
      await sleep(500)
    )
      if (Date.now() > until) throw new Error('no machine within a minute');
    const call = (more = '', path = '/play') =>
      new Promise((done) => {
        const it = { status: null, code: null, bytes: 0, ended: false },
          socket = connect({ host, port: 443, servername: host, ALPNProtocols: ['http/1.1'] }, () =>
            socket.write(
              `GET ${path} HTTP/1.1\r\nHost: ${host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n${more}\r\n`,
            ),
          );
        it.socket = socket;
        socket.on('error', () => {});
        socket.on('close', () => {
          it.ended = true;
        });
        socket.on('data', (bytes) => {
          if (it.status === null) {
            it.status = Number(bytes.toString('latin1', 9, 12));
            setTimeout(() => done(it), 700);
          }
          it.bytes += bytes.length;
          const at = bytes.indexOf(Buffer.from([0x88]));
          if (at >= 0 && bytes.length >= at + 4 && bytes[at + 1] < 126 && at + 2 + bytes[at + 1] === bytes.length)
            it.code = bytes.readUInt16BE(at + 2);
        });
        setTimeout(() => done(it), 10_000);
      });
    const calm = await call();
    say('calm', calm.status);
    const elsewhere = await call('Origin: https://example.org\r\n');
    say("another site's page", elsewhere.status);
    if (elsewhere.status === 101) wrong("another site's page may use the places");
    for (const [name, bytes] of [
      [
        'a frame of 60,000 bytes',
        Buffer.concat([Buffer.from([0x82, 0xfe, 0xea, 0x60, 0, 0, 0, 0]), Buffer.alloc(60_000)]),
      ],
      ['a frame in pieces', Buffer.from([0x02, 0x82, 0, 0, 0, 0, 1, 1])],
      ['no mask', Buffer.from([0x82, 2, 1, 1])],
      ['noise', randomBytes(5000)],
    ]) {
      const it = await call();
      it.socket.write(bytes);
      await sleep(1200);
      say(name, 'ended', it.ended, 'code', it.code);
      if (!it.ended && it.code === null) wrong(name, 'was not hung up on');
      it.socket.destroy();
    }
    const crowd = await Promise.all(
      Array.from({ length: 40 }, (_, at) =>
        call(`X-Real-IP: 10.1.1.${at}\r\nX-Forwarded-For: 10.1.1.${at}\r\nCF-Connecting-IP: 10.1.1.${at}\r\n`),
      ),
    );
    await sleep(6000);
    const stay = crowd.filter((it) => !it.ended && it.code === null).length;
    say(`forty with forged addresses at once: ${stay} stay`);
    if (stay > 24) wrong('a visitor can pretend to be many addresses');
    const before = calm.bytes;
    await sleep(1500);
    if (calm.ended || calm.bytes === before) wrong('the calm one was cut off');
    for (const it of [...crowd, calm]) it.socket.destroy();
  },

  /** Every state that local.mjs can produce: checks what the page says in it, and takes a screenshot. */
  async states() {
    const { page, close } = await browser(),
      it = await page(),
      order = (name) => fetch(`${LOCAL}/${name}`).then((answer) => answer.text());
    const until = (test, given, timeout = 30_000) => it.waitForFunction(test, given, { timeout }),
      mode = (...all) => until((some) => some.includes(eye.mode()), all),
      still = () => it.evaluate(() => clearInterval(globalThis.playing));
    const swim = () => it.evaluate(play, false),
      read = () => it.evaluate(() => eye.say());
    /** Presses the button as soon as possible, and waits until the page is in one of these modes. */
    const press = async (...then) => {
      await until(() => eye.mayCut());
      await (phone && kind !== 'firefox' ? it.tap('#split') : it.click('#split'));
      if (then.length) await mode(...then);
    };
    const see = async (name, ...words) => {
      const said = await read();
      await shot(it, `${width}-${name}`);
      const missing = words.filter((one) => (one instanceof RegExp ? !one.test(said) : !said.includes(one)));
      if (missing.length) wrong(name, 'does not say', missing.join(', '), ':', said);
      else say(name.padEnd(10), said);
    };
    const back = async () => {
      await order('again');
      await it.goto(SITE);
      await inside(it);
      await swim();
    };
    const cut = async () => {
      await press('result');
      await it.waitForTimeout(1500);
    };
    const all = {
      async waking() {
        await order('again');
        await it.goto(SITE);
        await until(() => eye.say().includes('Starting machine A'));
        await see('waking', 'The server was asleep', 's since you arrived');
        await inside(it);
      },
      async play() {
        await back();
        await it.waitForTimeout(700);
        await see('play', 'Eat the stars!', 'Connected');
      },
      async ready() {
        await back();
        await until(() => eye.mayCut());
        await it.waitForTimeout(300);
        await see('ready', 'It’s full!');
      },
      async cut() {
        // A screenshot takes about as long as the silence, so copying and silence each get a cut of their own.
        await back();
        await press('copying');
        await it.waitForTimeout(500);
        await see('copying', 'Copying A…', 'Copying memory to B.');
        await mode('result');
        await back();
        await order('long');
        await press('silence');
        await it.waitForTimeout(300);
        await see('silence', 'It’s splitting!', /No messages for [01]\.\d\d s/, 'Quiet');
        await mode('result');
        await it.waitForTimeout(1500);
        await see(
          'moved',
          'You moved from A to B!',
          'Same connection. No messages missed.',
          /A · #\d+ [23]\.\d\d s pause B · #\d+/,
        );
        await it.click('#proof');
        await it.waitForTimeout(400);
        await shot(it, `${width}-proof`);
        await it.click('#burst');
        await until(() => document.getElementById('testResult').innerText.includes('in order and each once'));
        say(await it.evaluate(() => document.getElementById('testResult').innerText));
        await it.evaluate(() => {
          document.getElementById('sheetBody').scrollTop = 9999;
        });
        await shot(it, `${width}-proof2`);
        await it.click('#close');
        await it.click('#again');
        await mode('play', 'ready');
        await it.click('#machine');
        await it.waitForTimeout(300);
        await shot(it, `${width}-machines`);
        await it.click('#close');
      },
      /** A visitor far away. The silence is hardly longer than the usual pauses, but the page has to show it. */
      async far() {
        await back();
        await order('far');
        await it.waitForTimeout(4000);
        await it.evaluate(() => {
          globalThis.said = [];
          new MutationObserver(() => {
            const now = `${eye.mode()}: ${document.getElementById('goalText').innerText}`;
            if (now !== said.at(-1)) said.push(now);
          }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
        });
        await cut();
        await see('far', 'You moved from A to B!', 'No messages missed.');
        const said = await it.evaluate(() => said.filter((one) => one.startsWith('silence'))),
          held = said.at(-1)?.match(/([\d.]+) s without a message/),
          told = await it.evaluate(() => amoeba.history[0].edge.pauseMs);
        say('the last of', said.length, 'silences shown:', said.at(-1), '; measured', Math.round(told));
        // The length that the page shows at the end of the silence has to be the measured one. Here the first bunch
        // already contains messages of the new machine, so mostly no such length is shown.
        if (!said.length || (held && Math.abs(held[1] * 1000 - told) > 10)) wrong('far', said.at(-1), told);
      },
      /** The canvas gets another size when a phone's address bar slides away or a text on the page changes. That
       * empties the canvas. A visitor must never see it empty. */
      async size() {
        await back();
        await it.waitForTimeout(500);
        await it.evaluate(() => {
          const canvas = document.getElementById('arena'),
            pen = canvas.getContext('2d');
          globalThis.sizes = [];
          globalThis.full = () =>
            [
              [0.5, 0.5],
              [0.3, 0.5],
              [0.7, 0.5],
              [0.5, 0.4],
            ].some(([x, y]) => pen.getImageData(canvas.width * x, canvas.height * y, 1, 1).data[3] > 0);
          // This observer runs after the page's own, just before the browser shows the frame.
          new ResizeObserver(() => sizes.push(full())).observe(canvas);
        });
        // The code that sets the size has to paint the canvas again right away.
        await it.evaluate(() => {
          const canvas = document.getElementById('arena'),
            width = Object.getOwnPropertyDescriptor(HTMLCanvasElement.prototype, 'width');
          Object.defineProperty(canvas, 'width', {
            get: () => width.get.call(canvas),
            set: (to) => {
              width.set.call(canvas, to);
              queueMicrotask(() => sizes.push(full()));
            },
          });
        });
        await press('copying');
        await mode('result');
        await it.waitForTimeout(300);
        for (let i = 0; i < 10; i++) {
          await it.setViewportSize({ width, height: height - 60 * (1 - (i % 2)) });
          await it.waitForTimeout(80);
        }
        const sizes = await it.evaluate(() => globalThis.sizes);
        say('other sizes:', sizes.length, '; empty:', sizes.filter((full) => !full).length);
        if (sizes.length < 3 || sizes.some((full) => !full)) wrong('size', JSON.stringify(sizes));
      },
      async stay() {
        await back();
        await order('friend');
        await order('stay');
        await press('result');
        await it.waitForTimeout(1500);
        await see(
          'stayed',
          'You stayed in A!',
          'Others moved to B. You’re still connected.',
          /A · #\d+ 0\.\d\d s pause A · #\d+/,
        );
      },
      async friend() {
        await back();
        await order('friend');
        await still();
        await mode('copying');
        await it.waitForTimeout(600);
        await see('friend', 'Someone else made the cut!', /\w+ is splitting A\./);
        await mode('result');
      },
      async lost() {
        await back();
        await order('lost');
        await cut();
        await see('lost', 'You moved from A to B!', '1 connection lost in the split. You’re still connected.');
      },
      async slow() {
        await back();
        await order('slow');
        await press('copying');
        await until(() => eye.say().includes('Still copying.'));
        await see('slow', 'Copying A…', 'It’s slower than usual.');
        await mode('result');
      },
      async refuse() {
        for (const [name, words] of [
          ['refuse', 'The disk was too slow.'],
          ['room', 'The server is out of room.'],
          ['alone', 'You need company.'],
          ['other', 'The split was called off.'],
        ]) {
          await back();
          await order(name);
          await press('refused');
          await it.waitForTimeout(300);
          await see(name, words, 'Nobody moved.', 'Try again');
        }
      },
      async next() {
        await back();
        await until(() => eye.mayCut());
        await order('next');
        await it.waitForTimeout(400);
        await press('next');
        await it.waitForTimeout(300);
        await see('next', 'Yours is next!', 'Machine C is splitting first.');
        await mode('result');
      },
      async eight() {
        await back();
        await order('eight');
        await press('limit');
        await it.waitForTimeout(300);
        await see('limit', 'All eight', 'No room for a split', 'Waiting for a free machine.');
      },
      /** A frame has to show a single moment. Here every reading of the clock is 20 ms later than the one before, as if
       * the page were very slow. The parts of a frame must not contradict each other, and the page has to go on
       * drawing. */
      async moment() {
        await back();
        await order('eight');
        await press('limit');
        const odd = await it.evaluate(async () => {
          const real = performance.now.bind(performance);
          let more = 0,
            step = 20,
            odd = 0,
            tried = 0;
          performance.now = () => real() + (more += step);
          // A request for a cut turns into waiting for a free machine 1.5 s after it was made. Every frame here is
          // computed around that moment.
          for (; tried < 100 && amoeba.asked; tried++) {
            amoeba.asked.at = performance.timeOrigin + performance.now() - 1500 + (tried % 10) * 20;
            try {
              const now = amoeba.frame();
              if (now.phase === 'copying' && !now.cut) odd++;
            } catch {
              odd++;
            }
            await new Promise((go) => setTimeout(go, 4));
          }
          step = 0;
          await new Promise((go) => setTimeout(go, 500));
          const from = amoeba.drawn;
          await new Promise((go) => setTimeout(go, 1000));
          return { tried, odd, drawn: amoeba.drawn - from };
        });
        say(
          'pictures that contradict themselves:',
          odd.odd,
          'of',
          odd.tried,
          '; drawn in the second after it:',
          odd.drawn,
        );
        if (odd.tried < 100 || odd.odd || !(odd.drawn > 5)) wrong('moment', JSON.stringify(odd));
      },
      async last() {
        await back();
        await order('last');
        await until(() => eye.say().includes('No newcomers here'));
        await see('last', 'A closes when its last player leaves.', 'Go to another machine');
        await it.click('#notice .plain');
        await mode('last');
        await it.waitForTimeout(300);
        await see('last-full', 'No more splits here.', 'This machine won’t split again.');
      },
      async soon() {
        await back();
        await still();
        await order('soon');
        await until(() => eye.say().includes('Closing soon'));
        await see('soon', /It closes at \d+:\d\d/);
        await it.click('#notice .plain');
        await it.waitForTimeout(200);
        if (await it.evaluate(() => eye.mode() === 'play')) await see('soon-after', /Closes at \d+:\d\d/);
      },
      async quiet() {
        await back();
        await order('quiet');
        await mode('quiet');
        await see('quiet', 'It’s gone quiet.', /No messages for \d/);
        await until(() => eye.say().includes('Hang up and dial again'));
        await see('quiet-long', 'It isn’t a split.');
        await mode('play', 'ready');
        const { opened, missing } = await it.evaluate(tale);
        if (opened !== 1 || missing) wrong('quiet', opened, missing);
      },
      async held() {
        await back();
        await order('held');
        await mode('held');
        await it.waitForTimeout(200);
        await see('held', 'Your machine was closed', 'held from your address', 'on purpose');
        await it.click('#retry');
        await inside(it);
        say('and back', JSON.stringify(await it.evaluate(() => [eye.tale().opened, eye.tale().broke])));
      },
      async full() {
        for (const [name, words] of [
          ['full', 'Every place is taken.'],
          ['many', 'as many visitors from your address'],
        ]) {
          await back();
          await order(name);
          await it.waitForTimeout(400);
          if (name === 'many') {
            await order('friend');
            await it.waitForTimeout(400);
          }
          await it.goto(SITE);
          await until(() => eye.say().includes('No room right now'));
          await see(name, words, 'Try again');
        }
      },
      async gone() {
        await back();
        await order('gone');
        await mode('broke');
        await it.waitForTimeout(200);
        await see('broke', 'Your connection broke', 'it’s our fault');
        await until(() => eye.say().includes('Cleaning up'));
        await see('gone', 'Everyone in it was cut off', 's since we called again');
        await inside(it);
        const { opened, broke } = await it.evaluate(tale);
        say('and back', opened, broke);
        if (opened !== 2 || broke !== 1) wrong('gone', opened, broke);
        if (/→|Stayed|moved/.test(await read())) wrong('gone', 'still speaks of the last cut');
        await see('gone-back', 'Connected');
      },
      async deaf() {
        await back();
        await cut();
        await order('deaf');
        await mode('waking');
        await until(() => eye.say().includes('No answer yet'));
        await see('deaf', 'We keep trying.');
        await inside(it);
        await see('deaf-back', 'Message stream');
      },
      async network() {
        await back();
        const net = (on) =>
          it.evaluate((is) => {
            Object.defineProperty(navigator, 'onLine', { value: is, configurable: true });
            dispatchEvent(new Event(is ? 'online' : 'offline'));
          }, on);
        await net(false);
        await order('again');
        await mode('network');
        await it.waitForTimeout(200);
        await see('network', 'Your network went away', 'Reconnect');
        await net(true);
        await inside(it);
        say('and back by itself');
      },
      async close() {
        await back();
        await order('close');
        await mode('ended');
        await it.waitForTimeout(200);
        await see('ended', 'on purpose', 'hours are over');
        await mode('closed');
        await it.waitForTimeout(200);
        await see('closed', 'Closed for today', /opens again .* local time/, /Opens in/);
      },
      async money() {
        await back();
        await order('money');
        await mode('money');
        await it.waitForTimeout(200);
        await see('money', 'Closed for now', 'used up');
      },
      async idle() {
        await order('idle');
        await it.goto(SITE);
        await inside(it);
        await until(() => eye.say().includes('Are you still there?'));
        await see('idle', /your place is free in \d+ s/);
        await it.mouse.move(width / 2, height / 2);
        await it.waitForTimeout(300);
        if ((await read()).includes('still there')) wrong('idle', 'still asks');
        await mode('idle').catch(() => {});
        await until(() => eye.mode() === 'idle', null, 80_000);
        await see('idle-gone', 'You were idle', 'Join again');
      },
      async late() {
        await order('again');
        await order('never');
        await it.goto(SITE);
        await until(() => eye.mode() === 'late', null, 170_000);
        await see('late', 'This is taking too long', 'Try again');
      },
      async sheets() {
        await back();
        for (const name of ['about', 'share']) {
          await it.click(`#${name}`);
          await it.waitForTimeout(300);
          await shot(it, `${width}-${name}`);
          await it.click('#close');
        }
      },
    };
    for (const name of process.argv[4]?.split(',') ?? Object.keys(all)) {
      say('--', name);
      await all[name]().catch((error) => wrong(name, error.message.split('\n')[0]));
    }
    await close();
  },
};
await doings[what]();
say(bad ? `${bad} WRONG` : 'all well');
process.exit(bad ? 1 : 0);
