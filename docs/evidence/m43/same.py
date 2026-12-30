# SPDX-License-Identifier: Apache-2.0
"""Whether two commits have the same programs, however they are written down.

    python3 docs/evidence/m43/same.py BEFORE AFTER [--docstrings] [PATH...]

AFTER may be `.`, for the files as they are now. Of each file that both have, and whose text differs:
  Python       the syntax tree is the same, but for the space in docstrings. With --docstrings, but for docstrings
  C            compiled from the same path without debug information, every section of the object is the same: by gcc for the
               processor, and by clang for BPF
  JavaScript   minified by esbuild, both are the same, and so are style sheets
  HTML         tags, attributes, scripts and styles are the same, and the words but for the space between them
  shell        the syntax tree of shfmt is the same, but for where things stand
  Rust         the tokens are the same. Comments are none. Some of those that begin with /// are printed by --help
It needs gcc, clang, uvx and npx.
"""

import ast
import html.parser
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

BEFORE, AFTER, *ONLY = [it for it in sys.argv[1:] if not it.startswith('--')]
DOCSTRINGS = '--docstrings' in sys.argv
KEPT = tempfile.TemporaryDirectory()
HERE = KEPT.name
ESBUILD = 'esbuild@0.27.2'


def run(*command, **more):
    it = subprocess.run(command, capture_output=True, **more)
    if it.returncode:
        raise SystemExit(f'{" ".join(command[:6])}: {it.stderr.decode()[-600:]}')
    return it.stdout


def tree(commit):
    at = f'{HERE}/after' if commit == '.' else f'{HERE}/{commit}'
    os.makedirs(at)
    if commit == '.':
        packed = run('tar', '-c', '--null', '-T', '-', input=run('git', 'ls-files', '-z'))
    else:
        packed = run('git', 'archive', commit)
    subprocess.run(['tar', '-x', '-C', at], input=packed, check=True)
    return at


def python(at, path):
    whole = ast.parse(open(f'{at}/{path}').read())
    for it in ast.walk(whole):
        named = isinstance(it, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
        if named and ast.get_docstring(it):
            it.body[0].value.value = '' if DOCSTRINGS else ' '.join(ast.get_docstring(it).split())
    return ast.dump(whole)


def c(at, path):
    # Both are compiled by the same names, so that no name of a file differs.
    out = f'{at}/{path}.object'
    machine = os.uname().machine
    if path.endswith('.bpf.c'):
        include = [f'-I/usr/include/{machine}-linux-gnu', '-Ibpf']
        run('clang', '-O2', '-target', 'bpf', '-mcpu=v3', *include, '-c', path, '-o', out, cwd=at)
    else:
        run('gcc', '-O2', '-fno-strict-aliasing', '-w', '-Ibpf', '-c', path, '-o', out, cwd=at)
    sections = run('readelf', '-SW', out).decode()
    names = re.findall(r'^ *\[ *\d+\] (\.?[\w.]+) +(?:PROGBITS|RELA?|NOBITS)', sections, re.M)
    return sections, [run('readelf', '-x', name, out) for name in names if 'debug' not in name and name != '.comment']


def minified(text, kind):
    return run(f'{HERE}/node_modules/.bin/esbuild', '--minify', f'--loader={kind}', input=text.encode())


def javascript(at, path):
    return minified(
        open(f'{at}/{path}').read(), 'ts' if path.endswith('.ts') else path.rsplit('.', 1)[1].replace('mjs', 'js')
    )


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.all, self.within = [], None

    def handle_starttag(self, tag, attrs):
        self.all.append((tag, [(name, ' '.join((value or '').split())) for name, value in attrs]))
        self.within = tag

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)

    def handle_endtag(self, tag):
        self.all.append(('/' + tag,))
        self.within = None

    def handle_data(self, data):
        if self.within in ('script', 'style'):
            self.all.append(minified(data, {'script': 'js', 'style': 'css'}[self.within]))
        elif data.split():
            self.all.append(' '.join(data.split()))


