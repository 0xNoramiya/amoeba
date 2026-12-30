// SPDX-License-Identifier: Apache-2.0
import { Arena, fitCanvas } from './arena.js';
import { paints, ink, circle } from './art.js';
import { icon, drawIcons, doodles, pointerArt } from './icons.js';
import { effect, toggleSound } from './sound.js';
import { mountSheets } from './sheets.js';
import { instructions, refusal } from './words.js';

// The numbers received between the two messages that are shown. Without them it would look as if some were missing.
function between({ before, after, missing }) {
  const [from, to] = [before.number + 1, after.number - 1];
  return missing || to < from ? '' : ', #' + (from === to ? from : from + ' to #' + to) + ' between';
}

const $ = (id) => document.getElementById(id);
const text = (id, value) => {
  if ($(id).textContent !== value) $(id).textContent = value;
};
const title = (el, value) => {
  if (el.innerHTML !== value) el.innerHTML = value;
};
const live = ['playing', 'silence', 'copying'];
const touch = matchMedia('(pointer:coarse)');
const minimal = matchMedia('(prefers-reduced-motion:reduce)');
const leftToEat = (s) => s.world.capacity - s.world.eaten;
const plural = (n, noun) => n + ' ' + noun + (n === 1 ? '' : 's');
const hour = (n) => new Date(n).toLocaleTimeString('en', { hour: 'numeric', minute: '2-digit' });
const seconds = (ms) => (ms / 1000).toFixed(2) + ' s';
const timeAt = (n) =>
  new Date(n).toLocaleString('en', {
    weekday: 'short',
    hour: 'numeric',
    minute: '2-digit',
    second: '2-digit',
  });
