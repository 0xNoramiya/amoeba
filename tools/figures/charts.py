# SPDX-License-Identifier: Apache-2.0
"""The charts. Each is drawn twice, for a wide and for a narrow screen, from the numbers in evidence.py."""

import evidence
from evidence import AFTER, AHEAD, SHUT


def key(c, x, y, entries, size=12):
    """What the colours mean, in a row that breaks when it is full. Each entry is (role, words, shape)."""
    from canvas import wide

    left = x
    for role, words, shape in entries:
        long = 18 + wide(words, size) + 16
        if x > left and x + long - 16 > c.width - 8:
            x, y = left, y + size * 1.6
        if shape == 'bar':
            c.rect(x, y - 9, 12, 10, role, 2)
        elif shape == 'dot':
            c.dot(x + 6, y - 4, 4.5, role)
        elif shape == 'ring':
            c.dot(x + 6, y - 4, 4, role, hollow=True)
        elif shape == 'cross':
            c.cross(x + 6, y - 4, 3.6, role)
        elif shape == 'tick':
            c.line((x + 6, y - 10), (x + 6, y + 2), role=role, thick=2)
        c.text(x + (18 if shape != 'none' else 0), y, words, size, 'soft')
        x += long
    return y + size * 1.6


def axis(c, x0, x1, y0, y1, to, ticks, unit, size=11.5):
    """Lines and numbers for the values from left to right. Answers the function from a value to its place."""
    place = lambda value: x0 + (value - ticks[0]) / (to - ticks[0]) * (x1 - x0)
    for tick in ticks:
        c.line((place(tick), y0), (place(tick), y1), role='grid')
        c.text(place(tick), y1 + 16, f'{tick:,}', size, 'soft', 'middle')
    c.text(x1, y1 + 32, unit, size, 'soft', 'end')
    return place


