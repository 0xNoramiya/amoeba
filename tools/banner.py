# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools", "brotli"]
# ///
# SPDX-License-Identifier: Apache-2.0
"""Draws what README.md begins with, docs/banner.svg and the two buttons below it: uv run tools/banner.py

A machine in the moment in which it divides, and its name with it. Below, the messages of one connection: they begin in
one half and go on in the other. It is a drawing and shows no measurement. Colours, creatures and typefaces are those of
the live page (site/front). The letters become outlines, so the pictures need no typeface."""

import math, random
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parent.parent
WIDTH, HEIGHT, MIDDLE = 1280, 432, 640
INK, PAPER = '#211f22', '#fff9eb'
BLUE, PURPLE = ('#96dbfc', '#5abcf2', '#3395d4'), ('#bfa9fa', '#a58bec', '#7359b2')
PINK, GREEN, ORANGE, CREAM = '#ff84ac', '#6cdda2', '#ffa37c', '#fcf5df'


def typeface(name, **axes):
    font = TTFont(ROOT / f'site/front/fonts/{name}.woff2')
    wanted = {axis.axisTag: axes.get(axis.axisTag, axis.defaultValue) for axis in font['fvar'].axes}
    return instantiateVariableFont(font, wanted)


def glyph(font, letter):
    """A letter's shape, how wide it is and the box around it."""
    shapes, name = font.getGlyphSet(), font.getBestCmap()[ord(letter)]
    box = BoundsPen(shapes)
    shapes[name].draw(box)
    return shapes, name, font['hmtx'][name][0], box.bounds or (0, 0, 0, 0)


def outline(font, letter, x, y, size, turn=0.0):
    """The path of a letter whose middle of the baseline is at x, y."""
    shapes, name, wide, _ = glyph(font, letter)
    s, c, d = size / font['head'].unitsPerEm, math.cos(turn), math.sin(turn)
    pen = SVGPathPen(shapes, lambda it: f'{it:.1f}'.rstrip('0').rstrip('.'))
    shapes[name].draw(TransformPen(pen, (s * c, s * d, s * d, -s * c, x - s * c * wide / 2, y - s * d * wide / 2)))
    return pen.getCommands()


def line_of(font, text, x, y, size, tight=0.0):
    path = ''
    for letter in text:
        wide = glyph(font, letter)[2] * size / font['head'].unitsPerEm
        path += outline(font, letter, x + wide / 2, y, size)
        x += wide + tight
    return path, x


def smooth(points):
    """A closed curve through all points."""
    n, path = len(points), f'M{points[0][0]:.1f} {points[0][1]:.1f}'
    for i in range(n):
        (ax, ay), (bx, by), (cx, cy), (dx, dy) = (points[(i + k) % n] for k in (-1, 0, 1, 2))
        near, far = (bx + (cx - ax) / 6, by + (cy - ay) / 6), (cx - (dx - bx) / 6, cy - (dy - by) / 6)
        path += 'C' + ' '.join(f'{it:.1f}' for it in (*near, *far, cx, cy))
    return path + 'Z'


def cell(grow=0.0, down=0.0):
    """Two halves that still hang together at a neck, a little uneven, as living things are."""
    top, low = [], []
    lobe, far, tall, neck, middle = 292, 285, 150 + grow, 84 + grow, 184 + down
    for i in range(49):
        t = math.pi * i / 48
        x = -math.cos(t)
        side = abs(x) * (lobe + far)
        out = max(0.0, (side - lobe) / far)
        # Outside of a half's middle it is an ellipse, inside it narrows to the neck.
        if side > lobe:
            high = tall * math.sqrt(max(0.0, 1 - out**2.5))
        else:
            high = neck + (tall - neck) * (1 - math.cos(math.pi * side / lobe)) / 2
        wave = 4.5 * math.sin(7 * t + 0.6) * min(1, high / 60)
        at = MIDDLE + math.copysign(side + grow * out, x)
        top.append((at, middle - high - wave))
        low.append((at, middle + high + 4.5 * math.sin(6 * t + 2.1) * min(1, high / 60)))
    return smooth(top + low[-2:0:-1])


