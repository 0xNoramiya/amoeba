# SPDX-License-Identifier: Apache-2.0
"""Whether two commits have the same programs, however they are written down.

    python3 docs/evidence/m43/same.py BEFORE AFTER [--docstrings]

Of each file that both have, and whose text differs:
  Python       the syntax tree is the same. With --docstrings, but for docstrings
  C            compiled from the same path without debug information, every section of the object is the same: by gcc for the
               processor, and by clang for BPF
  JavaScript   minified by esbuild, both are the same, and so are style sheets
  HTML         tags, attributes, scripts and styles are the same, and the words but for the space between them
  shell        the syntax tree of shfmt is the same, but for where things stand
  Rust         the tokens are the same. Comments are none, but those that begin with /// or //! are words of the program (clap
               prints them), and are counted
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

BEFORE, AFTER = [it for it in sys.argv[1:] if not it.startswith('--')]
DOCSTRINGS = '--docstrings' in sys.argv
HERE = tempfile.mkdtemp()


def run(*command, **more):
    it = subprocess.run(command, capture_output=True, **more)
    if it.returncode:
        raise SystemExit(f'{" ".join(command[:6])}: {it.stderr.decode()[-600:]}')
    return it.stdout


def tree(commit):
    at = f'{HERE}/{commit}'
    os.makedirs(at)
    subprocess.run(['tar', '-x', '-C', at], input=run('git', 'archive', commit), check=True)
    return at


def python(at, path):
    whole = ast.parse(open(f'{at}/{path}').read())
    if DOCSTRINGS:
        for it in ast.walk(whole):
            if isinstance(it, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)) and ast.get_docstring(it):
                it.body[0].value.value = ''
    return ast.dump(whole)


def c(at, path):
    # Both are compiled at the same place, so that no name of a file differs.
    place = f'{HERE}/compiled'
    subprocess.run(['rm', '-rf', place], check=True)
    subprocess.run(['cp', '-r', at, place], check=True)
    out = f'{HERE}/object.o'
    machine = os.uname().machine
    if path.endswith('.bpf.c'):
        include = [f'-I/usr/include/{machine}-linux-gnu', '-Ibpf']
        run('clang', '-O2', '-target', 'bpf', '-mcpu=v3', *include, '-c', path, '-o', out, cwd=place)
    else:
        run('gcc', '-O2', '-fno-strict-aliasing', '-w', '-Ibpf', '-c', path, '-o', out, cwd=place)
    sections = run('readelf', '-SW', out).decode()
    names = re.findall(r'^ *\[ *\d+\] (\.?[\w.]+) +(?:PROGBITS|RELA?|NOBITS)', sections, re.M)
    return sections, [run('readelf', '-x', name, out) for name in names if 'debug' not in name and name != '.comment']


def minified(text, kind):
    return run('npx', '--yes', 'esbuild@0.27.2', '--minify', f'--loader={kind}', input=text.encode())


def javascript(at, path):
    return minified(open(f'{at}/{path}').read(), 'ts' if path.endswith('.ts') else path.rsplit('.', 1)[1].replace('mjs', 'js'))


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.all, self.within = [], None

    def handle_starttag(self, tag, attrs):
        self.all.append((tag, [(name, ' '.join((value or '').split())) for name, value in attrs]))
        self.within = tag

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
        places = {'Pos', 'End', 'ValuePos', 'ValueEnd', 'Comments', 'Last'}
        return {k: bare(v) for k, v in it.items() if k not in places and not k.endswith('Pos')}

    return bare(whole)


TOKEN = re.compile(
    r'(?P<doc>//[/!][^\n]*)|(?P<none>//[^\n]*|/\*.*?\*/|\s+)|r(?P<h>#*)".*?"(?P=h)|b?"(?:\\.|[^"\\])*"'
    r"|b?'(?:\\.[^']*|[^'\\])'|\w+|.",
    re.S,
)


def rust(at, path):
    found = [it for it in TOKEN.finditer(open(f'{at}/{path}').read()) if it['none'] is None]
    # A comma before a closing bracket is the formatter's.
    said = [it[0] for it in found if it['doc'] is None]
    return [it for n, it in enumerate(said) if not (it == ',' and said[n + 1 : n + 2] in (['}'], [')'], [']']))]


KINDS = {'py': python, 'c': c, 'js': javascript, 'mjs': javascript, 'css': javascript, 'ts': javascript}
KINDS |= {'html': page, 'sh': shell, 'rs': rust}
before, after = tree(BEFORE), tree(AFTER)
both = [run('git', 'ls-tree', '-r', '--name-only', it).decode().splitlines() for it in (BEFORE, AFTER)]
headers = [it for it in both[0] if it.endswith('.h') and it in both[1]]
changed_header = any(open(f'{before}/{it}').read() != open(f'{after}/{it}').read() for it in headers)
counted, differ = {}, 0
for path in sorted(set(both[0]) & set(both[1])):
    kind = path.rsplit('.', 1)[-1]
    if kind not in KINDS or path.startswith('docs/evidence/'):
        continue
    if open(f'{before}/{path}').read() == open(f'{after}/{path}').read() and not (kind == 'c' and changed_header):
        continue
    same = KINDS[kind](before, path) == KINDS[kind](after, path)
    counted.setdefault(kind, [0, 0])[not same] += 1
    if not same:
        differ += 1
        print('DIFFERS', path)
subprocess.run(['rm', '-rf', HERE], check=True)
print(f'{BEFORE} and {AFTER}')
for kind, (same, other) in sorted(counted.items()):
    print(f'  {kind:<4} {same + other:>3} files with another text, {same} of them the same program, {other} not')
sys.exit(1 if differ else 0)
