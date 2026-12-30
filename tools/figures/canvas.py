# SPDX-License-Identifier: Apache-2.0
"""A few shapes and words as SVG, in one style for all figures. Colours are named by what they mean, and become two
sets of values at the end, for GitHub's light and dark mode. Nothing is loaded from outside: the letters are those of
the reader's own system, so widths are estimated and boxes leave room."""

from xml.sax.saxutils import escape

WIDE, NARROW = 760, 380
FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', Helvetica, Arial, sans-serif"  # GitHub's own
MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace"

# mother, daughter and ours were checked to be apart for people who don't see all colours, on both grounds.
LIGHT = {
    'ground': '#ffffff',
    'ink': '#1f2328',
    'soft': '#59636e',
    'grid': '#d1d9e0',
    'panel': '#f6f8fa',
    'quiet': '#afb8c1',
    'mother': '#257de0',
    'daughter': '#f47230',
    'ours': '#00b894',
    'mother-wash': '#e5f0fc',
    'daughter-wash': '#fdece3',
    'ours-wash': '#dff6f1',
    'on-fill': '#ffffff',
}
DARK = {
    'ground': '#0d1117',
    'ink': '#f0f6fc',
    'soft': '#9198a1',
    'grid': '#3d444d',
    'panel': '#151b23',
    'quiet': '#656c76',
    'mother': '#338ced',
    'daughter': '#e76624',
    'ours': '#00a888',
    'mother-wash': '#12283f',
    'daughter-wash': '#35201a',
    'ours-wash': '#0c2c2b',
    'on-fill': '#ffffff',
}

# Widths of Helvetica's letters from the space on, in thousandths of the size.
WIDTHS = [
    *(278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, *[556] * 10, 278, 278),
    *(584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667),
    *(778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556),
    *(278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500),
    *(334, 260, 334, 584),
]


def wide(words, size, bold=False, mono=False):
    """About how wide the words are, on the generous side."""
    if mono:
        return len(words) * size * 0.61
    letters = sum(WIDTHS[ord(it) - 32] if 32 <= ord(it) < 127 else 600 for it in words)
    return letters * size / 1000 * (1.16 if bold else 1.1)


def lines_of(words, width, size, bold=False):
    lines = ['']
    for word in words.split():
        longer = f'{lines[-1]} {word}'.strip()
        if lines[-1] and wide(longer, size, bold) > width:
            lines.append(word)
        else:
            lines[-1] = longer
    return lines


def number(x):
    return f'{x:.1f}'.removesuffix('.0')


