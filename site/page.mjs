// SPDX-License-Identifier: Apache-2.0
// Puts the page together: one file, with its typefaces in it, that needs nothing from anywhere else.
import { readFileSync } from 'node:fs';

const here = (name) => readFileSync(new URL(name, import.meta.url));
export const page = () => here('page.html').toString().replace(/base64,(MODAK|ATKINSON)/g, (_, name) => `base64,${here(`fonts/${name.toLowerCase()}.woff2`).toString('base64')}`);
