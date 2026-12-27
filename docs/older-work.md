<!-- SPDX-License-Identifier: Apache-2.0 -->
# Older work

What Amoeba's parts have in common with what others did before, and where they differ. What we claim is in the [README](../README.md#what-is-new-here).

- **Connections that go on while their machine changes servers:** live migration ([Clark et al., NSDI 2005](https://www.usenix.org/conference/nsdi-05/live-migration-virtual-machines)), and virtax's own [Move](https://docs.virtax.dev/build/move). One machine before, and one after. [Move and Amoeba](move.md) compares the two.
- **Live flows divided between copies of a machine:** Split/Merge ([Rajagopalan et al., NSDI 2013](https://www.usenix.org/conference/nsdi13/technical-sessions/presentation/rajagopalan)). It adds and removes replicas of virtual middleboxes, such as an intrusion detection system, and moves the state of single flows between them while a switch leads the packets along. The flows pass through a middlebox and end elsewhere, and its program is ported to a library that knows which state belongs to which flow. Here the connections end in the machine, and the program is as it was.
- **A connection given to the server that has what was asked for, once the request is read:** TCP handoff in LARD ([Pai et al., ASPLOS 1998](https://doi.org/10.1145/291069.291048)). A front end accepts the connection, reads the request and hands the open connection to a server behind it, which answers the client itself. Programs stay as they are, and both kernels need an addition for it.
- **A handshake begun in one place and finished in another:** [US patent 9,749,354](https://patents.google.com/patent/US9749354B1/en) (Amazon, filed in 2015). A network device answers with a SYN cookie and, when the client's acknowledgement comes, sends the cookie on to a host, which takes the connection over. And in [fcvm](https://github.com/ejc3/fcvm), which restores clones of Firecracker machines, a clone could finish a handshake that its source had begun. There that is a defect, and [pull request 2124](https://github.com/ejc3/fcvm/pull/2124) makes clones refuse it.
- **Cloning machines to take load:** SnowFlock (Lagar-Cavilla et al., EuroSys 2009) and Kaleidoscope (Bryant et al., EuroSys 2011).
- **Moving one attacker's session to a decoy:** honey-patches (Araujo et al., CCS 2014).
- **Making a connection say its sequence number by provoking an acknowledgement:** `killcx`.
- **Memory a library wants wiped in a copy:** BoringSSL and `MADV_WIPEONFORK`.
- **Forking whole clusters with the connections inside them:** k7d.
- **Random numbers that repeat in copied machines** are a known problem, and others repair it too. We do it because a clean division needs it, not as something new.
