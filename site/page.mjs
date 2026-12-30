// SPDX-License-Identifier: Apache-2.0
// Builds the page as a single file that contains its script, style, drawings and typefaces, and loads nothing from
// anywhere else.
import { readFileSync } from 'node:fs';

/** How far a person swims in one tick, and from how far away they eat. Both match the size in which the page draws
 * people: a visitor must not see a star under their own figure that they have not eaten. */
export const PACE = ['67', '145'];
/** How many programs play along in a new machine. With more than fifteen players the page draws all of them small and
 * without names. */
export const PROGRAMS = 12;

const here = (name) => readFileSync(new URL(name, import.meta.url)),
  coded = (name) => here(name).toString('base64');

/** In the order of their dependencies. The page may contain only one script (see web.mjs), so each of these modules
 * becomes a function in it, which returns the names that the other modules import. */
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