function getMode(s) {
  if (s.phase === 'silence') return s.cut ? 'silence' : 'quiet';
  if (s.phase !== 'playing') return s.phase;
  if (s.outcome && !s.outcome.refused) return 'result';
  if (s.outcome?.refused) return 'refused';
  if (s.waiting) return s.waiting.for === 'room' ? 'limit' : 'next';
  if (leftToEat(s) > 0) return 'play';
  return isLast(s) ? 'last' : 'ready';
}
// Whether the visitor's machine is closing to make room, because eight machines are the most. It gets no more newcomers
// and isn't split again.
const isLast = (s) => s.machines.some((m) => m.id === s.world.machine && m.closing);
export function mountAmoeba(sendAction) {
  drawIcons();
  $('decor').innerHTML = doodles;
  $('pointerArt').innerHTML = pointerArt;
  const arena = new Arena($('arena'));
  const sheets = mountSheets(sendAction);
  let state,
    mode,
    banner = '',
    lastId,
    prevOpen,
    prevLost = 0,
    noted = '',
    dismissed = '',
    spoken = '',
    trace,
    lastRender = 0,
    pointerId,
    wasKeyboard = false;
  const pressed = new Set();
  const observer = new ResizeObserver(() => {
    trace = fitCanvas($('trace'));
  });
  observer.observe($('trace'));
  const say = (value) => {
    if (value !== spoken) {
      $('live').textContent = value;
      spoken = value;
    }
  };
  function hintCopy(s) {
    const who = s.cut?.by;
    switch (mode) {
      case 'refused':
        return 'Still here!<br><em>Try again.</em>';
      case 'ready':
        return 'It’s full!<br><em>Split it in two!</em>';
      case 'limit':
        return 'All eight <br><em>are busy!</em>';
      case 'next':
        return 'Almost there!<br><em>Yours is next!</em>';
      case 'last':
        return 'Keep swimming!<br><em>No more splits here.</em>';
      case 'quiet':
        return 'Hold on…<br><em>It’s gone quiet.</em>';
      case 'copying':
        return (
          (who === 'You' ? 'Keep swimming!' : 'Someone else <br>made the cut!') +
          '<br><em>' +
          (s.cut.to ? 'Copying ' + s.cut.from + '…' : 'One moment…') +
          '</em>'
        );
      case 'silence':
        return 'Hold on…<br><em>It’s splitting!</em>';
      default:
        return (
          (wasKeyboard ? 'Arrows to swim.' : touch.matches ? 'Tap to swim.' : 'Move to swim.') +
          '<br><em>Eat the stars!</em>'
        );
    }
  }
  function renderMode(s, previous) {
    const liveGame = live.includes(s.phase),
      result = mode === 'result',
      incoming = mode === 'waking';
    $('app').dataset.mode = mode;
    $('hints').hidden = $('goal').hidden = $('machine').hidden = $('population').hidden = !liveGame || result;
    $('gate').hidden = liveGame || incoming;
    $('playfield').hidden = !liveGame && !incoming;
    $('arena').tabIndex = liveGame ? 0 : -1;
    $('announcement').hidden = !result && !incoming;
    $('result').hidden = !result;
    $('pointerArt').hidden = mode !== 'play';
    $('hints').querySelector('.swash').style.visibility = [
      'copying',
      'silence',
      'quiet',
      'limit',
      'next',
      'last',
    ].includes(mode)
      ? 'hidden'
      : '';
    $('split').setAttribute('aria-disabled', String(mode !== 'ready' && mode !== 'refused'));
    $('split').setAttribute('aria-keyshortcuts', 'Space');
    $('split').querySelector('i').innerHTML = icon(mode === 'refused' ? 'redo' : 'scissors');
    text(
      'splitLabel',
      { copying: 'Splitting…', silence: 'Splitting…', refused: 'Try again', limit: 'Waiting…', next: 'Waiting…' }[
        mode
      ] || 'Split machine',
    );
    title($('hint'), hintCopy(s));
    $('goalText').innerHTML =
      mode === 'ready' && !touch.matches
        ? 'or press <kbd>Space</kbd>'
        : mode === 'limit'
          ? 'Waiting for a free machine.'
          : mode === 'next'
            ? 'Machine ' + s.waiting.machine + ' is splitting first.'
            : mode === 'play' && s.closes
              ? 'Closes at ' + hour(s.closes) + '.'
              : '';
    if (result) {
      const o = s.outcome,
        { edge } = o;
      const story = o.moved ? 'You moved from ' + o.from + ' to ' + o.to + '!' : 'You stayed in ' + o.from + '!';
      const letter = (id) => '<b data-letter="' + id + '">' + id + '</b>';
      $('headline').innerHTML = o.moved
        ? 'You moved from <span>' + letter(o.from) + ' to ' + letter(o.to) + '!</span>'
        : 'You stayed in ' + letter(o.from) + '!';
      const continuous =
        edge && edge.opens === s.connection.opens && s.connection.openedAt <= edge.before.at && edge.missing === 0;
      const detail = o.lost
        ? plural(o.lost, 'connection') + ' lost in the split. You’re still connected.'
        : continuous
          ? o.moved
            ? 'Same connection. No messages missed.'
            : 'Others moved to ' + (o.to || 'another machine') + '. You’re still connected.'
          : 'Check the messages across the split.';
      text('explain', detail);
      $('announcement').classList.toggle('warning', o.lost > 0);
      if (o.lost && !prevLost && previous === mode) effect('error');
      prevLost = o.lost;
      $('sequence').innerHTML = edge
        ? `<span>${edge.before.machine} · #${edge.before.number}</span><b>${seconds(edge.pauseMs)} pause${between(edge)}</b><span>${edge.after.machine} · #${edge.after.number}</span>`
        : '';
      if (edge) {
        $('sequence').firstElementChild.style.borderColor = paints[edge.before.machine][1];
        $('sequence').lastElementChild.style.borderColor = paints[edge.after.machine][1];
      }
      say(story + ' ' + detail);
    }
    if (incoming) $('announcement').classList.toggle('warning', !!s.startup.at(-1).bad);
    if (!$('gate').hidden) {
      const [heading, sentence, action] = instructions[mode];
      const description = s.reason ? s.reason + ' ' + sentence : sentence;
      $('gateArt').innerHTML = '<img src="favicon.svg" alt="">';
      $('gate').querySelector('h2').textContent = heading;
      $('gate').querySelector('p').textContent = s.availableAt
        ? description + ' ' + timeAt(s.availableAt) + ' local time.'
        : description;
      $('retry').textContent = action;
      $('retry').disabled = false;
      say(heading + '. ' + description);
    }
    if (previous && previous !== mode) {
      if (mode === 'ready') say('Machine full. Press Space to split it.');
      if (mode === 'copying') say(s.cut.by + ' asked to split ' + s.cut.from + '. Copying its memory. Keep swimming.');
      if (mode === 'silence' || mode === 'quiet') say('Waiting for messages to resume.');
      effect(mode === 'refused' || s.outcome?.lost ? 'error' : mode);
    }
    if (!liveGame) pressed.clear();
    arena.resize();
  }
  // The notice beside the game. The first one that applies is shown, until it is dismissed.
  function noticeFor(s) {
    if (!live.includes(s.phase)) return null;
    if (mode === 'limit')
      return [
        'limit',
        'No room for a split',
        s.machines.every((m) => m.humans)
          ? 'All eight machines have people in them. Keep swimming while we wait.'
          : 'A machine is closing. Yours splits when it’s gone.',
      ];
    if (mode === 'refused') return ['refused', ...refusal(s.outcome)];
    if (s.idleUntil) {
      const left = Math.max(0, Math.ceil((s.idleUntil - s.now) / 1000));
      return ['idle', 'Are you still there?', 'Swim a little, or your place is free in ' + left + ' s.'];
    }
    const silent = s.phase === 'silence' ? s.silence.ms : 0;
    if (silent > 4000)
      return [
        'quiet',
        'Nothing is coming in.',
        (s.cut ? 'No split takes this long.' : 'It isn’t a split.') + ' If it comes back, you keep this connection.',
        silent > 8000 && 'Hang up and dial again',
      ];
    if (mode === 'result') return null;
    if (isLast(s))
      return [
        'last',
        'No newcomers here',
        s.world.machine + ' closes when its last player leaves. Stay as long as you like.',
        'Go to another machine',
      ];
    if (s.closes)
      return ['closes', 'Closing soon', 'The server has a limit for each day. It closes at ' + hour(s.closes) + '.'];
    return null;
  }
  function notice(s) {
    const it = noticeFor(s),
      [key, heading, description, leave] = it || [''];
    if (key !== noted) {
      noted = key;
      dismissed = '';
      if (it) say(heading + ' ' + description);
    }
    const el = $('notice');
    el.hidden = !it || dismissed === key;
    if (el.hidden) return;
    const words = el.querySelector('p');
    if (el.querySelector('strong').textContent !== heading) el.querySelector('strong').textContent = heading;
    if (words.textContent !== description) words.textContent = description;
    $('leave').hidden = !leave;
    if (leave) text('leave', leave);
  }
  function renderWorld(s) {
    const { world: w, connection: line } = s;
    const changed = line?.openedAt !== prevOpen;
    const previous = mode;
    mode = getMode(s);
    if (changed || mode !== previous || lastId !== s.phaseAt) {
      renderMode(s, previous);
      lastId = s.phaseAt;
    }
    notice(s);
    if (live.includes(s.phase) && arena.update(s, changed)) {
      effect('eat');
      if (mode === 'play') say(w.eaten + ' of ' + w.capacity + ' stars');
    }
    prevOpen = line?.openedAt;
    if (mode === 'waking') {
      text('headline', s.startup.at(-1).label + '…');
      const { note } = s.startup.at(-1);
      text(
        'explain',
        (note ? note + ' ' : '') +
          seconds(s.now - s.startup[0].at) +
          (s.again ? ' since we called again' : ' since you arrived'),
      );
    }
    if (s.availableAt) {
      const wait = Math.max(0, Math.ceil((s.availableAt - s.now) / 1000));
      $('retry').disabled = wait > 0;
      const remaining =
        wait >= 3600
          ? Math.floor(wait / 3600) + ' h ' + (Math.floor(wait / 60) % 60) + ' min'
          : Math.floor(wait / 60) + ':' + String(wait % 60).padStart(2, '0');
      text('retry', wait ? 'Opens in ' + remaining : 'Join now');
    }
    if (!live.includes(s.phase)) return;
    text('machineName', 'Machine ' + w.machine);
    const bots = w.players.filter((p) => p.bot).length;
    const here = { bots, humans: w.players.length - bots };
    const label = here.humans + '-' + here.bots;
    if ($('population').dataset.count !== label) {
      $('population').dataset.count = label;
      $('population').innerHTML =
        icon('person') + plural(here.humans, 'player') + '<b></b>' + icon('bot') + plural(here.bots, 'bot');
    }
    const meter = $('meter');
    // With many people a machine needs up to 84 stars. The meter keeps its width, so each part then stands for several
    // stars.
    const parts = w.capacity > 24 ? 12 : w.capacity;
    if (meter.childElementCount !== parts) meter.innerHTML = '<span></span>'.repeat(parts);
    if (meter.getAttribute('aria-valuemax') !== String(w.capacity)) {
      meter.setAttribute('aria-valuemin', 0);
      meter.setAttribute('aria-valuemax', w.capacity);
    }
    if (meter.getAttribute('aria-valuenow') !== String(w.eaten)) {
      if (!changed && !minimal.matches && w.eaten > 0) {
        document
          .querySelector('.score i')
          .animate(
            [
              { transform: 'rotate(-13deg)' },
              { transform: 'rotate(12deg) scale(1.22)' },
              { transform: 'rotate(-13deg)' },
            ],
            { duration: 270 },
          );
      }
      meter.setAttribute('aria-valuenow', w.eaten);
      Array.from(meter.children).forEach((el, i) =>
        el.classList.toggle('filled', (i + 1) / parts <= w.eaten / w.capacity),
      );
    }
    text('eaten', String(w.eaten));
    text('capacity', String(w.capacity));
    if (mode === 'copying')
      text(
        'goalText',
        s.cut.slow
          ? 'Still copying. It’s slower than usual.'
          : s.cut.by !== 'You'
            ? s.cut.by + ' is splitting ' + s.cut.from + '.'
            : s.cut.to
              ? 'Copying memory to ' + s.cut.to + '.'
              : 'Asking for the split…',
      );
    if (mode === 'last') text('goalText', 'This machine won’t split again.');
    if (mode === 'silence' || mode === 'quiet')
      text(
        'goalText',
        s.silence.over ? seconds(s.silence.ms) + ' without a message' : 'No messages for ' + seconds(s.silence.ms),
      );
  }
  function connection(s) {
    const line = s.connection;
    const connected = live.includes(s.phase);
    const waiting = s.phase === 'silence' && !s.silence.over;
    const hasLine = !!line && line.latest.length;
    const current = hasLine && line.latest.at(-1);
    const last = line?.lastGap;
    const parts = [
      connected ? (waiting ? 'Quiet' : 'Connected') : s.phase === 'waking' ? 'Starting' : 'Offline',
      line?.opens,
      line?.missing,
      s.phase,
      last?.after.number,
    ];
    const key = parts.join('-');
    if (key !== banner) {
      banner = key;
      text('linkState', parts[0]);
      $('light').className = waiting ? 'quiet' : connected ? '' : 'off';
      $('stats').innerHTML = line
        ? `<div><strong>${line.opens - 1}</strong> reconnect${line.opens === 2 ? '' : 's'}</div><div class="${line.missing ? 'bad' : ''}"><strong>${line.missing}</strong> missed</div>`
        : '';
      const route =
        last &&
        (last.before.machine === last.after.machine
          ? 'Stayed in ' + last.after.machine
          : last.before.machine + ' → ' + last.after.machine);
      text('lastCut', last ? route + ' · ' + seconds(last.pauseMs) + ' pause' : hasLine ? 'Message stream' : '');
    }
    text('message', hasLine ? current.machine + ' · #' + current.number : '');
    if (!trace) return;
    const { c, w, h } = trace;
    c.clearRect(0, 0, w, h);
    if (!hasLine) return;
    const base = h - 7;
    const scale = Math.min(0.165, w / 3050);
    const xOf = (m) => w - 6 - ((connected ? s.now : current.at) - m.at) * scale;
    c.beginPath();
    c.moveTo(2, base);
    c.lineTo(w - 3, base);
    c.lineWidth = 2;
    c.strokeStyle = ink;
    c.stroke();
    for (let i = line.latest.length - 1; i >= 0; i--) {
      const m = line.latest[i],
        x = xOf(m);
      if (x < 1) break;
      const delta = i > 0 ? m.at - line.latest[i - 1].at : null;
      const height = delta ? Math.min(23, 4 + delta * 0.21) : 11;
      c.strokeStyle = paints[m.machine][2];
      c.beginPath();
      c.lineWidth = Math.min(3, scale * 27);
      c.moveTo(x, base - 3);
      c.lineTo(x, base - height);
      c.stroke();
      if (m.number === last?.after.number || m.number === last?.before.number)
        circle(c, x, base, 4, paints[m.machine][0], ink, 1.6);
    }
    circle(c, w - 4, base, 4, ink);
  }
  function tick(t) {
    requestAnimationFrame(tick);
    const s = state;
    if (s && !document.hidden && t - lastRender >= (s.world?.players.length > 30 ? 31 : 15)) {
      lastRender = t;
      if (pressed.size && !$('sheet').open && ['playing', 'copying'].includes(s.phase)) {
        const dx = +(pressed.has('ArrowRight') || pressed.has('d')) - (pressed.has('ArrowLeft') || pressed.has('a'));
        const dy = +(pressed.has('ArrowDown') || pressed.has('s')) - (pressed.has('ArrowUp') || pressed.has('w'));
        const p = s.world.players.find((p) => p.id === s.world.you);
        // The target is far enough ahead that the player never reaches it before the machine gets the next one.
        if (p) sendAction({ type: 'swim', x: p.x + dx * 0.42, y: p.y + dy * 0.42 });
      }
      if (!$('playfield').hidden) arena.paint(s, minimal.matches);
    }
  }
  requestAnimationFrame(tick);
  function split() {
    if (mode === 'ready' || mode === 'refused') {
      sendAction({ type: 'split' });
      return;
    }
    if (mode === 'play') {
      const remaining = leftToEat(state);
      text('goalText', 'Eat ' + remaining + ' more ' + (remaining === 1 ? 'star' : 'stars') + ' to split.');
      clearTimeout(split.timer);
      split.timer = setTimeout(() => {
        if (mode === 'play') text('goalText', '');
      }, 2050);
      say($('goalText').textContent);
    }
  }
  $('split').onclick = split;
  $('again').onclick = () => {
    sendAction({ type: 'dismiss' });
    $('arena').focus({ preventScroll: true });
  };
  $('retry').onclick = $('leave').onclick = () => sendAction({ type: 'reconnect' });
  $('sound').onclick = () => {
    const on = toggleSound(() => {
      $('sound').setAttribute('aria-pressed', false);
      $('sound').title = 'Sound unavailable. Try again.';
      $('sound').innerHTML = icon('muted');
      say('Sound is unavailable on this device.');
    });
    $('sound').setAttribute('aria-pressed', on);
    $('sound').title = 'Turn ' + (on ? 'off' : 'on') + ' sound';
    $('sound').innerHTML = icon(on ? 'sound' : 'muted');
  };
  $('notice').querySelector('.plain').onclick = () => {
    dismissed = noted;
    $('notice').hidden = true;
    if (mode === 'refused') sendAction({ type: 'dismiss' });
  };
  function swim(e, down = false) {
    if (!state || $('sheet').open || !['playing', 'copying'].includes(state.phase)) return;
    if (e.pointerType !== 'mouse' && e.pointerId !== pointerId) return;
    const p = arena.point(e.clientX, e.clientY, e.pointerId === pointerId && !down);
    if (!p) return;
    if (wasKeyboard) {
      wasKeyboard = false;
      title($('hint'), hintCopy(state));
    }
    if (down) arena.pointer = { ...p, at: state.now };
    sendAction({ type: 'swim', ...p });
  }
  $('arena').onpointerdown = (e) => {
    if (!e.isPrimary || e.button !== 0) return;
    if (!arena.point(e.clientX, e.clientY)) return;
    pointerId = e.pointerId;
    $('arena').setPointerCapture(e.pointerId);
    swim(e, true);
  };
  $('arena').onpointermove = (e) => swim(e);
  $('arena').onlostpointercapture = () => {
    pointerId = null;
  };
  const directions = ['w', 'a', 's', 'd', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'];
  function key(e, down) {
    if (e.altKey || e.ctrlKey || e.metaKey || !state) return;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (!down) {
      if (pressed.delete(k) && !pressed.size) sendAction({ type: 'halt' });
      return;
    }
    if ($('sheet').open) return;
    if (k === '?' || k === 'h') {
      sheets.open('about');
      return;
    }
    if (directions.includes(k) && live.includes(state.phase)) {
      e.preventDefault();
      if (!wasKeyboard) {
        wasKeyboard = true;
        title($('hint'), hintCopy(state));
      }
      if (!pressed.size) $('arena').focus({ preventScroll: true });
      if (!pressed.has(k) && state.phase !== 'silence') {
        const p = state.world.players.find((p) => p.id === state.world.you);
        const delta = {
          w: [0, -1],
          a: [-1, 0],
          s: [0, 1],
          d: [1, 0],
          ArrowUp: [0, -1],
          ArrowLeft: [-1, 0],
          ArrowDown: [0, 1],
          ArrowRight: [1, 0],
        }[k];
        if (p) sendAction({ type: 'swim', x: p.x + 0.13 * delta[0], y: p.y + 0.13 * delta[1] });
      }
      pressed.add(k);
    }
    if (k === ' ' && !e.repeat && e.target.tagName !== 'BUTTON') {
      e.preventDefault();
      if (mode === 'result') $('again').click();
      else split();
    }
  }
  window.addEventListener('keydown', (e) => key(e, true));
  window.addEventListener('keyup', (e) => key(e, false));
  window.addEventListener('blur', () => pressed.clear());
  document.addEventListener('visibilitychange', () => pressed.clear());
  $('sheet').addEventListener('focusin', () => pressed.clear());
  return function receiveFrame(frame) {
    state = frame;
    renderWorld(frame);
    connection(frame);
    sheets.update(frame);
  };
}
