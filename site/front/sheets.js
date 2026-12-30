// SPDX-License-Identifier: Apache-2.0
import { icon } from './icons.js';
import { amoeba, robot, dish, lettering } from './art.js';
import { fitCanvas } from './arena.js';
import { refusal } from './words.js';

const $ = (id) => document.getElementById(id);
const escapeText = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const time = (ms) => new Date(ms).toLocaleTimeString('en-GB', { hour12: false });
const stamp = (ms) => time(ms) + '.' + String(Math.floor(ms % 1000)).padStart(3, '0');
const span = (ms) => (ms == null ? '–' : ms < 1000 ? Math.round(ms) + ' ms' : (ms / 1000).toFixed(2) + ' s');
const count = (n, name) => n + ' ' + name + (n === 1 ? '' : 's');
const openLink = (key, txt) => '<button class="inline" data-open="' + key + '">' + txt + icon('arrow') + '</button>';
const pill = (id) => `<b class="id" data-letter="${id}">${id}</b>`;
const headings = {
  about: 'How it works',
  share: 'Share Amoeba',
  proof: 'Your connection',
  machine: 'Machines',
};
const routeCopy = `<h3>Which connection moves?</h3>
    <p>Your browser’s encrypted connection ends at the boxd proxy. That connection stays open. The proxy has a second connection into the machine for each visitor. <strong>That second connection can move</strong> to the new machine.</p>`;
function diagram() {
  const { w, h, c } = fitCanvas($('diagram'));
  const r = Math.min(w * 0.121, h * 0.36);
  const y = h * 0.51;
  dish(c, w * 0.18, y, r, 1, 'A');
  dish(c, w * 0.57, y, r, 1, 'A');
  dish(c, w * 0.84, y, r, 1, 'B');
  robot(c, w * 0.18 + r * 0.35, y + r * 0.23, r * 0.29, 1, 1);
  robot(c, w * 0.57, y, r * 0.38, 1, 1);
  amoeba(c, w * 0.18 - r * 0.28, y - r * 0.15, r * 0.38, 1, { x: 1, y: 0 }, 0);
  amoeba(c, w * 0.84, y, r * 0.47, 1, { x: 1, y: 0 }, 0);
  lettering(c, '→', w * 0.377, y, r * 0.95, undefined, 0, 'Sans');
}

