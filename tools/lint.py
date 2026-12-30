# SPDX-License-Identifier: Apache-2.0
"""Finds what no formatter reports: lines longer than 120 columns in code, and dead links in the documents.

    python3 tools/lint.py            checks the files of this repository
    python3 tools/lint.py --web      also checks that every external address answers

A link has to lead to a file or directory that git lists, and the part after # to a heading or an anchor in that file.
"""

import re
import subprocess
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

WIDEST = 120
# Programs and raw outputs of past experiments are kept as they were at the time, so they are not checked.
OLD = re.compile(r'docs/evidence/m\d+/')
CODE = ('.rs', '.py', '.c', '.h', '.sh', '.proto', 'Makefile')
# A markdown link or image, an address in angle brackets, and the HTML attributes that contain an address.
LINK = re.compile(r'\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)|<(https?://[^>\s]+)>|(?:href|src|srcset)="([^"]+)"')

files = subprocess.run(
    ['git', 'ls-files', '-co', '--exclude-standard'], capture_output=True, text=True
).stdout.splitlines()
files = [it for it in files if Path(it).exists()]
known = set(files) | {str(up) for it in files for up in Path(it).parents}
wrong, outside = [], {}


def anchors(path, seen={}):
    """The anchors of a document: those GitHub derives from its headings, and those written as id or name."""
    if path not in seen:
        text = re.sub(r'^```.*?^```', '', Path(path).read_text(), flags=re.S | re.M)
        names, given = re.findall(r'^#+ +(.+?)\s*#*$', text, re.M), re.findall(r'(?:id|name)="([^"]+)"', text)
        found = {}
        for name in names:
            name = re.sub(r'\[([^]]*)\]\([^)]*\)', r'\1', name).lower()
            name = re.sub(r'[^\w\- ]', '', name).replace(' ', '-')
            found[name] = found.get(name, -1) + 1
            given.append(name if not found[name] else f'{name}-{found[name]}')
        seen[path] = set(given)
    return seen[path]


def links(path):
    text = Path(path).read_text()
    for n, line in enumerate(
        re.sub(r'^```.*?^```', lambda it: '\n' * it[0].count('\n'), text, flags=re.S | re.M).split('\n'), 1
    ):
        for it in LINK.finditer(re.sub(r'`[^`]*`', '', line)):
            yield n, it[1] or it[2] or it[3]


for path in files:
    if OLD.match(path):
        continue
    if path.endswith(CODE):
        for n, line in enumerate(Path(path).read_text().split('\n'), 1):
            if len(line.expandtabs(8)) > WIDEST:
                wrong.append(f'{path}:{n}: {len(line.expandtabs(8))} columns')
    if path.endswith('.md'):
        for n, to in links(path):
            if re.match(r'https?://', to):
                outside.setdefault(to, f'{path}:{n}')
                continue
            if to.startswith('mailto:'):
                continue
            name, _, part = to.partition('#')
            there = str((Path(path).parent / name).resolve().relative_to(Path.cwd())) if name else path
            if there not in known:
                wrong.append(f'{path}:{n}: {to} leads nowhere')
            elif part and there.endswith('.md') and part not in anchors(there):
                wrong.append(f'{path}:{n}: {there} has no heading #{part}')


def answers(address):
    try:
        ask = urllib.request.Request(address, headers={'User-Agent': 'Mozilla/5.0 (link check)'})
        with urllib.request.urlopen(ask, timeout=20) as it:
            return it.status
    except urllib.error.HTTPError as error:
        return error.code
    except OSError as error:
        return str(error)


if '--web' in sys.argv:
    with ThreadPoolExecutor(8) as side_by_side:
        for (address, where), it in zip(outside.items(), side_by_side.map(answers, outside)):
            if it != 200:
                wrong.append(f'{where}: {address} answers {it}')
print('\n'.join(wrong) or f'{len(files)} files: no long line, no dead link')
sys.exit(1 if wrong else 0)
