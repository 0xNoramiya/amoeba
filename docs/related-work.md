<!-- SPDX-License-Identifier: Apache-2.0 -->
# Related work

What Amoeba shares with earlier work, and where it differs. What we claim is in the [README](../README.md#contributions).

**What we searched, and when.** On 26 December 2026 we read the works on handing over connections and handshakes ([3], [8], [11], [12]). On 30 December we searched the web for papers, patents, blogs and code that divide the open connections of a running VM between it and its copy, or that finish in one machine a handshake begun in another. The result:

- **Dividing connections between a VM and its clone** is described in a US patent filed in 2010 [20]. We found no implementation from before this hackathon, and no measurement.
- **Finishing in one copy of a VM the handshake that the other copy began, on purpose,** we found nowhere. Several works finish a handshake in another machine, by other means [11], [22], and one repairs it as a defect [12].

This was no systematic review, and a search can miss something. We found two more works on cloning VMs to add capacity but could not open the papers, so we do not describe them: Nephele ([EuroSys 2023](https://doi.org/10.1145/3552326.3587454)) and FlurryDB ([SYSTOR 2011](https://doi.org/10.1145/1987816.1987818)).

| Work | What it does | How Amoeba differs |
|---|---|---|
| Overload control by cloning: US patent 9,141,420 [20] | An overloaded VM is cloned, the clone keeps its address, and a dispatcher in front shares the sessions out between the two. Sessions that belong together can stay together, and clients notice nothing. | **The nearest relative of Amoeba as a whole**, and older. It describes how sessions are chosen and routed. What clients send is buffered meanwhile, but what the VM sends "may continue to be forwarded". It does not mention TCP. Amoeba stops what the mother sends too, because in the model [a connection breaks without that](design.md#the-invariant-and-the-model). It also says nothing of the copies of connections that stay behind in each half, or of random numbers that both would draw. |
| Live migration [1], virtax's Move [2] | A running VM goes to another server, and its connections go with it. | One VM before and one after. Amoeba makes two and divides the connections between them. [Both measured](move.md) |
| Split/Merge [3] | Adds and removes replicas of virtual middleboxes, and moves the state of single flows between them while a switch steers the packets. | The flows pass through a middlebox and end elsewhere, and its program is ported to a library that knows which state belongs to which flow. Here the connections end in the VM, and the program is not changed. |
| SnowFlock [4] | Forks a running VM into many clones on many servers in less than a second. | Each clone gets a new IP address, and connections from outside go only to the parent. |
| Kaleidoscope [5] | Clones a running server VM when load rises, and puts the clones behind a load balancer. | It "does not hand off live connections from the parent to clone": those that are open stay with the parent, and the clone gets new ones. |
| k7d [6] | Forks a VM or a whole cluster of VMs at one instant, with the connections among them. Each copy lives in its own network namespace with the same addresses. | A connection inside the cluster exists afterwards in every copy, complete with both ends. Here the other end is outside and exists once, so each connection has to go on with exactly one copy. |
| Remus [16] | Keeps a second server ready to take over a VM: checkpoints it up to forty times a second, and holds all that it sends until the checkpoint has arrived there. So no client knows more than the copy, and its connections survive the change. | The same rule as our gate, and older. There one copy continues, after a failure, and everything waits at each checkpoint. Here both continue at once, only the connections that move wait, one time, and each of them goes to one of the two. |
| One end of a TCP connection given to another host: TCP Migrate [17], Migratory TCP [18], Linux's `TCP_REPAIR` [19] | The first two extend TCP itself. The third reads the state of a socket out of one kernel and writes it into another, which is how containers are moved. European patent 3,046,028 [21] moves sessions to a new VM in this way when load rises, with a changed guest kernel and a load balancer that queues what the client sends. | Here no state is read out or written, and TCP is not extended: the whole kernel is copied, and what is decided is which copy goes on. |
| Honey-patches [7] | When an attack is detected, checkpoints the attacker's process and moves that one session to a decoy, with an extended CRIU, TCP repair and a proxy in front. | The nearest relative of [`amoeba isolate`](isolate.md). It works on processes, needs a patch in the program that detects the attack, and relays the connection through a proxy. |
| TCP handoff in LARD [8] | A front end accepts a connection, reads the request, and hands the open connection to the server that has the content. That server answers the client itself. | Same aim as [groups that are named in the request](group-by.md). There the state of the connection is transferred by an addition to both kernels. Here nothing is transferred, because the two kernels share the secret of their SYN cookies. |
| SYN cookies [9], [10] | A server answers a SYN without storing anything: the state is encoded in its initial sequence number, with a secret. | We use Linux's own, unchanged. What is ours is that the kernel that finishes a handshake is a copy of the one that began it. |
| A handshake finished elsewhere: US patent 9,749,354 [11] | A network device answers with a SYN cookie, and sends the cookie on to a host when the client acknowledges. The host takes the connection over. | The device and the host are made to work together. Two halves of a divided VM share the secret by origin, and their kernels are not changed. |
| A SYN proxy whose nodes share a secret: AWS [22] | Any proxy node can check the cookie that another node sent. It then passes the client's acknowledgement on to a server, where a kernel module finishes the handshake with it. | Both sides are made for this, and the proxies are given a common secret. Here it is the copied kernel's own secret, and the kernel that finishes the handshake is not changed. |
| The same as a defect: fcvm [12] | Clones of a Firecracker VM could finish a handshake that their source had begun. A pull request makes them refuse it. | There it is a fault to be repaired. Here it is the mechanism. |
| killcx [13] | Closes a TCP connection by making one end reveal its sequence numbers with a forged packet, and then sending a reset that fits. | The same trick [resets strays](design.md#6-reap). |
| Random numbers in copied VMs [14], `MADV_WIPEONFORK` in BoringSSL [15] | A VM that is restored twice draws the same random numbers. A library can ask the kernel to wipe its state in a forked process. | A known problem that others repair too. A division needs the repair, and we do not present it as new. A copied VM does not trigger `MADV_WIPEONFORK`, so the guest service does what `fork(2)` would have done. |

One world on several servers is older too, and is discussed [with that example](one-world.md#who-did-it-before).

## References

1. C. Clark, K. Fraser, S. Hand, J. G. Hansen, E. Jul, C. Limpach, I. Pratt, A. Warfield. *Live Migration of Virtual Machines.* NSDI 2005. <https://www.usenix.org/conference/nsdi-05/live-migration-virtual-machines>
2. virtax. *Move a machine.* Documentation. <https://docs.virtax.dev/build/move>
3. S. Rajagopalan, D. Williams, H. Jamjoom, A. Warfield. *Split/Merge: System Support for Elastic Execution in Virtual Middleboxes.* NSDI 2013. <https://www.usenix.org/conference/nsdi13/technical-sessions/presentation/rajagopalan>
4. H. A. Lagar-Cavilla, J. A. Whitney, A. M. Scannell, P. Patchin, S. M. Rumble, E. de Lara, M. Brudno, M. Satyanarayanan. *SnowFlock: Rapid Virtual Machine Cloning for Cloud Computing.* EuroSys 2009, pp. 1-12. <https://doi.org/10.1145/1519065.1519067>
5. R. Bryant, A. Tumanov, O. Irzak, A. Scannell, K. Joshi, M. Hiltunen, H. A. Lagar-Cavilla, E. de Lara. *Kaleidoscope: Cloud Micro-Elasticity via VM State Coloring.* EuroSys 2011, pp. 273-286. <https://doi.org/10.1145/1966445.1966471>. The sentence quoted is in section 6.2.
6. *k7d: Fork running computer systems.* Software, 2026. <https://github.com/Katakate/k7d>
7. F. Araujo, K. W. Hamlen, S. Biedermann, S. Katzenbeisser. *From Patches to Honey-Patches: Lightweight Attacker Misdirection, Deception, and Disinformation.* CCS 2014, pp. 942-953. <https://doi.org/10.1145/2660267.2660329>
8. V. S. Pai, M. Aron, G. Banga, M. Svendsen, P. Druschel, W. Zwaenepoel, E. Nahum. *Locality-Aware Request Distribution in Cluster-based Network Servers.* ASPLOS 1998, pp. 205-216. <https://doi.org/10.1145/291069.291048>
9. D. J. Bernstein. *SYN cookies.* 1996. <https://cr.yp.to/syncookies.html>
10. W. Eddy. *TCP SYN Flooding Attacks and Common Mitigations.* RFC 4987, 2007. <https://www.rfc-editor.org/rfc/rfc4987>
11. US patent 9,749,354. Amazon, filed in 2015. <https://patents.google.com/patent/US9749354B1/en>
12. *fcvm.* Software. <https://github.com/ejc3/fcvm>, pull request 2124: <https://github.com/ejc3/fcvm/pull/2124>
13. *Killcx: close a TCP connection (for Linux).* Software, 2011. <https://sourceforge.net/projects/killcx/>
14. T. Ristenpart, S. Yilek. *When Good Randomness Goes Bad: Virtual Machine Reset Vulnerabilities and Hedging Deployed Cryptography.* NDSS 2010. <https://www.ndss-symposium.org/wp-content/uploads/2017/09/rist.pdf>
15. *BoringSSL, `fork_detect.cc`.* Source code. <https://boringssl.googlesource.com/boringssl/+/HEAD/crypto/rand/fork_detect.cc>
16. B. Cully, G. Lefebvre, D. Meyer, M. Feeley, N. Hutchinson, A. Warfield. *Remus: High Availability via Asynchronous Virtual Machine Replication.* NSDI 2008. <https://www.usenix.org/conference/nsdi-08/remus-high-availability-asynchronous-virtual-machine-replication>
17. A. C. Snoeren, H. Balakrishnan. *An End-to-End Approach to Host Mobility.* MobiCom 2000, pp. 155-166. <https://doi.org/10.1145/345910.345938>
18. F. Sultan, K. Srinivasan, D. Iyer, L. Iftode. *Migratory TCP: Connection Migration for Service Continuity in the Internet.* ICDCS 2002, pp. 469-470. <https://doi.org/10.1109/ICDCS.2002.1022294>
19. J. Corbet. *TCP connection repair.* LWN, 1 May 2012. <https://lwn.net/Articles/495304/>
20. Y. Chang, A. Hari, P. Koppol, A. Martin, T. Stathopoulos, D. Stiliadis. *Overload control in a cloud computing environment.* US patent 9,141,420, Alcatel-Lucent, filed on 4 November 2010, published on 10 May 2012, granted on 22 September 2015. <https://patents.google.com/patent/US9141420B2/en>. The sentence quoted is in the description of step S425.
21. T. Cucinotta, E. Jul. *Load-balancing and scaling of cloud resources by migrating a data session.* European patent 3,046,028, Alcatel-Lucent, filed on 15 January 2015. <https://patents.google.com/patent/EP3046028B1/en>
22. K. Iwashima. *bpf: tcp: Support arbitrary SYN Cookie at TC.* Cover letter of a patch series for Linux, 21 December 2023. <https://lwn.net/Articles/955952/>. Its first part describes the proxy.
