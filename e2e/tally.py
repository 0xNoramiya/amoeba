# SPDX-License-Identifier: Apache-2.0
"""Counts what goes wrong in e2e/soak.py, and decides whether the run has failed."""

import collections, re

# The daemon's message when a division was called off and the mother kept all callers. If the gate could not be lifted,
# the message begins with that instead, and the division counts as failed.
CALLED_OFF = 'the division was called off, and nobody lost a connection: '


class Tally:
    """A division that is called off costs its callers a pause but no connection, so it is counted separately. Anything
    else that goes wrong is a failure, and so is calling off more than 1 in 100 divisions."""

    def __init__(self):
        self.wrong, self.off = collections.Counter(), collections.Counter()

    def went_wrong(self, kind):
        self.wrong[self.kind(kind)] += 1

    def not_divided(self, why):
        why = why.removeprefix('amoeba: ')
        if why.startswith(CALLED_OFF):
            self.off[self.kind(why.removeprefix(CALLED_OFF))] += 1
        else:
            self.went_wrong(f'dividing: {why}')

    @staticmethod
    def kind(what):
        """Removes the ids of machines, points and disks, so that equal messages are counted together."""
        return re.sub(r'(mch|pnt|dsk)_\w+', r'\1', what)[:200]

    def verdict(self, divisions):
        """The lines to print at the end, and whether the soak has failed."""
        off = sum(self.off.values())
        many = off * 100 > divisions
        said = [
            f'{off} of {divisions} divisions were called off'
            + (', and more than 1 in 100 is a failure' if many else '')
        ]
        said += [f'{count:7}  {kind}' for kind, count in self.off.most_common()]
        if self.wrong:
            said += [f'{sum(self.wrong.values())} failures of {len(self.wrong)} kinds'] + [
                f'{count:7}  {kind}' for kind, count in self.wrong.most_common()
            ]
        failed = bool(self.wrong) or many
        return said + ['failed' if failed else 'pass'], failed
