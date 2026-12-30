#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Proves that every commit that a document or an output names can still be reached from the given branches.
  python3 tools/archive.py [BRANCH...]     main and archive, unless others are given
A name is a word of 7 to 40 hexadecimal digits that is a commit in this clone, or that docs/evidence/commits.md lists as
the old name of one. Run it in a clone that has every branch, before a branch is deleted. A commit that is already gone
looks like any other hexadecimal word. So words in the documents that could be one, but are no commit here, are printed
as well, and somebody has to look at them."""

import re, subprocess, sys

# Not a part of a longer word, an address or a path.
WORD = re.compile(r'(?<![0-9a-zA-Z_/.:-])[0-9a-f]{7,40}(?![0-9a-zA-Z_])')
OLD = re.compile(r'^\| `([0-9a-f]{7})` \| `([0-9a-f]{7})` \|', re.MULTILINE)


def git(*words, given=None):
    return subprocess.run(['git', *words], input=given, capture_output=True, text=True, check=True).stdout


branches = sys.argv[1:] or ['main', 'archive']
names = {}
for path in git('ls-files', '-z').split('\0')[:-1]:
    try:
        text = open(path).read()
    except (UnicodeDecodeError, IsADirectoryError):
        continue
    for it in WORD.finditer(text):
        names.setdefault(it[0], set()).add(path)
renamed = dict(OLD.findall(open('docs/evidence/commits.md').read()))

# What each word is in this clone. A word that several objects begin with is "ambiguous".
asked = sorted(names)
kinds = git('cat-file', '--batch-check=%(objecttype) %(objectname)', given='\n'.join(asked) + '\n').splitlines()
commits, unknown = {}, []
for name, kind in zip(asked, kinds, strict=True):
    if kind.startswith('commit '):
        commits[name] = kind.split()[1]
    elif name in renamed:
        commits[name] = git('rev-parse', '--verify', renamed[name] + '^{commit}').strip()
    else:
        unknown.append(name)
reached = set(git('rev-list', *branches, '--').split())
lost = {name: full for name, full in commits.items() if full not in reached}
for name, full in lost.items():
    print(
        f'{name} is not reached: {git("log", "-1", "--format=%s", full).strip()} ({", ".join(sorted(names[name])[:3])})'
    )
for name in unknown:
    # With digits only, or letters only, it is a number or a word.
    if (
        len(name) in (7, 8, 40)
        and re.search('[0-9]', name)
        and re.search('[a-f]', name)
        and any(it.startswith('docs/') for it in names[name])
    ):
        print(f'{name} is no commit here ({", ".join(sorted(names[name])[:3])})')
print(
    f'{len(commits)} commits are named, {len(commits) - len(lost)} of them can be reached from {" and ".join(branches)}'
)
sys.exit(1 if lost else 0)
