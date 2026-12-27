<!-- SPDX-License-Identifier: Apache-2.0 -->
# isolate

Move one caller to a machine of their own, without them noticing.

    amoeba isolate MACHINE --caller ADDRESS:PORT [--swap FILE]

It is a division (`docs/divide.md`) in which one connection moves instead of half of them. Say somebody is in a shell on your server who should not be. Cutting them off tells them so. This leaves them where they think they are, with their session as it was, the command they were running included.

It is meant for machines that are your own.

## What the daughter is

- She has that one caller, and gets no newcomers. If the caller was in a group (`docs/divide.md`), they are taken out of it, and the others stay together. She does not divide, and a watched family does not count her.
- She reaches nobody, for two reasons that do not depend on each other. virtax starts her on a network of her own, with no other machine on it and no way to the outside (`Egress::Nothing`). And our program at her tap drops whatever is not ARP or part of a connection of the family that is hers.
- virtax's rules alone hold until our program is there, and after it is gone. They let two things through that our program does not: questions to virtax's name server, and the services of the cluster. So the program is attached while virtax still starts her, and if she has sent anything before it was there, the division is called off. It stays at her tap until virtax says that she has stopped, also when a division is called off and virtax does not answer, or when the daemon starts again.
- Her network goes with her. One that was left behind, because virtax did not answer, is removed before the family's next division (`e2e/alone.py`, `docs/evidence/m12/`).
- With `--swap`, secrets in her are replaced by fakes before the caller hears from her. The file has a secret and a fake of the same length on each line, 8 bytes or more. They are replaced in every file and in the memory of every process, again and again until a search finds none. If one is left, the division is called off and the caller stays where they are.
- virtax's own secrets are taken off her, whether you swap or not: from then on virtax tells her none. When you change one because of that caller, the mother gets the new one and the daughter does not. A file virtax wrote with a secret in it keeps its fake if you name the secret in the file of `--swap`. Without a fake, virtax removes the file, and the caller can see that it is gone.
- Everything at her tap is recorded in `/var/lib/amoeba/recorded/MACHINE.pcap`, which only root can read, up to 256 MiB. She goes with `amoeba retire MACHINE --drain`. The recording stays until you remove it.

The secrets are not sent into the machine. The guest service gets a mask of random bytes and the secret with that mask over it, so that it is not one more place where they can be found.

## What it does not do

- **It does not clean the mother.** Whatever that caller started, changed or left there is still there, and runs. So does a second connection of theirs, until you isolate that too.
- **What is said before the fakes are in place is real.** The daughter's programs run from the moment she wakes up, and the swap takes a while after that. If a command of the caller's reads the secret just then, they see it. What it said is part of their connection by then, and leaving it out would break that.
- **Only secrets that lie there as they are.** Not one that is encoded, encrypted, compressed, or put together from parts when it is needed.
- **Files and the memory of processes, nothing else.** Not the kernel's own memory, as buffers of pipes and sockets, nor free pages, nor blocks of deleted files on the disk. Who is root in her and reads the raw disk or the kernel's memory may find one there. A page that is freed after the swap can even get the real secret back: virtax gives a freed page the content it had at the capture (its issue 2109, closed as meant to be so).
- **It is not a disguise.** `/run/amoeba/born` says that she is a daughter, she has another address of her own, all other callers have gone at the same moment, and nothing outside answers. Who looks for it will find out.
- She has to have only one net: our program sits at the family's.