def course(c):
    """One division to scale, and the twenty."""
    all_ = sorted(evidence.divisions(), key=lambda it: it[0])
    p50 = evidence.at(0.5, [gate for gate, _ in all_])
    steps = next(steps for gate, steps in all_ if gate == p50)
    left, right = (20, c.width - 14) if c.narrow else (132, c.width - 16)
    before = max(sum(steps[it] for it in AHEAD) for _, steps in all_)
    after = max(sum(steps[it] for it in SHUT + AFTER) for _, steps in all_)
    ticks = [-400, 0, 400, 800, 1200] if c.narrow else [-400, -200, 0, 200, 400, 600, 800, 1000, 1200]
    assert before < 400 and after < 1240
    place = lambda ms: left + (ms + 400) / 1640 * (right - left)
    ahead, shut = sum(steps[it] for it in AHEAD), sum(steps[it] for it in SHUT)
    total = shut + sum(steps[it] for it in AFTER)
    y = 18
    title = (
        f'One division to scale (median gate, {p50} ms)'
        if c.narrow
        else f'One division to scale: the one with the median gate time, {p50} ms'
    )
    c.text(left if c.narrow else 10, y, title, 13, bold=True)
    top = y + 14
    lane_high = 34 if c.narrow else 26
    lanes = ['Amoeba', 'Mother', 'Daughter', 'Callers that stay', 'Callers that move']
    bottom = top + 24 + len(lanes) * lane_high + 6
    c.rect(place(0), top, place(shut) - place(0), bottom - top, 'ours-wash')
    c.text((place(0) + place(shut)) / 2, top + 15, 'gate shut', 12, 'ink', 'middle', True)

    def lane(at, parts, thick=10):
        y = top + 24 + at * lane_high + (24 if c.narrow else 12)
        if c.narrow:
            c.text(left, y - 9, lanes[at], 11.5, 'soft')
        else:
            c.text(left - 10, y + 4, lanes[at], 12.5, 'ink', 'end')
        for begin, end, role in parts:
            c.rect(place(begin), y - thick / 2, max(place(end) - place(begin), 1), thick, role, 2)
        return y

    # The searches and the point ahead of the gate, what the gate is shut for, and what comes after.
    begin, parts = -ahead, []
    for step in AHEAD + SHUT + AFTER:
        role = 'ours' if step in SHUT else 'quiet'
        gap = 1 / (right - left) * 1640 if steps[step] > 8 else 0
        if steps[step] >= 1:
            parts.append((begin, begin + steps[step] - gap, role))
        begin += steps[step]
    lane(0, parts)
    captured = steps['gate'], steps['gate'] + steps['capture']
    placed = sum(steps[it] for it in SHUT[: SHUT.index('running')])
    runs = placed + steps['running']
    lane(1, [(-ahead, captured[0], 'mother'), (captured[1], total, 'mother')])
    y = lane(2, [(runs, total, 'daughter')])
    c.line((place(placed), y), (place(runs), y), role='daughter', thick=2, dash='3 3')
    lane(3, [(-ahead, total, 'mother')], 4)
    y = lane(4, [(-ahead, 0, 'mother'), (shut, total, 'daughter')], 4)
    c.line((place(0), y), (place(shut), y), role='soft', thick=2, dash='2 4')
    y = bottom + 20
    if not c.narrow:
        c.para(place(-400) + 8, y, 'before: check the disk, search and write memory', place(0) - place(-400) - 20, 11.5)
        words = f"virtax starts the daughter: {steps['running']:.0f} of the {p50} ms"
        c.para(place(0), y, words, place(shut) - place(0), 11.5)
        words = 'after: tell both programs, reset the stray copies, clean up'
        c.para(place(shut) + 12, y, words, place(total) - place(shut), 11.5)
        y += 46
    else:
        y = c.para(
            left,
            y,
            f"While the gate is shut, virtax starts the daughter: {steps['running']:.0f} of the {p50} ms. "
            'Before: check the disk, search and write memory. After: tell both programs, reset the stray copies, '
            'clean up.',
            c.width - 20,
            11.5,
        )
    y += 14
    c.text(left if c.narrow else 10, y, 'All 20 divisions, by gate time', 13, bold=True)
    y += 12
    first, row = y, 8 if c.narrow else 9
    for gate, steps in all_:
        begin = -sum(steps[it] for it in AHEAD)
        end = sum(steps[it] for it in SHUT)
        done = end + sum(steps[it] for it in AFTER)
        c.rect(place(begin), y, place(0) - place(begin) - 1, row - 3, 'quiet', 1)
        c.rect(place(0), y, place(end) - place(0) - 1, row - 3, 'ours', 1)
        c.rect(place(end), y, place(done) - place(end), row - 3, 'quiet', 1)
        y += row
    if not c.narrow:
        c.text(left - 10, first + 7, f'shortest, {all_[0][0]} ms', 11.5, 'soft', 'end')
        c.text(left - 10, y - 4, f'longest, {all_[-1][0]} ms', 11.5, 'soft', 'end')
    for tick in ticks:
        c.line((place(tick), y + 2), (place(tick), y + 7), role='soft')
        c.text(place(tick), y + 21, f'{tick:,}'.replace('-', '−'), 11.5, 'soft', 'middle')
    c.text(right, y + 38, 'ms from the moment the gate shuts', 11.5, 'soft', 'end')
    return y