class Canvas:
    def __init__(self, width):
        self.width, self.height, self.parts = width, 0, []
        self.narrow = width < 500

    def add(self, part, bottom):
        self.parts.append(part)
        self.height = max(self.height, bottom)

    def text(self, x, y, words, size=13, role='ink', anchor='start', bold=False, mono=False, over=False):
        """One line. `y` is where the letters stand on. `over` other things, it keeps a rim of the ground around it."""
        extra = f' text-anchor="{anchor}"' if anchor != 'start' else ''
        extra += ' font-weight="600"' if bold else ''
        extra += f' font-family="{MONO}"' if mono else ''
        extra += ' stroke="@ground" stroke-width="4" stroke-linejoin="round" paint-order="stroke"' if over else ''
        self.add(
            f'<text x="{number(x)}" y="{number(y)}" font-size="{size}" fill="@{role}"{extra}>{escape(words)}</text>',
            y + size * 0.3,
        )

    def para(self, x, y, words, width, size=12, role='soft', anchor='start', bold=False):
        """Several lines. Answers where the next one would stand."""
        for line in lines_of(words, width, size, bold):
            self.text(x, y, line, size, role, anchor, bold)
            y += size * 1.35
        return y

    def rect(self, x, y, w, h, role='panel', r=0, edge=None, dash=None, thick=1):
        extra = f' rx="{number(r)}"' if r else ''
        extra += f' stroke="@{edge}" stroke-width="{thick}"' if edge else ''
        extra += f' stroke-dasharray="{dash}"' if dash else ''
        fill = f'@{role}' if role else 'none'
        self.add(
            f'<rect x="{number(x)}" y="{number(y)}" width="{number(w)}" height="{number(h)}" fill="{fill}"{extra}/>',
            y + h,
        )

    def line(self, *points, role='grid', thick=1, dash=None, arrow=False, back=False):
        """From point to point, with a head at the end, or at both."""
        extra = f' stroke-dasharray="{dash}"' if dash else ''
        ways = 'M' + ' L'.join(f'{number(x)} {number(y)}' for x, y in points)
        self.add(
            f'<path d="{ways}" fill="none" stroke="@{role}" stroke-width="{thick}" stroke-linejoin="round"'
            f' stroke-linecap="{"butt" if dash or thick > 4 else "round"}"{extra}/>',
            max(y for _, y in points),
        )
        if arrow:
            self.head(points[-2], points[-1], role)
        if back:
            self.head(points[1], points[0], role)

    def behind(self, since, first=0):
        """Puts what was drawn last, from part `since` on, behind what stands from part `first` on."""
        last = self.parts[since:]
        del self.parts[since:]
        self.parts[first:first] = last

    def head(self, before, at, role):
        (x0, y0), (x, y) = before, at
        far = ((x - x0) ** 2 + (y - y0) ** 2) ** 0.5 or 1
        dx, dy = (x - x0) / far, (y - y0) / far
        tip = (x + dx * 1.5, y + dy * 1.5)
        sides = [(x - dx * 7 - side * dy * 4.5, y - dy * 7 + side * dx * 4.5) for side in (1, -1)]
        shape = ' '.join(f'{number(a)},{number(b)}' for a, b in (tip, *sides))
        self.add(f'<polygon points="{shape}" fill="@{role}"/>', y + 4)

    def dot(self, x, y, r=4, role='ink', ring=True, hollow=False):
        if hollow:
            body = f'fill="@ground" stroke="@{role}" stroke-width="2"'
        else:
            body = f'fill="@{role}"' + (' stroke="@ground" stroke-width="2"' if ring else '')
        self.add(f'<circle cx="{number(x)}" cy="{number(y)}" r="{number(r)}" {body}/>', y + r)

    def cross(self, x, y, r=4, role='ink', thick=2):
        self.add(
            f'<path d="M{number(x - r)} {number(y - r)} L{number(x + r)} {number(y + r)} '
            f'M{number(x + r)} {number(y - r)} L{number(x - r)} {number(y + r)}"'
            f' stroke="@{role}" stroke-width="{thick}" stroke-linecap="round"/>',
            y + r,
        )

    def box(self, x, y, w, h, title, words='', role='panel', edge='grid', size=13, small=11.5, dash=None, middle=False):
        """A box with a title, and words below it that are wrapped. Answers where its words end."""
        self.rect(x, y, w, h, role, 6, edge, dash)
        at, anchor = (x + w / 2, 'middle') if middle else (x + 10, 'start')
        y += size + 6
        for line in lines_of(title, w - 18, size, True):
            self.text(at, y, line, size, 'ink', anchor, True)
            y += size * 1.3
        return self.para(at, y + 1, words, w - 18, small, 'soft', anchor) if words else y

    def svg(self, name, title, says, colours):
        """The whole picture. `says` is what it shows, for somebody who does not see it."""
        height = number(self.height + 8)
        body = '\n'.join(self.parts)
        whole = (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.width}" height="{height}"'
            f' viewBox="0 0 {self.width} {height}" role="img"'
            f' aria-labelledby="{name}-t {name}-d" font-family="{FONT}">\n'
            f'<title id="{name}-t">{escape(title)}</title>\n<desc id="{name}-d">{escape(says)}</desc>\n'
            f'<rect width="{self.width}" height="{height}" fill="@ground"/>\n{body}\n</svg>\n'
        )
        # The longest names first: `mother` begins `mother-wash`.
        for role in sorted(colours, key=len, reverse=True):
            whole = whole.replace(f'"@{role}"', f'"{colours[role]}"')
        return whole
