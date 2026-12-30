<!-- SPDX-License-Identifier: Apache-2.0 -->
# isolate: one caller in a machine of their own

    amoeba isolate MACHINE --caller ADDRESS:PORT [--swap FILE]

`isolate` moves one caller to a machine of their own while their connection stays open. It is a [division](divide.md) in which one connection moves instead of half of them. Say somebody is in a shell on your server who should not be. Cutting them off tells them so. This leaves them where they think they are, with their session as it was and the command they were running included. Their machine can reach no other machine, and secrets in it can be replaced by fakes.

It is meant for machines that are your own.

## Setup

The machine must belong to a family (`amoeba adopt`), and it has to have only one net: our program sits at the family's. The caller is named by the address and port they call from.

The file of `--swap` has a secret and a fake of the same length on each line, 8 bytes or more.

## How it works

**The daughter has that one caller, and gets no newcomers.** If the caller was in a [group](divide.md#groups), they are taken out of it, and the others stay together. The daughter does not divide, and a watched family does not count it.

**It reaches no other machine**, for two reasons that do not depend on each other:

- virtax starts it on a network of its own, with no other machine on it and no way to the outside (`Egress::Nothing`).
- Our program at its tap drops whatever is not ARP or part of a connection of the family that belongs to this daughter.

virtax's rules alone hold until our program is there, and after it is gone. They let two things through that our program does not: questions to virtax's name server, and the services of the cluster. So the program is attached while virtax still starts the daughter, and if the daughter has sent anything before the program was there, the division is called off. The program stays at the tap until virtax says that the daughter has stopped, also when a division is called off and virtax does not answer, or when the daemon starts again.

The daughter's network goes with it. One that was left behind, because virtax did not answer, is removed before the family's next division (`e2e/alone.py`, [`m12`](evidence/m12/alone.txt)).

**With `--swap`, secrets in the daughter are replaced by fakes before the caller receives anything from it.** They are replaced in every file and in the memory of every process, again and again until a search finds none. If one is left, the division is called off and the caller stays where they are. The secrets are not sent into the machine. The guest service gets a mask of random bytes and the secret with that mask over it, so that this is not one more place where they can be found.

**virtax's own secrets are taken off the daughter, whether you swap or not**: from then on virtax tells it none. When you change a secret because of that caller, the mother gets the new one and the daughter does not. A file virtax wrote with a secret in it keeps its fake if you name the secret in the file of `--swap`. Without a fake, virtax removes the file, and the caller can see that it is gone.

**Everything at its tap is recorded** in `/var/lib/amoeba/recorded/MACHINE.pcap`, which only root can read, up to 256 MiB. The daughter goes with `amoeba retire MACHINE --drain`. The recording stays until you remove it.

## Limits

- **It does not clean the mother.** Whatever that caller started, changed or left there is still there, and runs. So does a second connection of theirs, until you isolate that too.
- **What the daughter sends before the fakes are in place is real.** Its programs run from the moment it starts, and the swap takes a while after that. If a command of the caller's reads the secret just then, they see it. The command's output is part of their connection by then, and leaving it out would break that.
- **Only secrets that lie there as they are are replaced.** Not one that is encoded, encrypted, compressed, or put together from parts when it is needed.
- **Files and the memory of processes, nothing else.** Not the kernel's own memory, as buffers of pipes and sockets, nor free pages, nor blocks of deleted files on the disk. A caller who is root in the daughter and reads the raw disk or the kernel's memory may find one there. A page that is freed after the swap can even get the real secret back: virtax gives a freed page the content it had at the capture (its issue 2109, closed as meant to be so).
- **It is not a disguise.** `/run/amoeba/born` says that the machine is a daughter, it has another address of its own, all other callers have gone at the same moment, and nothing outside answers. A caller who looks for it will find out.

## Run it

```sh
. ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh
python3 e2e/isolate.py    # a shell with a running command moves, and the secret in it is a fake
python3 e2e/alone.py      # the daughter reaches no other machine, also while our program is not at its tap
```

## Raw output

[`m12/isolate.txt`](evidence/m12/isolate.txt) and [`m12/alone.txt`](evidence/m12/alone.txt), on `amoeba`, 26 December 2026.
