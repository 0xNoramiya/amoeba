#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests e2e/tally.py: when a soak counts as failed. Needs no virtax: python3 e2e/tally_test.py"""

import unittest
from tally import Tally

OFF = 'amoeba: the division was called off, and nobody lost a connection: not ready after 5s'


def soak(divisions, off=0, others=()):
    it = Tally()
    for _ in range(off):
        it.not_divided(OFF)
    for why in others:
        it.not_divided(why)
    said, failed = it.verdict(divisions)
    return '\n'.join(said), failed


class When(unittest.TestCase):
    def test_a_division_that_is_called_off_is_counted_by_itself(self):
        said, failed = soak(1000, off=1)
        self.assertFalse(failed, said)
        self.assertIn('1 of 1000 divisions were called off', said)
        self.assertIn('not ready after 5s', said)

    def test_the_number_is_always_said(self):
        self.assertIn('0 of 1000 divisions were called off', soak(1000)[0])

    def test_more_than_one_in_a_hundred_is_a_failure(self):
        self.assertFalse(soak(1000, off=10)[1])
        self.assertTrue(soak(1000, off=11)[1])
        self.assertTrue(soak(40, off=1)[1])

    def test_a_division_that_fails_otherwise_is_a_failure(self):
        for why in (
            'amoeba: the daemon ended before it answered: see its log',
            'amoeba: the division was called off, but 3 connections are still behind the gate: not permitted. The '
            'daemon goes on trying to lift it: not ready after 5s',
        ):
            self.assertTrue(soak(1000, others=[why])[1], why)

    def test_whatever_goes_wrong_with_a_caller_is_a_failure(self):
        it = Tally()
        it.went_wrong('callers: lost=1 hung=0 wrong=0 quiet_unanswered=0')
        self.assertTrue(it.verdict(1000)[1])


if __name__ == '__main__':
    unittest.main()