function about() {
  return `<canvas id="diagram" aria-hidden="true"></canvas>
    <h3>Split a busy server</h3>
    <p>Most servers can only send <em>new</em> visitors elsewhere. Amoeba uses virtax to copy a running virtual machine, including its memory. People already playing can move to the copy mid-game.</p>
    <h3>Try it yourself</h3>
    <p>Move your pointer, drag or tap to swim. The little robots are bots. They help you eat the stars. When the meter fills, anyone can split the machine. Watch which half you land in.</p>
    <p>Use <kbd>↑</kbd> <kbd>←</kbd> <kbd>↓</kbd> <kbd>→</kbd> or <kbd>WASD</kbd> to swim and <kbd>Space</kbd> to split.</p>
    ${routeCopy}
    <p>Each tick along the bottom is a message. During the cut there’s a brief silence. Check that the next number follows the last, even if the machine letter changes.</p>
    <div class="endLinks">${openLink('proof', 'See proof')}</div>
    <p class="credit">Built on virtax for the holiday hackathon</p>`;
}
function frameMessage(m) {
  return `<div class="packet">${pill(m.machine)}<strong>#${m.number}</strong><time>${stamp(m.at)}</time></div>`;
}
// Describes the numbers between the two messages of a cut. The copy first sends what the machine had written when it
// was copied, still with the old letter. So the first message of the new machine isn't always the first one after the
// pause.
function numbers(e) {
  if (e.missing) return '<b class="failed">' + count(e.missing, 'missing number') + '</b>';
  const [from, to] = [e.before.number + 1, e.after.number - 1];
  if (to < from) return 'Consecutive numbers';
  return (from === to ? '#' + from + ' was' : '#' + from + ' to #' + to + ' were') + ' heard in between, none missing';
}
function record(o) {
  if (o.refused)
    return `<div class="record"><strong>${o.from} didn’t split</strong><p>${refusal(o).join(' ')}</p>
    <details><summary>Amoeba’s own words</summary><p>${escapeText(o.why)}</p></details></div>`;
  const e = o.edge;
  const status = o.lost
    ? '<b class="failed">' + count(o.lost, 'connection') + ' lost</b>'
    : o.lost === null
      ? 'Counting who came through'
      : 'No connections lost';
  const other = o.moved ? o.from : o.to;
  return `<div class="record">
    <div class="outcome"><strong>${o.moved ? 'You moved to ' + o.to : 'You stayed in ' + o.from}</strong><time>${time(o.at)}</time></div>
    <p>${escapeText(o.by)} split ${o.from}${o.to ? ` into ${o.from} and ${o.to}` : ''}. ${status}.</p>
    ${
      e
        ? `<div class="bridge">${frameMessage(e.before)}<div class="pause">${span(e.pauseMs)} pause</div>${frameMessage(e.after)}</div>
    <p>${numbers(e)} · ${e.opens === 1 ? 'Opened once' : 'Opened ' + e.opens + ' times'}</p>`
        : ''
    }
    ${o.other.length ? `<details><summary>Who went the other way?</summary><p>${other} · ${o.other.map((p) => escapeText(p.name) + (p.bot ? ' (bot)' : '')).join(', ')}</p></details>` : ''}
  </div>`;
}
function proof() {
  return `
    <div class="subhead"><h3>Messages</h3><button id="hold" class="inline">Freeze list</button></div>
    <div id="messages"></div>
    <div id="readings"></div>
    <div id="latest"></div>
    <h3>Try to break it</h3>
    <p>Send a burst, or close this connection and open another. Watch the message numbers and open count.</p>
    <div class="tests">
      <button class="btn yellow" id="burst">Send 2,000 messages</button>
      <button class="btn" id="reconnect">${icon('redo')} Reconnect</button>
    </div>
    <p role="status" id="testResult"></p>
    <details><summary>What moves through boxd?</summary>${routeCopy}</details>
    <details><summary>Split history & totals</summary><div id="history"></div></details>
    <div id="wakeLog"></div>
    <div class="endLinks">${openLink('machine', 'Machines')}</div>`;
}
function machines(s) {
  return `<p class="intro">Each letter is one running machine. The tag tells you where you are.</p><div id="family"></div>
    <h3>Swimmers in <span id="here">${s.world?.machine || '–'}</span></h3>
    <div id="roster"></div><div class="endLinks">${openLink('proof', 'See proof')}</div>`;
}
function share() {
  return `<canvas id="diagram" aria-hidden="true"></canvas>
    <h3>Bring a friend</h3>
    <p>Invite someone to try splitting a live machine.</p>
    <label for="address">Link to Amoeba</label>
    <input type="text" id="address" readonly>
    <div class="tests"><button class="btn yellow" id="copy">${icon('copy')} Copy link</button>
    ${navigator.share ? '<button id="native" class="btn">' + icon('share') + ' Share…</button>' : ''}</div><p id="copied" role="status"></p>`;
}
const views = { about, share, proof, machine: machines };
function write(id, value) {
  const el = $(id);
  if (!el || el.update === value) return;
  el.update = value;
  el.innerHTML = value;
}

