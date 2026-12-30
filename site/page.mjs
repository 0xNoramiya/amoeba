// SPDX-License-Identifier: Apache-2.0
// Puts the page together: one file, with its script, its style, its drawings and its typefaces in it, that needs nothing
// from anywhere else.
//
// There are two. Visitors get the one in front/. The one before it is page.html, and SITE_PAGE=old brings it back.
import { readFileSync } from 'node:fs';

export const WHICH = process.env.SITE_PAGE === 'old' ? 'old' : 'front';
/** How far a person swims in one tick, and from how far they eat. The page in front/ draws people bigger, and has them
 * swim faster, so the world has to keep to that: nobody is to see a star under them that they have not eaten. */
export const PACE = { old: ['17', '62'], front: ['67', '145'] }[WHICH];
/** How many programs play along in a new machine. The page in front/ draws everybody small and without names above fifteen. */
export const PROGRAMS = { old: 14, front: 12 }[WHICH];

const here = (name) => readFileSync(new URL(name, import.meta.url)), coded = (name) => here(name).toString('base64');

const old = () => here('page.html').toString().replace(/base64,(MODAK|ATKINSON)/g, (_, name) => `base64,${coded(`fonts/${name.toLowerCase()}.woff2`)}`);

/** In the order in which they need each other. The page may have only the one script it is served with, so each of these
 * modules becomes a function in it, and gives the others what they ask for by name. */
const MODULES = ['words', 'art', 'icons', 'sound', 'arena', 'sheets', 'game', 'live'], IMPORT = /^import \{([^}]*)\} from '\.\/(\w+)\.js'\n/gm;
function script() {
  const all = MODULES.map((name) => [name, here(`front/${name}.js`).toString()]), wanted = Object.fromEntries(MODULES.map((name) => [name, new Set()]));
  for (const [, source] of all) for (const [, names, from] of source.matchAll(IMPORT)) for (const name of names.split(',')) if (name.trim()) wanted[from].add(name.trim());
  const one = ([name, source]) => `const ${name}_ = (() => {\n${source.replace(IMPORT, (_, names, from) => `const {${names}} = ${from}_\n`).replace(/^export /gm, '')}return { ${[...wanted[name]].join(', ')} }\n})()\n`;
  return `'use strict'\n${all.map(one).join('')}`;
}
function front() {
  const style = here('front/style.css').toString().replace(/url\(fonts\/([\w-]+)\.woff2\)/g, (_, name) => `url(data:font/woff2;base64,${coded(`front/fonts/${name}.woff2`)})`);
  return here('front/index.html').toString().replace('<link rel="stylesheet" href="style.css" />', () => `<style>${style}</style>`)
    .replace('<script type="module" src="live.js"></script>', () => `<script>${script()}</script>`)
    .replaceAll('favicon.svg', `data:image/svg+xml;base64,${coded('front/favicon.svg')}`);
}
export const page = WHICH === 'old' ? old : front;
