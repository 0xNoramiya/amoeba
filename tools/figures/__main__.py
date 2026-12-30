# SPDX-License-Identifier: Apache-2.0
"""Draws the figures of the documents from the raw outputs, and writes their captions, texts and tables.
  python3 tools/figures            docs/figures/*.svg, and the figures' places in README.md and docs/*.md
  python3 tools/figures --check    changes nothing, and fails if something would change
A document has a figure between `<!-- figure NAME -->` and `<!-- end of figure -->`. With `, short` after the name it
comes without its table. Each figure is drawn four times: for wide and narrow screens, in light and dark. No number is
typed in here, in the captions or in a document: each comes out of docs/evidence by evidence.py."""

import configparser, re, sys
from pathlib import Path

import charts, diagrams, evidence
from canvas import DARK, LIGHT, NARROW, WIDE, Canvas

SERVER = '`amoeba-2`, 16 processors, its host not busy'
WORDS = configparser.ConfigParser(interpolation=None, delimiters='=')
WORDS.read(Path(__file__).with_name('captions.ini'))


def table(head, *rows):
    line = lambda cells: '| ' + ' | '.join(str(it) for it in cells) + ' |'
    return '\n'.join([line(head), '|---' * len(head) + '|', *map(line, rows)])


# Each of these answers what stands beside a figure: the numbers for its words in captions.ini, where they come from,
# and its table, if it has one.


def where():
    sources = [
        ('the eBPF programs', 'bpf/amoeba.bpf.c'),
        ('the daemon', 'crates/amoebad/src'),
        ('the guest service', 'crates/newborn/src'),
    ]
    return {}, sources, None


def packet():
    return {}, [('what decides it', 'bpf/amoeba.bpf.c'), ('the steps', 'crates/amoebad/src/divide.rs')], None


def states():
    sources = [
        ('the map and what each state does', 'bpf/amoeba.bpf.c'),
        ('what changes it', 'crates/amoebad/src/programs.rs'),
    ]
    return {}, sources, None


def handshake():
    sources = [
        ('the recording at the taps', 'docs/evidence/m37/scenes.txt'),
        ('how it was made', 'demo/scenes.py'),
    ]
    return evidence.shake(), sources, None


def ablation():
    rows, said = [], []
    for name, title, _ in charts.STEPS:
        (lost, hung, silent), (mother, daughter) = evidence.without(name)
        good = 80 - lost - hung - silent
        rows.append((title, good, lost, hung, silent, mother, daughter, f'[{name}]({{evidence}}/{name})'))
        said.append(
            f'{title}: {good} of 80 connections continue, {hung + silent} hang, {mother} dead copies are left in the '
            f'mother and {daughter} in the daughter.'
        )
    cut, hung = (', '.join(str(it[at]) for it in evidence.without_gate()) for at in (0, 1))
    files = ('gate', 'address', 'arp', 'reap')
    sources = [
        ('nothing left out', 'docs/evidence/m1/direct.txt'),
        *((f'no {it}', f'docs/evidence/m1/without-{it}.txt') for it in files),
    ]
    head = [
        *('Left out', 'Continue', 'Cut off', 'Exchanged data, received nothing more', 'Silent, got no answer'),
        *('Dead copies in the mother', 'in the daughter', 'Raw output'),
    ]
    return {'said': ' '.join(said), 'cut': cut, 'hung': hung}, sources, table(head, *rows)


DOES = {
    'estimated': 'is the disk fast enough for the memory that has to be written',
    'searched': 'the guest service notes the family address and finds the random number generators in memory',
    'forgotten': 'the kernel forgets closed connections (only at ports with groups that are asked for)',
    'written ahead': 'a first snapshot, so that the second has little to write',
    'listed': 'which connections there are, and which of them move',
    'gate': 'the moving connections are held',
    'capture': 'virtax copies memory and disks at one instant',
    'point ready': 'virtax has written the snapshot',
    'disks': 'the disks are copied',
    'placed': 'virtax accepts the daughter',
    'running': 'virtax starts the daughter; its guest service takes the family address and new random numbers',
    'born': 'the guest service reports how that went',
    'admit': 'the daughter becomes a member of the family',
    'open': 'the connections change their owner, and held packets are delivered',
    'told': 'both programs are told which callers moved',
    'reap': 'stray copies are reset, in rounds 600 ms apart',
    'release': 'borrowed addresses and both snapshots are given back',
}