export function mountSheets(sendAction) {
  const modal = $('sheet'),
    content = $('sheetBody');
  let panel,
    s,
    lastOpened,
    frozen,
    lastData = 0,
    opener;
  function open(key) {
    if (!s || !views[key]) return;
    if (!modal.open) opener = document.activeElement;
    panel = key;
    frozen = false;
    $('sheetTitle').textContent = headings[key];
    content.innerHTML = views[key](s);
    if (!modal.open) modal.showModal();
    $('close').focus({ preventScroll: true });
    content.scrollTop = 0;
    if ($('diagram')) diagram();
    if (panel === 'share' && $('address')) {
      const url = new URL(location.href);
      url.hash = '';
      $('address').value = url.href;
      $('address').onclick = () => $('address').select();
      $('copy').onclick = async () => {
        const output = $('copied');
        try {
          await navigator.clipboard.writeText(url.href);
          output.textContent = 'Link copied.';
        } catch {
          $('address').focus();
          $('address').select();
          output.textContent = 'Link selected. Use your device’s copy command.';
        }
      };
      if ($('native'))
        $('native').onclick = () =>
          navigator
            .share({ title: 'Amoeba', text: 'Split a running machine and stay connected.', url: url.href })
            .catch((e) => {
              if (e.name !== 'AbortError' && $('copied'))
                $('copied').textContent = 'Sharing unavailable. Use Copy link.';
            });
    }
    if (panel === 'proof') {
      lastOpened = s.connection?.openedAt;
      $('hold').onclick = () => {
        frozen = !frozen;
        $('hold').textContent = frozen ? 'Resume list' : 'Freeze list';
        update(s, true);
      };
      $('burst').onclick = () => {
        sendAction({ type: 'burst' });
        update(s, true);
      };
      $('reconnect').onclick = () => {
        frozen = false;
        $('hold').textContent = 'Freeze list';
        sendAction({ type: 'reconnect' });
        update(s, true);
      };
    }
    update(s, true);
  }
  function update(frame, force = false) {
    s = frame;
    if (!modal.open || (!force && s.now - lastData < 120 && s.now >= lastData)) return;
    lastData = s.now;
    const c = s.connection,
      w = s.world,
      valid = ['playing', 'copying'].includes(s.phase);
    if (panel === 'machine') {
      $('here').textContent = w?.machine || '–';
      write(
        'family',
        !w || !c
          ? 'No machine yet.'
          : s.machines
              .map(
                (m) => `<div class="familyItem">
        ${pill(m.id)}
        <div><strong>${count(m.humans, 'player')} · ${count(m.bots, 'bot')}</strong>
          <small>${m.parent ? 'Split from ' + m.parent : 'Original'} · ${time(m.bornAt)}</small></div>
        ${m.closing ? '<b>Closing</b>' : m.id === w.machine ? '<b>You’re here</b>' : ''}</div>`,
              )
              .join(''),
      );
      write(
        'roster',
        !w || !c
          ? 'Waiting for a connection.'
          : w.players
              .map(
                (p) =>
                  `<div>${icon(p.bot ? 'bot' : 'person')}<span>${escapeText(p.name)}${p.bot ? ' · program' : ''}</span><strong>${p.eaten}</strong>${icon('star')}</div>`,
              )
              .join(''),
      );
    }
    if (panel !== 'proof') return;
    const latest = c?.latest.at(-1);
    $('hold').hidden = !latest;
    if (!frozen)
      write('messages', latest ? c.latest.slice(-4).map(frameMessage).join('') : 'Waiting for the first message.');
    write(
      'readings',
      latest
        ? `
      <div>Opened at <b>${time(c.openedAt)}</b></div><div>Opens <b>${c.opens}</b></div>
      <div>Missing <b class="${c.missing ? 'failed' : ''}">${c.missing}</b></div>
      <div>Since last <b>${span(s.now - latest.at)}</b></div>
      <div>Typical gap <b>${span(c.usualMs)}</b></div><div>Last split <b>${span(c.lastGap?.pauseMs)}</b></div>`
        : '',
    );
    write(
      'latest',
      s.cut
        ? `<h3>Splitting ${s.cut.from}</h3><p>${s.phase === 'silence' ? 'Waiting for the next message.' : s.cut.to ? 'Copying memory into ' + s.cut.to + '.' : 'Asking for it.'}</p>`
        : s.history.length
          ? '<h3>Last split attempt</h3>' + record(s.history[0])
          : '<p>The last number before a split and the first one after it will appear here.</p>',
    );
    $('burst').disabled = !valid || !!(c?.burst && !c.burst.took);
    $('reconnect').disabled = !(
      ['playing', 'network', 'broke', 'idle'].includes(s.phase) ||
      (s.phase === 'silence' && !s.cut)
    );
    const delivered = c?.burst;
    write(
      'testResult',
      delivered
        ? count(delivered.sent.toLocaleString('en'), 'message') +
            ' sent at ' +
            stamp(delivered.at) +
            '. ' +
            (delivered.took
              ? 'The machine heard all of them in ' +
                span(delivered.took) +
                (delivered.odd ? ', ' + delivered.odd + ' out of order.' : ', in order and each once.')
              : 'The machine has heard ' + delivered.heard.toLocaleString('en') + ' so far.')
        : c && c.openedAt !== lastOpened
          ? 'New connection opened at ' + stamp(c.openedAt) + '.'
          : '',
    );
    write(
      'history',
      '<p>All machines since ' +
        s.stats.since +
        ' · ' +
        s.stats.splits +
        ' split' +
        (s.stats.splits === 1 ? '' : 's') +
        ' · ' +
        s.stats.refused +
        ' refused · ' +
        s.stats.lost +
        ' lost</p>' +
        s.history.map(record).join(''),
    );
    write(
      'wakeLog',
      s.startup.length
        ? `<details><summary>Startup timings</summary>${s.startup.map((item, i) => `<p>${escapeText(item.label)} · ${item.took == null ? time(item.at) : span(item.took)}</p>`).join('')}</details>`
        : '',
    );
  }
  for (const key in views) $(key).onclick = () => open(key);
  $('close').onclick = () => modal.close();
  modal.addEventListener('close', () => {
    if (modal.open) return;
    panel = '';
    if (document.activeElement !== document.body) return;
    if (opener?.isConnected && opener.offsetWidth) opener.focus({ preventScroll: true });
    else if ($('arena').offsetWidth) $('arena').focus({ preventScroll: true });
  });
  modal.addEventListener('click', (e) => {
    if (e.target === modal) {
      const r = modal.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) modal.close();
    }
    const action = e.target.closest('button')?.dataset;
    if (action?.open) open(action.open);
  });
  return { open, update };
}
