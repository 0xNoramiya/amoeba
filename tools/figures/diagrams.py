# SPDX-License-Identifier: Apache-2.0
"""The diagrams. They show what bpf/amoeba.bpf.c and crates/amoebad/src/divide.rs do: whoever changes those looks here
too. The handshake takes its numbers from a recorded run."""

import evidence
from canvas import wide


def pill(c, x, y, w, words, role='panel', edge='grid', size=11.5, high=22, mono=False, ink='ink'):
    c.rect(x, y, w, high, role, 4, edge)
    c.text(x + w / 2, y + high / 2 + size * 0.35, words, size, ink, 'middle', mono=mono)


def where(c):
    """Where Amoeba sits on a virtax worker."""
    n = c.narrow
    host = (8, 8) if n else (142, 8)
    mw = 160 if n else 280
    mx, dx = (16, 204) if n else (156, 464)
    top = 44
    room = c.width - host[0] - 8
    c.rect(host[0], host[1], room, 536 if n else 412, None, 8, 'grid')
    c.text(host[0] + 10, 28, 'one server with virtax', 12.5, 'soft')

    for x, name, role in ((mx, 'mother' if n else 'mother, the first machine', 'mother'), (dx, 'daughter', 'daughter')):
        c.rect(x, top, mw, 122, f'{role}-wash', 6, role)
        c.text(x + 10, top + 19, name, 13, 'ink', bold=True)
        w = mw - 20
        pill(c, x + 10, top + 30, w, 'its program', 'ground')
        pill(c, x + 10, top + 58, w, 'its kernel: TCP sockets', 'ground', size=10.5 if n else 11.5)
        pill(c, x + 10, top + 86, w, 'newborn, guest service', 'ours-wash', 'ours', size=10.5 if n else 11.5)

    # The taps, with the programs on each way. A packet meets ours before virtax's.
    tap = top + 146
    high = 92
    for x, name in ((mx, 'tap: the door'), (dx, 'tap')):
        c.rect(x, tap, mw, high, 'panel', 6, 'grid')
        c.text(x + 10, tap + 17, name, 12, 'soft')
        half = (mw - 30) / 2
        pill(c, x + 10, tap + 26, half, 'to_guest', 'ours-wash', 'ours', 10.5 if n else 11.5, mono=True)
        pill(c, x + 20 + half, tap + 26, half, 'from_guest', 'ours-wash', 'ours', 10.5 if n else 11.5, mono=True)
        pill(c, x + 20 + half, tap + 58, half, "virtax's" if n else "virtax's rules", 'ground', size=11)
        up, down = x + 10 + half / 2, x + 20 + half * 1.5
        c.line((up, tap - 2), (up, top + 126), role='ink', thick=1.5, arrow=True)
        c.line((down, top + 124), (down, tap - 4), role='ink', thick=1.5, arrow=True)

    middle = tap + 37
    c.line((mx + mw + 2, middle), (dx - 3, middle), role='daughter', thick=2, arrow=True, back=True)

    # Callers come in at the door.
    if n:
        cy = tap + high + 44
        c.line((mx + 48, cy - 14), (mx + 48, tap + high + 4), role='ink', thick=1.5, arrow=True, back=True)
        for at in range(8):
            c.dot(mx + 15 + at * 11, cy, 4, 'mother' if at < 4 else 'daughter')
        c.text(mx + 10, cy + 20, 'callers, from anywhere', 12)
        c.text(mx + 10, cy + 35, 'one address, TCP', 11.5, 'soft')
        c.para(dx, cy - 14, "The daughter's callers are handed from tap to tap, both ways.", mw - 34, 11.5)
        y = cy + 58
    else:
        cy = tap + 34
        for at in range(8):
            c.dot(28 + at % 4 * 12, cy - 6 + at // 4 * 12, 4.5, 'mother' if at < 4 else 'daughter')
        c.text(16, cy - 24, 'callers', 13, bold=True)
        c.text(16, cy + 32, 'from anywhere, to', 11.5, 'soft')
        c.text(16, cy + 46, 'one TCP address', 11.5, 'soft')
        c.line((84, cy), (mx - 4, cy), role='ink', thick=1.5, arrow=True, back=True)
        y = tap + high + 38

    # The daemon, and what it uses.
    x, w = (16, c.width - 32) if n else (156, 380)
    c.rect(x, y, w, 88 if not n else 84, 'ours-wash', 6, 'ours')
    c.text(x + 10, y + 19, 'amoebad, our daemon', 13, bold=True)
    c.para(
        x + 10,
        y + 38,
        'writes which member owns which connection, holds packets while a gate is shut, resets stray copies, and '
        'takes a division through its steps',
        w - 20,
        11.5,
    )
    if n:
        c.line((x + 330, y - 3), (x + 330, tap + high + 5), role='ours', thick=1.5, arrow=True, back=True)
        c.text(x + 322, y - 10, 'maps, held packets', 11, 'soft', 'end')
        vy = y + 110
        c.line((x + 60, y + 86), (x + 60, vy - 4), role='ink', thick=1.5, arrow=True)
        c.text(x + 70, vy - 9, 'its public API', 11, 'soft')
        c.box(x, vy, w, 48, 'virtax, not changed', 'snapshot, start and stop; asks the guest service for us')
    else:
        c.line((x + 80, y - 3), (x + 80, tap + high + 5), role='ours', thick=1.5, arrow=True, back=True)
        c.text(x + 90, y - 14, 'maps, held packets, strays', 11.5, 'soft')
        vx = x + w + 48
        c.line((x + w + 3, y + 40), (vx - 4, y + 40), role='ink', thick=1.5, arrow=True)
        c.text(x + w + 24, y + 30, 'API', 11, 'soft', 'middle')
        c.box(vx, y, dx + mw - vx, 88, 'virtax, not changed', 'snapshot, start, stop; asks the guest service for us')


def packet(c):
    """The way of the packets of two callers, before, during and after a division."""
    n = c.narrow
    w = c.width - 16 if n else 240
    titles = [
        ('Before', 'Both callers belong to the mother. Our programs let everything pass.'),
        (
            'While the gate is shut',
            'What B sends is held. What the mother sends to B is dropped: the daughter has it in its copied memory and '
            'sends it again. A goes on.',
        ),
        (
            'After',
            "B's packets go on to the daughter's tap, with its hardware address. Its answers leave at the door. What "
            "the mother's copy still sends is dropped, and the copy is reset.",
        ),
    ]
    y = 0
    for at, (title, words) in enumerate(titles):
        x = 8 if n else 8 + at * 252
        x0, y0 = x, y if n else 0
        c.text(x0, y0 + 18, f'{at + 1}. {title}', 13, bold=True)
        left, right = x0 + (30 if n else 4), x0 + (206 if n else 128)
        m = 120 if n else 108
        # Machines above, their taps below them, callers at the bottom.
        c.rect(left, y0 + 32, m, 40, 'mother-wash', 5, 'mother')
        c.text(left + m / 2, y0 + 56, 'mother', 12.5, 'ink', 'middle')
        if at == 1:
            c.rect(right, y0 + 32, m, 40, None, 5, 'daughter', '4 3')
            c.text(right + m / 2, y0 + 50, 'daughter', 12.5, 'ink', 'middle')
            c.text(right + m / 2, y0 + 65, 'being started', 11, 'soft', 'middle')
        elif at == 2:
            c.rect(right, y0 + 32, m, 40, 'daughter-wash', 5, 'daughter')
            c.text(right + m / 2, y0 + 56, 'daughter', 12.5, 'ink', 'middle')
        door = y0 + 114
        c.rect(left, door, m, 24, 'ours-wash', 4, 'ours')
        c.text(left + 6, door + 16, 'door', 11.5, 'ink')
        if at:
            c.rect(right, door, m, 24, 'ours-wash', 4, 'ours')
            c.text(right + m - 6, door + 16, 'tap', 11.5, 'ink', 'end')
        ax, bx = left + 48, left + m - 22
        callers = y0 + 188
        c.line((ax, callers - 10), (ax, y0 + 76), role='mother', thick=2, arrow=True, back=True)
        if at == 0:
            c.line((bx, callers - 10), (bx, y0 + 76), role='mother', thick=2, arrow=True, back=True)
        elif at == 1:
            c.line((bx, callers - 10), (bx, door + 28), role='ink', thick=2, arrow=True)
            c.line((bx, y0 + 74), (bx, door - 14), role='mother', thick=2, dash='4 3')
            c.cross(bx, door - 8, 4, 'ink')
            c.text(bx + 12, door - 4, 'dropped', 11.5, 'ink')
            c.line((bx + 16, door + 14), (bx + 50, door + 48), role='ink', thick=1.5, arrow=True)
            c.text(bx + 24, door + 64, 'held by the daemon', 11.5, 'ink')
        else:
            tx = right + 26
            c.line(
                (bx, callers - 10),
                (bx, door + 12),
                (tx, door + 12),
                (tx, y0 + 76),
                role='daughter',
                thick=2,
                arrow=True,
            )
            c.head((bx, callers - 30), (bx, callers - 10), 'daughter')
            c.line((bx, y0 + 74), (bx, door - 14), role='mother', thick=2, dash='4 3')
            c.cross(bx, door - 8, 4, 'ink')
            c.text(tx + 8, door - 8, 'its callers', 11.5, 'soft')
        for px, name, role in ((ax, 'A', 'mother'), (bx, 'B', 'daughter' if at == 2 else 'mother')):
            c.dot(px, callers, 7, role)
            c.text(px, callers + 22, name, 12.5, 'ink', 'middle', True)
        if at == 0:
            c.text(bx + 14, callers + 4, 'callers', 11.5, 'soft')
        end = c.para(x0, callers + 44, words, w - 6, 12)
        if n:
            y = end + 14


def states(c):
    """The states of one connection in the table of owners, and what makes it change."""
    n = c.narrow
    w = c.width - 40 if n else 214
    boxes = {
        'mother': (
            'LIVE, owner: mother',
            "Its packets pass, both ways. A connection without an entry is the first machine's.",
        ),
        'gated': (
            'GATED',
            'Packets to the machine: held. From the mother: dropped. From the daughter: held.',
        ),
        'daughter': (
            'LIVE, owner: daughter',
            "Packets to it: handed to its tap. From it: out at the door. The mother's are dropped.",
        ),
        'coming': (
            'COMING',
            'The daemon has read which group the caller asks for, and passes the request to the member that has it. A '
            'RST is held.',
        ),
    }
    washes = {
        'mother': ('mother-wash', 'mother'),
        'daughter': ('daughter-wash', 'daughter'),
        'gated': ('panel', 'ink'),
        'coming': ('panel', 'grid'),
    }

    def state(name, x, y, high):
        role, edge = washes[name]
        c.box(x, y, w, high, *boxes[name], role, edge)

    if n:
        x, high, y = 20, 78, 34
        c.text(x, 18, 'a new caller: the member with the fewest callers', 11.5, 'soft')
        c.line((x + 14, 22), (x + 14, 31), role='ink', thick=1.5, arrow=True)
        state('mother', x, y, high)
        y += high
        c.line((x + 60, y + 2), (x + 60, y + 40), role='ink', thick=1.5, arrow=True)
        c.text(x + 70, y + 25, 'gate shuts', 12)
        c.line((x + 240, y + 40), (x + 240, y + 4), role='ink', thick=1.5, dash='4 3', arrow=True)
        c.text(x + 230, y + 25, 'called off', 12, 'ink', 'end')
        y += 44
        state('gated', x, y, high)
        y += high
        c.line((x + 60, y + 2), (x + 60, y + 40), role='ink', thick=1.5, arrow=True)
        c.text(x + 70, y + 18, 'gate opens for this connection:', 12)
        c.text(x + 70, y + 33, 'the point of no return', 11.5, 'soft')
        y += 44
        state('daughter', x, y, high)
        y += high
        c.line((x + 60, y + 40), (x + 60, y + 4), role='ink', thick=1.5, arrow=True)
        c.text(x + 70, y + 25, "the member's first answer", 12)
        y += 44
        state('coming', x, y, high + 14)
        y += high + 14
        c.line((x + 14, y + 22), (x + 14, y + 4), role='ink', thick=1.5, arrow=True)
        c.text(x + 24, y + 20, "a caller's request names a group", 11.5, 'soft')
        return
    y, high = 50, 96
    gap = (c.width - 16 - 3 * w) / 2
    x1, x2, x3 = 8, 8 + w + gap, 8 + 2 * (w + gap)
    c.text(x1, 18, 'a new caller: the member with the fewest callers', 11.5, 'soft')
    c.line((x1 + 20, 24), (x1 + 20, y - 4), role='ink', thick=1.5, arrow=True)
    state('mother', x1, y, high)
    state('gated', x2, y, high)
    state('daughter', x3, y, high)
    c.line((x1 + w + 3, y + 30), (x2 - 4, y + 30), role='ink', thick=1.5, arrow=True)
    c.text(x1 + w + gap / 2, y + 22, 'shuts', 11.5, 'ink', 'middle')
    c.line((x2 - 3, y + 70), (x1 + w + 4, y + 70), role='ink', thick=1.5, dash='4 3', arrow=True)
    c.text(x1 + w + gap / 2, y + 62, 'called', 11.5, 'ink', 'middle')
    c.text(x1 + w + gap / 2, y + 85, 'off', 11.5, 'ink', 'middle')
    c.line((x2 + w + 3, y + 48), (x3 - 4, y + 48), role='ink', thick=1.5, arrow=True)
    c.text(x2 + w + gap / 2, y + 40, 'opens', 11.5, 'ink', 'middle')
    c.text(x2 + w / 2, y - 12, 'a division, for each moving connection', 11.5, 'soft', 'middle')
    y2 = y + high + 52
    state('coming', x2, y2, high)
    c.line((x2 + w + 3, y2 + 40), (x3 + 60, y2 + 40), (x3 + 60, y + high + 4), role='ink', thick=1.5, arrow=True)
    c.text(x3 + 70, y2 + 20, "the member's first answer", 11.5)
    c.line((x2 - 3, y2 + 40), (x1 + 120, y2 + 40), (x1 + 120, y + high + 4), role='ink', thick=1.5, arrow=True)
    c.text(x1 + 110, y2 + 20, 'the same', 11.5, 'ink', 'end')
    c.line((x2 + 60, y2 + high + 26), (x2 + 60, y2 + high + 4), role='ink', thick=1.5, arrow=True)
    c.text(x2 + 70, y2 + high + 22, "a caller's request names a group", 11.5, 'soft')


def handshake(c):
    """One half answers the handshake and the other goes on, with the numbers of a recorded run."""
    run = evidence.shake()
    n = c.narrow
    caller, door, mother, daughter = (34, 138, 238, 338) if n else (70, 280, 490, 690)
    names = [
        (caller, 'caller', 'soft'),
        (door, 'door', 'ours'),
        (mother, 'mother', 'mother'),
        (daughter, 'daughter', 'daughter'),
    ]
    for x, name, role in names:
        half = wide(name, 12.5, True) / 2 + 10
        c.rect(
            x - half,
            6,
            2 * half,
            26,
            'panel' if role == 'soft' else f'{role}-wash',
            5,
            'grid' if role == 'soft' else role,
        )
        c.text(x, 24, name, 12.5, 'ink', 'middle', True)
    y = 32

    def say(words, x, high=0, size=11.5, anchor='start', role='ink'):
        c.text(x, y + high, words, size, role, anchor, over=True)

    first = len(c.parts)
    y = 62
    say(f'SYN, from port {run["port"]}', caller + 6, 0)
    y += 10
    c.line((caller, y), (door - 3, y), role='ink', thick=1.5, arrow=True)
    c.line((door, y), (mother - 3, y), role='ink', thick=1.5, arrow=True)
    c.line((door, y + 10), (daughter - 3, y + 10), role='ink', thick=1.5, arrow=True)
    y += 28
    if n:
        c.para(door + 6, y, 'goes to both', 200, 11.5)
    else:
        say('goes to every member', door + 8, 0, role='soft')
    y += 30
    say(
        f'seq {run["number"]}' if n else f'SYN and ACK, sequence number {run["number"]}',
        mother - 6 if n else mother - 8,
        0,
        anchor='end',
    )
    y += 10
    c.line((mother, y), (door + 14, y), role='mother', thick=1.5, dash='4 3')
    c.cross(door + 7, y, 4)
    say('dropped', door - 8, 4, anchor='end')
    y += 34
    say(
        f'seq {run["number"]}, the same' if n else f'SYN and ACK, sequence number {run["number"]}: the same',
        daughter - 6,
        0,
        anchor='end',
    )
    y += 10
    c.line((daughter, y), (door, y), (caller + 4, y), role='daughter', thick=1.5, arrow=True)
    y += 34
    say('GET /room/1,' if n else f'GET /room/1, acknowledges {run["next"]}', caller + 6)
    if n:
        y += 14
        say(f'ack {run["next"]}', caller + 6)
    y += 10
    c.line((caller, y), (door - 3, y), role='ink', thick=1.5, arrow=True)
    y += 8
    has = f'The daemon reads the room. The mother has rooms {run["rooms"][0]}, '
    note = has + 'so the daemon passes the request to the mother.'
    c.rect(door - (60 if n else 120), y, 290 if n else 380, 58 if n else 42, 'ours-wash', 5, 'ours')
    c.para(door - (52 if n else 110), y + 17, note, 275 if n else 366, 11.5, 'ink')
    y += 58 if n else 42
    y += 28
    c.line((door, y), (mother - 3, y), role='ink', thick=1.5, arrow=True)
    say('ACK, GET /room/1' if not n else 'GET', door + 8, -6)
    y += 34
    say(
        f'{run["mother"]} packets of the game in 2.7 s' if not n else f'{run["mother"]} packets in 2.7 s',
        mother - 8,
        0,
        anchor='end',
    )
    say(f'{run["daughter"]} packets', daughter - 8, 0, anchor='end', role='soft')
    y += 10
    c.line((mother, y), (caller + 4, y), role='mother', thick=2.5, arrow=True)
    y += 16
    # The lifelines go behind everything else.
    since = len(c.parts)
    for x, _, role in names:
        c.line((x, 32), (x, y), role='grid', thick=1.5)
    c.behind(since, first)