STAR = (
    'M-3.5-9Q0-16.7 3.7-8.7L5.3-5.4 10.3-4.8Q16-4.1 12 .3L8.6 4 9.1 8.7Q10 14.4 4.5 11.3L0 9'
    '-4.4 11.3Q-10 14.3-9 8.4L-8.4 3.9-11.6.6Q-16-4-10-4.8L-5.4-5.5Z'
)
BODY = (
    'M-30-12C-39-27-25-39-12-32C-4-42 14-39 20-29C36-31 41-16 34-6C45 4 39 19 30 20'
    'C31 35 15 39 7 32C-1 43-20 41-22 29C-35 32-44 18-35 9C-44 3-42-11-30-12Z'
)


def at(x, y, scale, turn, parts):
    return f'<g transform="translate({x} {y}) scale({scale:.2f}) rotate({turn})">{parts}</g>'


def edge(width):
    return f'stroke="{INK}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"'


def ellipse(x, y, rx, ry, fill, more=''):
    return f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="{rx}" ry="{ry}" fill="{fill}" {more}/>'


def star(x, y, r, turn):
    parts = f'<path d="{STAR}" fill="#ffda36" {edge(2.1)}/>'
    return at(x, y, r / 13, turn, parts + '<path d="M-2.2-4-.6-7.4" stroke="#fff9c3" stroke-width="2.4"/>')


def robot(x, y, r, turn, color):
    def box(x, y, w, h, r, fill, more=''):
        return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" {more}/>'

    line = edge(2.7)
    parts = f'<path d="M1-10 2-21" {line}/>' + ellipse(2, -22, 3.1, 3.1, color, line)
    for side in (-1, 1):
        parts += box(side * 20 - 3, -4, 6, 11, 3, color, line) + box(side * 10 - 3, 13, 6, 6, 3, INK)
    parts += box(-19, -13, 38, 29, 10, INK, line) + box(-19, -14, 38, 28, 10, color, line)
    parts += box(-13, -7.2, 26, 15, 6.8, INK)
    return at(x, y, r / 24, turn, parts + ''.join(ellipse(side * 5.5 + 0.8, 0.5, 2.2, 3.5, PAPER) for side in (-1, 1)))


def visitor(x, y, r, turn):
    """The pink one of the live page: the visitor."""
    parts = f'<path d="{BODY}" transform="translate(0 3)" fill="{INK}" {edge(3.6)}/>'
    parts += f'<path d="{BODY}" fill="#ff78a2" {edge(3.4)}/>'
    parts += '<path d="M-17-25Q-29-30-27-20" stroke="#fff8ed" stroke-width="4.4" stroke-linecap="round" fill="none"/>'
    parts += ellipse(-4, -30, 2.3, 2.3, '#fff8ed')
    for side in (-1, 1):
        ex, ey = side * 10.3 - 2, -6 - side * 1.4
        parts += ellipse(ex, ey, 10.5, 13.2, '#fffefa', edge(2.9)) + ellipse(ex - 3.4, ey, 4.7, 7, INK)
        parts += ellipse(ex - 2.4, ey - 3.2, 1.5, 1.5, '#fff') + ellipse(side * 20, 10, 5, 2.8, '#ee527d')
    return at(x, y, r / 40, turn, parts + f'<path d="M-8 11Q0 19 8 10.5" fill="none" {edge(3)}/>')


def name():
    """The six letters, three in each half. Each stands a little askew, as on the page."""
    font, size = typeface('dynapuff', wght=700), 214
    turns, lifts, gap = (-3.2, 1.6, -2.4, 2.6, -1.6, 3.0), (2, -3, 0, 1, -4, 3), 40
    wide = [glyph(font, it)[2] * size / font['head'].unitsPerEm - 1 for it in 'Amoeba']
    x, path = MIDDLE - gap / 2 - sum(wide[:3]), ''
    for i, letter in enumerate('Amoeba'):
        if i == 3:
            x = MIDDLE + gap / 2
        path += outline(font, letter, x + wide[i] / 2, 252 + lifts[i], size, math.radians(turns[i]))
        x += wide[i]
    return path


def messages(x, end, y):
    """One tick for each message. The first half's, a pause, and then the other half's, on one line."""
    some, ticks, cut = random.Random(4), '', x + (end - x) * 0.52
    at = x + 10
    while at < end - 26:
        if cut - 18 < at < cut + 30:
            at = cut + 36
        color = BLUE[2] if at < cut else PURPLE[2]
        high = some.choice((17, 20, 22, 24)) if some.random() < 0.86 else 11
        ticks += f'<path d="M{at:.0f} {y - 5}v-{high}" stroke="{color}" stroke-width="5"/>'
        at += some.choice((13, 14, 15))
    for spot, fill in ((cut - 14, BLUE[0]), (cut + 34, PURPLE[0]), (end, INK)):
        ticks += f'<circle cx="{spot:.0f}" cy="{y}" r="7.5" fill="{fill}" stroke="{INK}" stroke-width="3"/>'
    return f'<g stroke-linecap="round"><path d="M{x} {y}H{end}" stroke="{INK}" stroke-width="3.4"/>{ticks}</g>'