def page(at, path):
    it = Page()
    it.feed(open(f'{at}/{path}').read())
    return it.all


def shell(at, path):
    whole = json.loads(run('uvx', '--from', 'shfmt-py==3.12.0.2', 'shfmt', '--to-json', stdin=open(f'{at}/{path}')))

    def bare(it):
        if isinstance(it, list):
            return [bare(one) for one in it]
        if not isinstance(it, dict):
            return it
        kept = {k: v for k, v in it.items() if k not in ('Comments', 'Last')}
        words = [part for one in kept.get('Args') or [] for part in one.get('Parts', [])]
        said = [part.get('Value') for part in words]
        if 'python3' in said and '-c' in said[:-1]:  # a Python program in quotes
            program = words[said.index('-c') + 1]
            if program['Type'] == 'SglQuoted':
                program['Value'] = ast.dump(ast.parse(program['Value']))
        if kept.get('Hdoc'):  # `<<-` takes the tabs away
            for part in kept['Hdoc']['Parts']:
                part['Value'] = re.sub(r'^\t+', '', part.get('Value', ''), flags=re.M)
        return {k: bare(v) for k, v in kept.items() if not (isinstance(v, dict) and 'Offset' in v)}

    return bare(whole)


TOKEN = re.compile(
    r'(?P<doc>//[/!][^\n]*)|(?P<none>//[^\n]*|/\*.*?\*/|\s+)|r(?P<h>#*)".*?"(?P=h)|b?"(?:\\.|[^"\\])*"'
    r"|b?'(?:\\.[^']*|[^'\\])'|\w+|.",
    re.S,
)


def rust(at, path):
    found = [it for it in TOKEN.finditer(open(f'{at}/{path}').read()) if it['none'] is None]
    # A comma before a closing bracket is the formatter's.
    # A string that goes on in the next line after a \\ is one string.
    said = [re.sub(r'\\\n\s*', '', it[0]) for it in found if it['doc'] is None]
    return [it for n, it in enumerate(said) if not (it == ',' and said[n + 1 : n + 2] in (['}'], [')'], [']']))]


KINDS = {'py': python, 'c': c, 'js': javascript, 'mjs': javascript, 'css': javascript, 'ts': javascript}
KINDS |= {'html': page, 'sh': shell, 'rs': rust}
before, after = tree(BEFORE), tree(AFTER)
both = [
    run('git', 'ls-tree', '-r', '--name-only', it.replace('.', 'HEAD')).decode().splitlines() for it in (BEFORE, AFTER)
]
headers = [it for it in both[0] if it.endswith('.h') and it in both[1]]
changed_header = any(open(f'{before}/{it}').read() != open(f'{after}/{it}').read() for it in headers)
counted, differ = {}, 0


def looked_at(path):
    kind = path.rsplit('.', 1)[-1]
    if kind not in KINDS or path.startswith('docs/evidence/') or (ONLY and path not in ONLY):
        return False
    return open(f'{before}/{path}').read() != open(f'{after}/{path}').read() or (kind == 'c' and changed_header)


def same(path):
    kind = KINDS[path.rsplit('.', 1)[-1]]
    return kind(before, path) == kind(after, path)


run('npm', 'install', '--silent', '--prefix', HERE, ESBUILD)
paths = [path for path in sorted(set(both[0]) & set(both[1])) if looked_at(path)]
with ThreadPoolExecutor(os.cpu_count()) as side_by_side:
    answers = list(side_by_side.map(same, paths))
for path, it in zip(paths, answers):
    counted.setdefault(path.rsplit('.', 1)[-1], [0, 0])[not it] += 1
    if not it:
        differ += 1
        print('DIFFERS', path)
print(f'{BEFORE} and {AFTER}')
for kind, (same, other) in sorted(counted.items()):
    print(f'  {kind:<4} {same + other:>3} files with another text, {same} of them the same program, {other} not')
sys.exit(1 if differ else 0)