def gates(c):
    """How long the gate was shut, in 1,000 divisions under load and in 20 without any."""
    found, soak = evidence.gates(), evidence.soak()
    all_ = [ms for _, ms in found]
    alone = sorted(gate for gate, _ in evidence.divisions())
    left, right = 44, c.width - 14
    most, bin_ = 1100, 25
    ticks = [0, 250, 500, 750, 1000] if c.narrow else list(range(0, most, 100))
    place = lambda ms: left + ms / most * (right - left)
    c.text(10, 18, 'One division at a time, 200 callers: 20 divisions', 13, bold=True)
    for ms in alone:
        c.line((place(ms), 30), (place(ms), 44), role='ours', thick=2)
    y0, y1 = (112, 270) if c.narrow else (92, 270)
    title = f'Four families at once, 200 callers each: {len(all_)} of 1,000 divisions'
    c.para(10, 70, title, c.width - 20, 13, 'ink', bold=True)
    counts = [sum(low <= ms < low + bin_ for ms in all_) for low in range(0, most, bin_)]
    assert sum(counts) == len(all_)
    full = -(-max(counts) // 50) * 50
    high = lambda count: y1 - count / full * (y1 - y0)
    for count in range(0, full + 1, 50):
        c.line((left, high(count)), (right, high(count)), role='grid')
        c.text(left - 6, high(count) + 4, str(count), 11.5, 'soft', 'end')
    for at, count in enumerate(counts):
        if count:
            x = place(at * bin_)
            c.rect(x + 0.75, high(count), place(bin_) - left - 1.5, y1 - high(count), 'ours', 1.5)
    marks = dict(zip(('p50', 'p99', 'worst'), soak['gate']))
    for name, ms in marks.items():
        # Each a little lower than the one before, so that no name stands at another's line.
        at = {'p50': y0 - 10, 'p99': y0 + 62, 'worst': y0 + 34}[name]
        c.line((place(ms), at), (place(ms), y1), role='ink', thick=1.5, dash='6 4')
        if name == 'p50':
            c.text(place(ms) + 6, at + 9, f'{name} {ms} ms', 12, over=True)
        else:
            c.text(place(ms) - 6, at + 9, f'{name} {ms:,} ms', 12, anchor='end', over=True)
    for tick in ticks:
        c.text(place(tick), y1 + 16, f'{tick:,}', 11.5, 'soft', 'middle')
    c.text(right, y1 + 32, 'gate shut, ms', 11.5, 'soft', 'end')
    c.text(left, y1 + 32, f'divisions per {bin_} ms', 11.5, 'soft')

    y0, y1 = y1 + 74, y1 + 74 + 130
    c.text(10, y0 - 16, 'The same divisions over the run', 13, bold=True)
    high = lambda ms: y1 - ms / most * (y1 - y0)
    begin = evidence.seconds('22:53:18')
    along = lambda second: left + (second - begin) / 1890 * (right - left)
    for ms in (0, 500, 1000):
        c.line((left, high(ms)), (right, high(ms)), role='grid')
        c.text(left - 6, high(ms) + 4, f'{ms:,}', 11.5, 'soft', 'end')
    for second, long in soak['freezes']:
        c.rect(along(second) - 1, y0, max((along(second + long) - along(second)), 2.5), y1 - y0, 'daughter')
    for second, ms in found:
        c.dot(along(second), high(ms), 1.6, 'ours', ring=False)
    for minute in range(0, 31, 10 if c.narrow else 5):
        c.text(along(begin + minute * 60), y1 + 16, str(minute), 11.5, 'soft', 'middle')
    c.text(right, y1 + 32, 'minutes', 11.5, 'soft', 'end')
    c.text(left, y1 + 32, 'gate shut, ms', 11.5, 'soft')
    key(c, left, y1 + 54, [('daughter', "the server's disk stood still", 'bar')])


def spread(c, x, y, place, row, role, words='', far=None):
    """p50 as a dot, p99 as a tick, the worst as a ring, on a line."""
    p50, p99, worst = row[:3]
    c.line((place(p50), y), (place(worst), y), role=role, thick=2)
    c.line((place(p99), y - 6), (place(p99), y + 6), role=role, thick=2)
    c.dot(place(worst), y, 4, role, hollow=True)
    c.dot(place(p50), y, 5, role)
    c.text(place(worst) + 12, y + 4, f'{p50:,}, {p99:,}, {worst:,}', 12, over=True)


SPREAD = [('soft', 'p50', 'dot'), ('soft', 'p99', 'tick'), ('soft', 'worst', 'ring')]


def pause(c):
    """How long callers hear nothing, and how long they wait."""
    rows = evidence.pause('m42/pause.txt')
    left, right = (12, c.width - 100) if c.narrow else (190, c.width - 110)
    ticks = [0, 100, 200, 300, 400, 500]
    y = key(c, 12, 18, SPREAD) + 14
    first = len(c.parts)
    names = {'moved': ('move', 'daughter'), 'stayed': ('stay', 'mother'), 'undivided': ('nothing divides', 'quiet')}
    top = y
    marks = []
    for what, title in (
        ('silence', 'Longest silence: time without receiving anything'),
        ('wait', 'Longest wait for the answer to a request'),
    ):
        c.text(12, y, title, 13, bold=True, over=True)
        y += 22
        for who, (name, role) in names.items():
            words = f'callers that {name}' if who != 'undivided' else name
            if c.narrow:
                c.text(12, y, words, 12, 'soft', over=True)
                y += 18
            else:
                c.text(left - 14, y + 4, words, 12.5, 'soft', 'end')
            marks.append((y, rows[what, who], role))
            if (what, who) == ('silence', 'moved'):
                each = y + 14
                y += 14
            y += 26
        y += 12
    bottom = y - 22
    since = len(c.parts)
    place = axis(c, left, right, top + 8, bottom, 500, ticks, 'ms')
    c.behind(since, first)
    for ms in rows['worst of each']:
        c.line((place(ms), each - 3), (place(ms), each + 4), role='daughter', thick=1.5)
    words = 'worst of each of the 20 divisions'
    c.text(place(380), each + 4, words, 11 if c.narrow else 11.5, 'soft', 'end', over=True)
    for y, row, role in marks:
        spread(c, left, y, place, row, role)


def ticks(c):
    """Ticks a second over time, in three runs."""
    left, right = 34, c.width - 14
    place = lambda second: left + second / 155 * (right - left)
    c.rect(left, 6, 14, 12, 'mother-wash', 2)
    y = c.para(left + 20, 16, 'how many machines the family has', c.width - 60, 12)
    y += 4
    for run in (1, 2, 3):
        rows = evidence.ticks(run)
        c.text(10, y + 8, f'Run {run}', 13, bold=True)
        y += 16
        # The machines as a strip above, one field for each number of them.
        since = {}
        for second, machines, *_ in rows:
            since.setdefault(machines, second)
        ends = [*list(since.values())[1:], rows[-1][0] + 1]
        for (machines, begin), end in zip(since.items(), ends):
            begin = max(begin, 0)
            c.rect(place(begin), y, place(end) - place(begin) - 1.5, 16, 'mother-wash', 2)
            c.text((place(begin) + place(end)) / 2, y + 12, str(machines), 11.5, 'ink', 'middle')
        y += 24
        y0, y1 = y, y + (84 if c.narrow else 92)
        high = lambda rate: y1 - rate / 45 * (y1 - y0)
        for rate in (0, 15, 30, 45):
            c.line((left, high(rate)), (right, high(rate)), role='grid')
            c.text(left - 6, high(rate) + 4, str(rate), 11.5, 'soft', 'end')
        c.line((left, high(30)), (right, high(30)), role='soft', thick=1.5, dash='6 4')
        assert max(row[3] for row in rows) < 45.5
        c.line(*((place(row[0]), high(row[3])) for row in rows), role='mother', thick=2)
        y = y1 + 22
        if run == 3:
            for second in range(0, 151, 50 if c.narrow else 25):
                c.text(place(second), y - 6, str(second), 11.5, 'soft', 'middle')
            c.text(right, y + 10, 'seconds', 11.5, 'soft', 'end')
            c.text(left, y + 10, 'ticks a second; the target is 30', 11.5, 'soft')


STEPS = [
    ('m1/direct.txt', 'Nothing left out', 'every caller goes on'),
    (
        'm1/without-gate.txt',
        'No gate',
        'the mother keeps sending after the copy was made. The daughter does not know of it, and the two ends of a '
        'connection no longer agree',
    ),
    (
        'm1/without-address.txt',
        'No family address in the daughter',
        'its sockets belong to an address it does not hold, so no answer leaves it',
    ),
    (
        'm1/without-arp.txt',
        'No rule for its ARP questions',
        "it asks with the family's address as sender. virtax drops that as forged, and the daughter never learns where "
        'to send',
    ),
    (
        'm1/without-reap.txt',
        'No reap',
        "callers notice nothing, but each half keeps dead copies of the other's connections",
    ),
]


def ablation(c):
    """What became of 80 connections, with one step left out at a time."""
    y = key(
        c,
        12,
        18,
        [
            ('quiet', 'goes on', 'dot'),
            ('daughter', 'hangs: no answer any more', 'ring'),
            ('soft', 'one mark is one of 80 connections', 'none'),
        ],
    )
    y += 6
    for name, title, words in STEPS:
        (lost, hung, silent), copies = evidence.without(name)
        assert not lost
        bad = hung + silent
        c.line((12, y), (c.width - 12, y), role='grid')
        y += 20
        across, pitch = 20, 13
        wide_ = across * pitch
        x = 14 if c.narrow else c.width - 300
        words_wide = c.width - 24 if c.narrow else c.width - 336
        c.text(12, y, title, 13, bold=True)
        below = c.para(12, y + 18, words, words_wide, 12)
        if copies[0] == copies[1]:
            copied = f'{copies[0]} dead copies left in each half' if copies[0] else 'no dead copy left'
        else:
            assert not copies[0]
            copied = f'{copies[1]} dead copies left in the daughter'
        marks_y = below if c.narrow else y - 6
        for at in range(80):
            cx, cy = x + 5 + at % across * pitch, marks_y + at // across * pitch
            if at >= 80 - bad:
                c.dot(cx, cy, 3.6, 'daughter', hollow=True)
            else:
                c.dot(cx, cy, 4.6, 'quiet', ring=False)
        said = f'{80 - bad} go on, {bad} hang; {copied}' if bad else f'80 go on; {copied}'
        c.text(x, marks_y + 4 * pitch + 6, said, 12, 'ink')
        y = max(below, marks_y + 4 * pitch + 6) + 14


def move(c):
    """virtax's Move and a division: what each does, and how long callers hear nothing."""
    column = c.width if c.narrow else c.width / 2
    high = 128

    def machine(x, y, words, role):
        c.rect(x, y, 74, 34, f'{role}-wash', 5, role)
        c.text(x + 37, y + 21, words, 12, 'ink', 'middle')

    def server(x, y, words):
        c.rect(x, y, 92, 104, 'panel', 6, 'grid')
        c.text(x + 46, y + 97, words, 11, 'soft', 'middle')

    def callers(x, y, roles):
        for at, role in enumerate(roles):
            c.dot(x + at % 4 * 11, y + at // 4 * 11, 4, role)

    def half(x, y, title, words):
        c.text(x, y, title, 13, bold=True)
        c.para(x, y + 17, words, column - 30, 12)
        return y + 50

    y = half(12, 18, 'Move: one machine goes elsewhere', 'All its callers go along. Good for emptying a server.')
    server(12, y, 'server A')
    server(132, y, 'server B')
    c.rect(21, y + 8, 74, 34, None, 5, 'quiet', '3 3')
    machine(141, y + 8, 'machine', 'mother')
    c.line((98, y + 25), (138, y + 25), role='mother', thick=2, arrow=True)
    callers(162, y + 60, ['mother'] * 8)
    c.line((178, y + 54), (178, y + 45), role='mother', thick=1.5, arrow=True)

    x, y = (12, y + high) if c.narrow else (12 + column, 18)
    if c.narrow:
        y += 6
    y = half(
        x,
        y,
        'Division: one machine becomes two',
        'Half of its callers go to the second. Good for a machine with too many.',
    )
    c.rect(x, y, 212, 104, 'panel', 6, 'grid')
    c.text(x + 106, y + 97, 'one server', 11, 'soft', 'middle')
    machine(x + 9, y + 8, 'mother', 'mother')
    machine(x + 129, y + 8, 'daughter', 'daughter')
    c.line((x + 86, y + 25), (x + 126, y + 25), role='daughter', thick=2, arrow=True)
    callers(x + 30, y + 65, ['mother'] * 4)
    callers(x + 150, y + 65, ['daughter'] * 4)
    c.line((x + 46, y + 57), (x + 46, y + 45), role='mother', thick=1.5, arrow=True)
    c.line((x + 166, y + 57), (x + 166, y + 45), role='daughter', thick=1.5, arrow=True)

    y += high + 6
    c.text(12, y, 'Longest silence of a caller: time without receiving anything', 13, bold=True)
    y = key(c, 12, y + 20, SPREAD) + 6
    left, right = (12, c.width - 100) if c.narrow else (290, c.width - 110)
    rows = [
        ('Move, two servers, virtax 0.1.21', evidence.move(), 'quiet'),
        ('division, one server, virtax 0.1.21', evidence.pause('m21/pause-200.txt', 2)['silence', 'moved'], 'daughter'),
        ('division, one server, virtax 0.1.24', evidence.pause('m42/pause.txt')['silence', 'moved'], 'daughter'),
    ]
    marks, top, first = [], y, len(c.parts)
    for words, row, role in rows:
        if c.narrow:
            c.text(12, y + 4, words, 12, 'soft', over=True)
            y += 20
        else:
            c.text(left - 14, y + 4, words, 12.5, 'soft', 'end')
        marks.append((y, row, role))
        y += 26
    since = len(c.parts)
    place = axis(c, left, right, top - 8, y - 8, 500, [0, 100, 200, 300, 400, 500], 'ms')
    c.behind(since, first)
    for y, row, role in marks:
        spread(c, left, y, place, row, role)