def course():
    rows = evidence.pause('m42/pause.txt')
    steps, (p50, _, worst, runs) = rows['steps'], rows['gate']
    assert set(DOES) == set(steps)
    values = {
        **{'p50': p50, 'worst': worst, 'runs': runs, 'least': min(it[0] for it in evidence.divisions())},
        **{it: steps[it][0] for it in ('running', 'capture')},
    }
    sources = [('every step of the 20', 'docs/evidence/m44/steps.txt'), ('the test', 'docs/evidence/m42/pause.txt')]
    bold = lambda it: f'**{it}**' if it in evidence.SHUT else it
    numbers = table(
        ['Step', 'What happens', 'p50, ms', 'worst, ms'], *((bold(it), DOES[it], *steps[it]) for it in steps)
    )
    note = 'Bold: while the gate is shut. The median of a sum is not the sum of the medians.'
    return values, sources, f'{numbers}\n\n{note}'


def gates():
    soak, alone = evidence.soak(), evidence.pause('m42/pause.txt')['gate']
    p50, p99, worst = soak['gate']
    values = {
        **{'p50': p50, 'p99': p99, 'worst': worst, 'alone_p50': alone[0], 'alone_worst': alone[2]},
        **{it: soak[it] for it in ('done', 'lost', 'silence')},
        'all': soak['connections'] + soak['dialed'],
        'off': soak['called off'],
        'freezes': ' and '.join(f'{long} s' for _, long in soak['freezes']),
        'found': len(evidence.gates()),
    }
    sources = [('the test', 'docs/evidence/m42/soak.txt'), ('each gate', 'docs/evidence/m44/gates.txt')]
    numbers = table(
        ['Gate shut, ms', 'p50', 'p99', 'worst', 'divisions'],
        ('four families at once', p50, p99, f'{worst:,}', f'{soak["done"]:,}'),
        ('one at a time', *alone[:3], alone[3]),
    )
    return values, sources, numbers


def pause():
    rows = evidence.pause('m42/pause.txt')
    names = {'moved': 'callers that move', 'stayed': 'callers that stay', 'undivided': 'nothing divides'}
    told = lambda what: '; '.join(f'{names[who]} {", ".join(map(str, rows[what, who][:3]))}' for who in names)
    numbers = table(
        ['ms', 'p50', 'p99', 'worst', 'values'],
        *(
            (f'{title}, {names[who]}', *rows[what, who][:3], f'{rows[what, who][3]:,}')
            for what, title in (('silence', 'longest silence'), ('wait', 'longest wait'))
            for who in names
        ),
    )
    values = {'silences': told('silence'), 'waits': told('wait'), 'of': rows['silence', 'moved'][3]}
    return values, [('20 divisions and 10 runs without', 'docs/evidence/m42/pause.txt')], numbers


def ticks():
    runs = [evidence.ticks(run) for run in (1, 2, 3)]
    released = [evidence.demo(f'm42/demo-{run}.txt') for run in (1, 2, 3)]
    mean = lambda values: sum(values) / len(values)
    said = lambda values: '{:.1f}, {:.1f} and {:.1f}'.format(*values)
    values = {
        'alone': said(mean([row[3] for row in rows if row[1:3] == (1, 2000)]) for rows in runs),
        'last': said(mean([row[3] for row in rows[-30:]]) for rows in runs),
        'before': said(it[0] for it in released),
        'after': said(it[1] for it in released),
        'silence': max(it[2] for it in released),
    }
    sources = [(f'run {run}', f'docs/evidence/m44/ticks-{run}.txt') for run in (1, 2, 3)]
    sources += [(f'v0.4.1, run {run}', f'docs/evidence/m42/demo-{run}.txt') for run in (1, 2, 3)]
    head = [
        *('v0.4.1, 2,000 players', 'one machine, ticks a second', 'eight machines, ticks a second'),
        *('longest silence of any player, ms', 'connections lost'),
    ]
    rows = ((f'run {at}', it[0], it[1], f'{it[2]:,}', 0) for at, it in enumerate(released, 1))
    return values, sources, table(head, *rows)


