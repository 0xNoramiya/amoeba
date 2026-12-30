#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests e2e/lab.py: what a test does when the division it waits for never happens.
  python3 e2e/lab_test.py
It needs no virtax: a script in place of sudo simulates the daemon and its journal."""

import os, subprocess, sys, tempfile, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REFUSED = (
    'amoeba: the disk is too slow for her now: it takes 125 MB a second, so her 545 MB would take about 4 '
    's, and 2 s is the most it may (--written-within). Nothing was done to her'
)
SLOW = (
    'amoeba: the division was given up before anybody had to wait: the disk has become slow: 89 of her 545 MB '
    'were written after 0.6 s, so all of them would take about 4 s, and 2 s is the most it may (--written-within)'
)
OFF = 'amoeba: the division was called off, and nobody lost a connection: not ready after 5s'
# This script replaces sudo. The order to divide writes to the journal at once and answers after TAKES seconds. A
# program that follows the journal gets what is written from then on, or from the cursor it names. It starts after LATE
# seconds.
SUDO = '''#!/bin/sh
journal=$(dirname "$0")/journal
case $* in
amoeba*) printf "$JOURNAL" >> "$journal"; sleep "$TAKES"; echo "$ANSWER"; exit "$CODE";;
*--show-cursor*) tail -n 1 "$journal"; echo "-- cursor: $(wc -l < "$journal")";;
*--after-cursor=*) sleep "$LATE"; exec tail -n +$((${*##*--after-cursor=} + 1)) -f "$journal";;
journalctl*) sleep "$LATE"; exec tail -n 0 -f "$journal";;
esac
'''


def played(does, journal, answer, code, takes='0.3', late='0'):
    """Runs these lines of a test, for a minute at most, and returns the exit code and the output."""
    with tempfile.TemporaryDirectory() as place:
        with open(os.path.join(place, 'sudo'), 'w') as f:
            f.write(SUDO)
        os.chmod(os.path.join(place, 'sudo'), 0o755)
        with open(os.path.join(place, 'journal'), 'w') as f:
            f.write('  estimated: 9.0 ms\n  gate: 9.0 ms\nwhat an earlier division said\n')
        env = {
            **os.environ,
            'PATH': place + ':' + os.environ['PATH'],
            'PYTHONPATH': HERE,
            'VIRTAX_API': 'none:0',
            'JOURNAL': journal,
            'ANSWER': answer,
            'CODE': str(code),
            'TAKES': takes,
            'LATE': late,
        }
        with open(os.path.join(place, 'said'), 'w+') as said:
            r = subprocess.run(
                [sys.executable, '-c', 'from lab import *\n' + does], env=env, stdout=said, stderr=said, timeout=60
            )
            said.seek(0)
            return r.returncode, said.read()


class Refused(unittest.TestCase):
    def test_a_division_that_is_refused_ends_the_test_and_says_why(self):
        code, said = played(
            'at_the_gate("m", "estimated"); print("went on")',
            'dividing m, generation 0, of the family m\\n',
            REFUSED,
            1,
        )
        self.assertEqual(code, 1, said)
        self.assertIn(REFUSED, said)
        self.assertNotIn('went on', said)

    def test_one_that_gets_there_does_not(self):
        code, said = played(
            'it = at_the_gate("m"); print("went on", it.communicate()[0])',
            '  estimated: 1.0 ms\\n  gate: 2.0 ms\\n',
            'divided',
            0,
            takes='3',
        )
        self.assertEqual(code, 0, said)
        self.assertIn('went on divided', said)

    def test_nor_does_one_that_is_called_off(self):
        code, said = played(
            'it = at_the_gate("m", "open"); print("went on", it.communicate()[0])',
            '  gate: 2.0 ms\\ncalled off: not ready after 5s\\n',
            OFF,
            1,
        )
        self.assertEqual(code, 0, said)
        self.assertIn('went on ' + OFF, said)

    def test_nothing_is_missed_when_the_journal_is_slow_to_begin(self):
        code, said = played(
            'it = at_the_gate("m", "estimated"); print("went on", it.communicate()[0])',
            '  estimated: 1.0 ms\\n',
            SLOW,
            1,
            late='1',
        )
        self.assertEqual(code, 0, said)
        self.assertIn('went on ' + SLOW, said)

    def test_what_an_earlier_division_said_does_not_count(self):
        code, said = played(
            'at_the_gate("m", "estimated"); print("went on")',
            'dividing m, generation 0, of the family m\\n',
            REFUSED,
            1,
            late='1',
        )
        self.assertEqual(code, 1, said)
        self.assertIn(REFUSED, said)

    def test_who_waits_for_a_daughter_is_told_that_there_is_none(self):
        code, said = played(
            'it = at_the_gate("m"); until_made(it, lambda: []); print("went on")', '  gate: 2.0 ms\\n', OFF, 1
        )
        self.assertEqual(code, 1, said)
        self.assertIn(OFF, said)
        self.assertNotIn('went on', said)

    def test_and_gets_her_when_there_is_one(self):
        code, said = played(
            (
                'at = time.monotonic(); it = at_the_gate("m"); print("made", until_made(it, lambda: ["d"] if '
                'time.monotonic() > at + 2 else []))'
            ),
            '  gate: 2.0 ms\\n',
            'divided',
            0,
            takes='4',
        )
        self.assertEqual(code, 0, said)
        self.assertIn("made ['d']", said)


if __name__ == '__main__':
    unittest.main()
