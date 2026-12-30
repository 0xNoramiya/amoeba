// SPDX-License-Identifier: Apache-2.0
const paths = {
  muted: '<path d="M3 9h4l5-5v16l-5-5H3zM16 10l5 5m0-5-5 5"/>',
  sound: '<path d="M3 9h4l5-5v16l-5-5H3zM15.7 8.7q3.1 3.2 0 6.5M18.5 5.6q6.4 6.5 0 12.8"/>',
  question:
    '<circle cx="12" cy="12" r="9.6"/><path d="M9 9.4c0-3.4 6-3.5 6-.2 0 2.5-3 2.4-3 4.6"/><circle cx="12" cy="17" r=".4" fill="currentColor"/>',
  share: '<path d="M4.5 18.8Q4.8 9 13 8V3l8.6 8-8.6 8v-5c-4.8-.1-7 2.9-8.5 4.8Z"/>',
  down: '<path d="m6 9 6 6 6-6" stroke-width="2.8"/>',
  up: '<path d="m6 15 6-6 6 6" stroke-width="2.8"/>',
  machine:
    '<rect x="2.5" y="3.5" width="19" height="8.5" rx="2.7"/><rect x="2.5" y="12" width="19" height="8.5" rx="2.7"/><path d="M6.4 7.7h.2m-.2 8.6h.2m6.5-8.6H18m-4.9 8.6H18"/>',
  bot: '<rect x="3" y="7" width="18" height="13" rx="4"/><path d="M12 6V3m-1-1h2m-4.3 10v3m6.6-3v3M1 12v3m22-3v3"/>',
  person: '<circle cx="12" cy="7" r="4"/><path d="M4.5 20c0-8.8 15-8.8 15 0Z"/>',
  pulse: '<path d="M1 13h4.5l3.4-9 5.3 16 3.3-9H23" stroke-width="2.35"/>',
  scissors:
    '<circle cx="5.6" cy="6" r="3.5"/><circle cx="5.6" cy="18" r="3.5"/><path d="M8.4 8.3 21 19.6M8.5 16 21 4.5"/>',
  arrow: '<path d="M3 12h17m-7-7 7 7-7 7"/>',
  external: '<path d="M5 19 19 5H7m12 0v12"/>',
  close: '<path d="m6 6 12 12M18 6 6 18" stroke-width="2.6"/>',
  check: '<path d="m3 12 6 6L21 5" stroke-width="2.6"/>',
  link: '<path d="m9 15 6-6m-3-3 2-2a4.5 4.5 0 1 1 6 6l-3 3M7 11l-3 3a4.5 4.5 0 1 0 6 6l2-2"/>',
  copy: '<rect x="8" y="8" width="13" height="13" rx="3"/><path d="M15 5c0-2-1-2-3-2H6q-3 0-3 3v6q0 3 2 3"/>',
  star: '<path d="M10 3Q12-1 14 3l2 4.8 5.1.7Q25 9 22 12l-3.7 3.6.8 5Q20 24 16 22l-4-2.4L7.3 22Q4 24 4.8 20l.8-4.7L2 12Q-1 9 3 8.5l5.1-.8Z" stroke-width="1.6" fill="#ffcb2f"/><path d="m11 8 .9-2" stroke="white" stroke-width="1.8"/>',
  redo: '<path d="M3 4v7h7M4 10a8.5 8.5 0 1 1 .5 6"/>',
};
export const icon = (name) =>
  `<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">${paths[name]}</svg>`;
export function drawIcons() {
  document.querySelectorAll('[data-icon]').forEach((el) => {
    el.innerHTML = icon(el.dataset.icon);
  });
}

export const pointerArt = `<svg viewBox="0 0 100 78" fill="none" stroke="currentColor" stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <g transform="rotate(-10,55,37)">
    <path d="M39 16 84 43 63 46 73 67 62 72 52 50 38 65Z" fill="currentColor"/>
    <path d="M36 13 81 40 60 43 70 64 59 69 49 47 35 62Z" fill="#fffef7"/>
    <path d="m17 7 7 6M9 25l12 1m-3 15 6-3M50 5l-2 6"/>
  </g>
</svg>`;

// Small marginal drawings. The interior of the dish belongs to the game.
export const doodles = `
  <svg class="bacillus" viewBox="-8 -10 115 77">
    <path d="M19 16C9 1 32-2 34 12M50 13Q43 2 52-2M65 17Q63 3 72 6M84 21Q98 9 100 18M91 37Q101 34 102 41M81 46Q83 62 76 60M65 53Q65 62 59 62M45 48Q41 63 35 59M26 46Q23 56 16 53M9 37Q-3 39 0 43M10 27Q-5 24-3 16"/>
    <path d="M18 13C-2 19 4 49 25 47Q48 45 64 53C92 64 107 28 84 19Q53 5 18 13Z" fill="#c8b6fa"/>
    <path d="M16 30Q15 20 27 20" stroke="#fffaf0" stroke-width="5"/>
    <path d="M34 30q6 8 13 3t13 2 13 1M35 20l1 1m30 21 1 1m15-15-1 1M20 39l1-1"/>
  </svg>
  <svg class="bean" viewBox="-6 -8 110 90">
    <path d="M22 39Q28 20 48 27T75 9m-7 42Q94 33 100 50M30 58Q19 77 4 64"/>
    <path d="M23 19C-4 22 4 68 33 58Q47 49 65 62C90 77 101 23 72 25C57 26 61 4 43 5Q28 5 23 19Z" fill="#89dbbc"/>
    <path d="M32 26Q23 20 18 33" stroke="#fffaf0" stroke-width="5"/>
    <path d="M56 40q-3-12-14-5T51 47Q59 45 56 40ZM25 45h1m19-26h.6M73 48l1-1M68 37h1"/>
    <circle cx="86" cy="7" r="4"/><circle cx="11" cy="12" r="2"/>
  </svg>
  <svg class="coil" viewBox="0 0 94 67"><path d="M5 59Q2 33 26 26C61 15 43 61 28 40S77-1 69 20 43 21 59 13Q74 5 89 7"/></svg>
  <svg class="waves" viewBox="0 0 92 53"><path d="M5 24q8-14 18-4T44 17 65 14 86 9M12 38q8-14 18-4T51 31 72 28 87 24"/></svg>
  <svg class="twinkle" viewBox="0 0 52 51"><path d="M18 7C18 21 22 24 33 26C22 27 20 34 18 45Q16 29 4 27Q18 23 18 7Z" fill="#ffcf46"/><path d="M34 9h12m-6-6v13"/></svg>
  <svg class="twinkle two" viewBox="0 0 50 54"><path d="M33 4Q34 19 46 22Q33 23 32 39Q32 25 20 23Q31 19 33 4Z"/><path d="M3 41h13m-7-6 1 14"/></svg>
  <svg class="bubbles" viewBox="0 0 66 61"><circle cx="23" cy="38" r="17"/><circle cx="48" cy="11" r="7"/><path d="M13 37q1-6 6-7"/></svg>
  <svg class="bubbles two" viewBox="0 0 50 58"><circle cx="33" cy="33" r="13"/><circle cx="24" cy="7" r="4"/><circle cx="7" cy="19" r="3"/></svg>
  <svg class="rays" viewBox="0 0 50 45"><path d="m5 33 14 1M11 10l16 13M36 4l2 12"/></svg>
  <svg class="rays two" viewBox="0 0 50 45"><path d="m5 33 14 1M11 10l16 13M36 4l2 12"/></svg>`;
