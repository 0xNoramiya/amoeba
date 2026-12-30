<!-- SPDX-License-Identifier: Apache-2.0 -->
# Archive

This branch has no program. It keeps commits that `main` does not contain: development branches, and states of the code that a measurement was made with. The outputs in `docs/evidence/` on `main` name such commits, and each of them can be reached from here:

    git clone https://github.com/0xNoramiya/amoeba && cd amoeba
    git checkout COMMIT

`python3 tools/archive.py origin/main origin/archive`, on `main`, checks that every named commit is there.

The branches ended at these commits. All others are before one of them. Where no branch is named, the commit was only used for a measurement or replaced by a later version of itself.

| Commit | Date | Branch | Subject |
|---|---|---|---|
| 3c3e3ec | 29 December, 16:23 | film | The four worlds of the Minecraft scene get their cows more slowly |
| bf76d89 | 27 December, 22:39 | late-test | Check pushes to next, and nothing else |
| 08857fc | 27 December, 22:39 | late-wrong | Check pushes to next, and nothing else |
| 966c5c1 | 27 December, 22:39 | later | Check pushes to next, and nothing else |
| 009b586 | 28 December, 04:15 | newcomers | The numbers of how long newcomers wait, before and after |
| eb900e6 | 27 December, 22:39 | repair | Check pushes to next, and nothing else |
| a8f3d65 | 28 December, 22:57 | room | What virtax 0.1.25 changes for a family, and every run on it |
| 6fbc4af | 30 December, 05:15 | site | site: what the pause on the page is, and what was not tried |
| 072f4e9 | 28 December, 00:12 | sooner | Take over the Minecraft tests and virtax 0.1.24 |
| 738d6a0 | 27 December, 22:39 | sooner-wrong | Check pushes to next, and nothing else |
| 90c67f6 | 27 December, 22:39 | tag-docs | Check pushes to next, and nothing else |
| 5e54f35 | 28 December, 00:03 |  | scratch: the test of the newcomers with the daemon as it was, for virtax 0.1.24 |
| 727da22 | 27 December, 08:23 |  | A daughter is told where the first machine is before her callers' copies are reset |
| 91a7268 | 27 December, 11:38 |  | wip one world |
| 96a7ebd | 27 December, 18:10 |  | wip sooner: Postgres, and what a point waits for |
| 9be9f16 | 27 December, 11:44 |  | Say what a daughter takes with her when she goes, and --stateful |
| 9ecff8d | 27 December, 08:23 |  | A daughter is told where the first machine is before her callers' copies are reset |
| ad6a584 | 27 December, 13:24 |  | wip one world: it stands still between the owner's two commands |
| e47a965 | 28 December, 05:33 |  | The disk tests tell the daemon how long the disk may take |
| fd6a9f6 | 28 December, 03:53 |  | scratch: stop when they are cut off |