def move():
    moved = evidence.move()
    old = evidence.pause('m21/pause-200.txt', 2)['silence', 'moved']
    new = evidence.pause('m42/pause.txt')['silence', 'moved']
    told = lambda row: ', '.join(map(str, row[:3]))
    sources = [
        ('Move', 'docs/evidence/m23/move.txt'),
        ('division, 0.1.21', 'docs/evidence/m21/pause-200.txt'),
        ('division, 0.1.24', 'docs/evidence/m42/pause.txt'),
    ]
    numbers = table(
        ['Longest silence of a caller, ms', 'Amoeba', 'virtax', 'servers', 'p50', 'p99', 'worst', 'values'],
        ('Move', 'not used', '0.1.21', '`amoeba` and `amoeba-2`', *moved[:3], f'{moved[3]:,}'),
        ('division', 'v0.2.1', '0.1.21', '`amoeba-2`', *old[:3], f'{old[3]:,}'),
        ('division', 'v0.4.1', '0.1.24', '`amoeba-2`', *new[:3], f'{new[3]:,}'),
    )
    return {'moved': told(moved), 'old': told(old), 'new': told(new)}, sources, numbers


FIGURES = {
    'where': (diagrams.where, where),
    'packet': (diagrams.packet, packet),
    'course': (charts.course, course),
    'states': (diagrams.states, states),
    'handshake': (diagrams.handshake, handshake),
    'ablation': (charts.ablation, ablation),
    'gates': (charts.gates, gates),
    'pause': (charts.pause, pause),
    'ticks': (charts.ticks, ticks),
    'move': (charts.move, move),
}


def words(name, values):
    """The title, the text for a reader who cannot see the figure, and the caption."""
    put_in = lambda text: ' '.join(text.split()).format(**values, server=SERVER)
    return [put_in(WORDS[name][it]) for it in ('title', 'says', 'caption')]


def drawn(name):
    """The four files of a figure."""
    draw, about = FIGURES[name]
    title, says, _ = words(name, about()[0])
    for width, narrow in ((WIDE, ''), (NARROW, '-narrow')):
        canvas = Canvas(width)
        draw(canvas)
        for colours, dark in ((LIGHT, ''), (DARK, '-dark')):
            yield f'docs/figures/{name}{narrow}{dark}.svg', canvas.svg(name, title, says, colours)


def placed(name, short, document):
    """A figure as it stands in a document: picture, caption, links to the raw output, table."""
    _, about = FIGURES[name]
    values, sources, numbers = about()
    title, says, caption = words(name, values)
    up = '' if document == 'README.md' else '../'
    to = lambda path: path.removeprefix('docs/') if up and path.startswith('docs/') else up + path
    at = to(f'docs/figures/{name}')
    quoted = says.replace('&', '&amp;').replace('"', '&quot;')
    links = ', '.join(f'[{it}]({to(path)})' for it, path in sources)
    raw = 'Raw output' if any('evidence' in path for _, path in sources) else 'In the code'
    lines = [
        f'<!-- figure {name}{", short" if short else ""} -->',
        '<picture>',
        f'  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="{at}-narrow-dark.svg">',
        f'  <source media="(max-width: 640px)" srcset="{at}-narrow.svg">',
        f'  <source media="(prefers-color-scheme: dark)" srcset="{at}-dark.svg">',
        f'  <img src="{at}.svg" width="{WIDE}" alt="{quoted}">',
        '</picture>',
        '',
        f'**{title}.** {caption} {raw}: {links}.',
    ]
    if numbers and not short:
        lines += ['', '<details><summary>The numbers</summary>', '', numbers, '', '</details>']
    return '\n'.join([*lines, '<!-- end of figure -->']).replace('{evidence}', to('docs/evidence'))


def main():
    root = evidence.HERE
    files = {path: text for name in FIGURES for path, text in drawn(name)}
    here = re.compile(r'<!-- figure (\w+)(, short)? -->.*?<!-- end of figure -->', re.DOTALL)
    for path in [root / 'README.md', *sorted((root / 'docs').glob('*.md'))]:
        name, text = str(path.relative_to(root)), path.read_text()
        files[name] = here.sub(lambda it: placed(it[1], bool(it[2]), name), text)
    known = {str(it.relative_to(root)) for it in (root / 'docs/figures').glob('*.svg')}
    changed = [name for name, text in files.items() if not (root / name).exists() or (root / name).read_text() != text]
    nobodys = sorted(known - set(files))
    if '--check' in sys.argv:
        for name in changed:
            print(f'{name} does not fit its data any more: make figures')
        for name in nobodys:
            print(f'{name} is drawn by nothing')
        sys.exit(1 if changed or nobodys else 0)
    (root / 'docs/figures').mkdir(exist_ok=True)
    for name in changed:
        (root / name).write_text(files[name])
        print(name)
    for name in nobodys:
        print(f'{name} is drawn by nothing: remove it')


main()
