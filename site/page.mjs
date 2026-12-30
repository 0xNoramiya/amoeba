// SPDX-License-Identifier: Apache-2.0
// Puts the page together: one file, with its script, its style, its drawings and its typefaces in it, that needs
// nothing from anywhere else.
import { readFileSync } from 'node:fs';

/** How far a person swims in one tick, and from how far they eat. It goes by the size in which the page draws them:
 * nobody is to see a star under them that they have not eaten. */
export const PACE = ['67', '145'];
/** How many programs play along in a new machine. Above fifteen the page draws everybody small and without names. */
export const PROGRAMS = 12;

const here = (name) => readFileSync(new URL(name, import.meta.url)),
  coded = (name) => here(name).toString('base64');

/** In the order in which they need each other. The page may have only the one script it is served with, so each of
 * these modules becomes a function in it, and gives the others what they ask for by name. */
const MODULES = ['words', 'art', 'icons', 'sound', 'arena', 'sheets', 'game', 'live'],
  IMPORT = /^import \{([^}]*)\} from '\.\/(\w+)\.js';?\n/gm;
function script() {
  const all = MODULES.map((name) => [name, here(`front/${name}.js`).toString()]),
    wanted = Object.fromEntries(MODULES.map((name) => [name, new Set()]));
  for (const [, source] of all)
    for (const [, names, from] of source.matchAll(IMPORT))
      for (const name of names.split(',')) if (name.trim()) wanted[from].add(name.trim());
  const one = ([name, source]) =>
    `const ${name}_ = (() => {\n${source.replace(IMPORT, (_, names, from) => `const {${names}} = ${from}_\n`).replace(/^export /gm, '')}return { ${[...wanted[name]].join(', ')} }\n})()\n`;
  return `'use strict'\n${all.map(one).join('')}`;
}
export function page() {
  const style = here('front/style.css')
    .toString()
    .replace(
      /url\(fonts\/([\w-]+)\.woff2\)/g,
      (_, name) => `url(data:font/woff2;base64,${coded(`front/fonts/${name}.woff2`)})`,
    );
  return here('front/index.html')
    .toString()
    .replace('<link rel="stylesheet" href="style.css" />', () => `<style>${style}</style>`)
    .replace('<script type="module" src="live.js"></script>', () => `<script>${script()}</script>`)
    .replaceAll('favicon.svg', `data:image/svg+xml;base64,${coded('front/favicon.svg')}`);
}
