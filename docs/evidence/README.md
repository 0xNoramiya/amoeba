<!-- SPDX-License-Identifier: Apache-2.0 -->
# Evidence

What the commands said, as they said it. The first line of a file names the command, the day and the machine. The directories are in the order in which the parts were made:

| | |
|---|---|
| `m0` | the server: can it run virtax, and does the rig pass on it |
| `m1` | a division by hand on virtax, and what happens when a step is left out |
| `m2`, `m3` | random numbers in copies of a machine, and the guest service |
| `m4` | the daemon: divisions that work, and ones that are made to fail |
| `m5` | families: newcomers, draining, watching, the first soak |
| `m6` | the model of the gate |
| `m7` | the pause, one change at a time |
| `m8` | the demo with one room |
| `m9` | one caller isolated |
| `m10` | the third soak, the disk that stops, a fresh clone |
| `m11` | groups: rooms that are never split, the demo with 16 of them, callers from outside |
| `m12` | what a review found: each test failing on the code before (`*-before.txt`) and passing after, then everything once more |
| `m13` | rooms behind one port: what it rests on, each fault with the test that found it (`*-before.txt`), callers from outside, then everything once more |
| `m14` | help for programs that want it: a command before and after, groups that stay, who moved, calling the first machine (`*-before.txt` without it), then everything once more |
| `m15` | a second server: "Run it" on it while it was blank, the pause with a pool that other servers can reach, the network between the two |
| `m16` | a Postgres that divides: before the daughter followed (`follow-before.txt`), before two faults were found (`follow-before-fixes.txt`, 84 divisions, and `clock-before.txt`), then the final code. `no-pause-first.txt` is an earlier run of `no-pause.txt`. `e2e.txt` is every test and stops at one that still expected what a daemon used to do when it came back; `hooks.txt` is that test corrected, `e2e-rest.txt` those after it |

A test that failed is here too, where it found something. "The tree of milestone 7" in a first line is the code as it was when `m7` was made.