def picture():
    slogan, end = line_of(typeface('dm-sans', wght=700, opsz=24), 'Split a live machine. Stay connected.', 66, 393, 31)
    halves = ''
    for side, (light, rim, _) in enumerate((BLUE, PURPLE)):
        halves += f'<clipPath id="half{side}"><path d="M{side * MIDDLE} 0h{MIDDLE}v{HEIGHT}h-{MIDDLE}Z"/></clipPath>'
        halves += f'<g clip-path="url(#half{side})"><path d="{cell()}" fill="{rim}"/>'
        halves += f'<path d="{cell(-9, -8)}" fill="{light}"/></g>'
    shine = ''.join(
        f'<path d="{path}" stroke="{PAPER}" stroke-width="{width}" stroke-linecap="round" fill="none"/>'
        for path, width in (('M92 142Q110 104 152 78', 9), ('M174 67 188 61', 9), ('M1186 246Q1176 262 1160 276', 7))
    )
    bubbles = ((262, 66, 9), (452, 92, 6), (150, 272, 7), (520, 270, 8), (780, 98, 7), (1040, 58, 9), (906, 296, 7))
    drops = ''
    for x, y, r in bubbles:
        color = (BLUE if x < MIDDLE else PURPLE)[1]
        drops += f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{color}" stroke-width="2.4"/>'
    crowd = robot(118, 214, 24, -10, GREEN) + robot(356, 66, 23, 8, ORANGE) + robot(332, 304, 22, -6, CREAM)
    crowd += robot(938, 64, 23, 9, PINK) + robot(1000, 304, 22, -8, GREEN) + visitor(1140, 180, 46, 5)
    crowd += star(222, 298, 14, 12) + star(462, 292, 13, -14) + star(818, 296, 13, 10) + star(1066, 82, 14, -10)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}" role="img" aria-labelledby="t">
<!-- SPDX-License-Identifier: Apache-2.0. Drawn by tools/banner.py -->
<title id="t">Amoeba. Split a live machine. Stay connected.</title>
<rect width="{WIDTH}" height="{HEIGHT}" rx="26" fill="{PAPER}"/>
<path d="{cell(5, 5)}" fill="{INK}"/><path d="{cell(3)}" fill="{INK}"/>
{halves}{shine}{drops}
<path d="M{MIDDLE} 62V310" stroke-dasharray="11 11" {edge(4)}/>
{crowd}
<path d="{name()}" fill="{INK}"/>
<path d="{slogan}" fill="{INK}"/>
{messages(end + 44, 1206, 390)}
</svg>
'''


PLAY = '<path d="M-6-8.5Q-6-11-3.8-9.7L8.5-1.8Q11 0 8.5 1.8L-3.8 9.7Q-6 11-6 8.5Z" fill="currentColor"/>'
SCISSORS = (
    f'<g fill="none" {edge(2.7)}><circle cx="-7" cy="-6.5" r="3.4"/><circle cx="-7" cy="6.5" r="3.4"/>'
    '<path d="M-4-4.7 10 6M-4 4.7 10-6"/></g>'
)


def button(text, icon, color):
    path, end = line_of(typeface('dm-sans', wght=700, opsz=18), text, 57, 32.5, 19)
    wide = round(end + 26)
    parts = ''.join(
        f'<rect x="2" y="{y}" width="{wide}" height="46" rx="23" fill="{fill}" {edge(2.6)}/>'
        for y, fill in ((6, INK), (2, color))
    )
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide + 4} 54" role="img" aria-labelledby="t">
<!-- SPDX-License-Identifier: Apache-2.0. Drawn by tools/banner.py -->
<title id="t">{text}</title>
{parts}<g transform="translate(35 25)" color="{INK}">{icon}</g><path d="{path}" fill="{INK}"/>
</svg>
'''


for file, drawing in (
    ('banner', picture()),
    ('button-film', button('Watch the film (2:50)', PLAY, '#ffd440')),
    ('button-site', button('Split a machine yourself', SCISSORS, PAPER)),
):
    (ROOT / f'docs/{file}.svg').write_text(drawing)
