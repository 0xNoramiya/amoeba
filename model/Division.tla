------------------------------ MODULE Division ------------------------------
(* SPDX-License-Identifier: Apache-2.0                                      *)
(* One TCP connection while its machine is divided. Each direction is a     *)
(* sequence of bytes numbered from 1. An end is three numbers: how many     *)
(* bytes it sent, how many it has, and how many it believes the other has.  *)
(* A packet is one byte, or none, and an acknowledgement.                   *)
(*                                                                          *)
(* The network is as bad as it can be: a packet is never taken out of it,   *)
(* so it can be received late, out of order, again and again, or never. So  *)
(* there is no step for sending: whatever an end can send counts as sent,   *)
(* and a lost packet is one that is never received.                         *)
(*                                                                          *)
(* `make model` checks this with the gate, with half of it, and without.    *)
(*                                                                          *)
(* Between the gate and a machine there is a queue in each direction. What  *)
(* passed the gate before it shut can reach the machine after the capture.  *)
EXTENDS Naturals

CONSTANTS Bytes,  \* how many bytes each end has to send
          Gate    \* in which directions the gate shuts before the capture: "in", towards the machines, and "out"

VARIABLES caller,    \* the caller's end
          machine,   \* the end in each machine; a daughter has none until it is born
          point,     \* the mother's end as it was captured
          phase,     \* how far the division is
          gated,     \* whether the gate is shut
          owner,     \* the one machine that exchanges packets with the caller
          wireIn,    \* what the caller sent
          queueIn,   \* what passed the gate towards each machine
          queueOut,  \* what each machine sent
          wireOut    \* what of it passed the gate

ends == <<caller, machine>>
packets == <<wireIn, queueIn, queueOut, wireOut>>
vars == <<ends, point, phase, gated, owner, packets>>

Machines == {"mother", "daughter"}
End == [sent : 0..Bytes, has : 0..Bytes, acked : 0..Bytes]
Fresh == [sent |-> 0, has |-> 0, acked |-> 0]
None == [sent |-> 0, has |-> 0, acked |-> 0, dead |-> TRUE]
Alive(m) == machine[m] # None
Packet == [byte : 0..Bytes, ack : 0..Bytes]

(* Any byte the other end has not acknowledged can be sent (again), or none. *)
Sayable(end) == IF end = None THEN {} ELSE {[byte |-> b, ack |-> end.has] : b \in {0} \cup (end.acked + 1)..end.sent}

(* An end takes the byte it waits for and ignores any other. It ignores a packet that acknowledges what it never *)
(* sent, as Linux does. So a caller that has received a byte the owner never sent waits forever.                 *)
Hear(end, p) == IF p.ack > end.sent THEN end
                ELSE [end EXCEPT !.has = IF p.byte = @ + 1 THEN p.byte ELSE @, !.acked = IF p.ack > @ THEN p.ack ELSE @]

(* What the two eBPF programs do with every packet, all the time: a shut gate lets nothing pass, and an open one     *)
(* passes the caller's packets to the owner and the owner's to the caller. `in` and `out` are the queues before this *)
(* step's packets.                                                                                                   *)
Carry(in, out) ==
    /\ wireIn' = wireIn \cup Sayable(caller')
    /\ queueOut' = [m \in Machines |-> out[m] \cup Sayable(machine'[m])]
    /\ queueIn' = IF gated' /\ "in" \in Gate THEN in ELSE [in EXCEPT ![owner'] = @ \cup wireIn']
    /\ wireOut' = IF gated' /\ "out" \in Gate THEN wireOut ELSE [wireOut EXCEPT ![owner'] = @ \cup queueOut'[owner']]

-----------------------------------------------------------------------------
Init ==
    /\ caller = Fresh /\ machine = [m \in Machines |-> IF m = "mother" THEN Fresh ELSE None]
    /\ point = None /\ phase = "whole" /\ gated = FALSE /\ owner = "mother"
    /\ wireIn = Sayable(Fresh) /\ queueIn = [m \in Machines |-> IF m = "mother" THEN Sayable(Fresh) ELSE {}]
    /\ queueOut = queueIn /\ wireOut = queueIn

Talk == UNCHANGED <<point, phase, gated, owner>> /\ Carry(queueIn, queueOut)
CallerWrites == caller.sent < Bytes /\ caller' = [caller EXCEPT !.sent = @ + 1] /\ UNCHANGED machine /\ Talk
CallerHears == /\ \E m \in Machines : \E p \in wireOut[m] : caller' = Hear(caller, p)
               /\ caller' # caller /\ UNCHANGED machine /\ Talk
MachineWrites(m) == /\ Alive(m) /\ machine[m].sent < Bytes /\ machine' = [machine EXCEPT ![m].sent = @ + 1]
                    /\ UNCHANGED caller /\ Talk
MachineHears(m) == /\ Alive(m) /\ \E p \in queueIn[m] : machine' = [machine EXCEPT ![m] = Hear(@, p)]
                   /\ machine' # machine /\ UNCHANGED caller /\ Talk

-----------------------------------------------------------------------------
Shut == /\ phase = "whole" /\ phase' = "shut" /\ gated' = TRUE
        /\ UNCHANGED <<ends, point, owner>> /\ Carry(queueIn, queueOut)
(* The queues are in the machine's memory, so the daughter has a copy of them too. *)
Capture == /\ phase = "shut" /\ phase' = "captured" /\ point' = machine["mother"]
           /\ UNCHANGED <<ends, gated, owner>>
           /\ Carry([queueIn EXCEPT !["daughter"] = queueIn["mother"]], [queueOut EXCEPT !["daughter"] = queueOut["mother"]])
Birth == /\ phase = "captured" /\ phase' = "born" /\ machine' = [machine EXCEPT !["daughter"] = point]
         /\ UNCHANGED <<caller, point, gated, owner>> /\ Carry(queueIn, queueOut)
(* The point of no return: one map entry, written atomically. *)
Open == /\ phase = "born" /\ phase' = "divided" /\ owner' = "daughter" /\ gated' = FALSE
        /\ UNCHANGED <<ends, point>> /\ Carry(queueIn, queueOut)
CallOff == /\ phase \in {"shut", "captured", "born"} /\ phase' = "whole" /\ gated' = FALSE /\ point' = None
           /\ machine' = [machine EXCEPT !["daughter"] = None] /\ UNCHANGED <<caller, owner>>
           /\ Carry([queueIn EXCEPT !["daughter"] = {}], [queueOut EXCEPT !["daughter"] = {}])
(* The mother's copy is a stray now: it is made to send a packet, and reset. *)
Reap == /\ phase = "divided" /\ Alive("mother") /\ machine' = [machine EXCEPT !["mother"] = None]
        /\ UNCHANGED <<caller, point, phase, gated, owner>> /\ Carry(queueIn, queueOut)

Next == \/ CallerWrites \/ CallerHears \/ \E m \in Machines : MachineWrites(m) \/ MachineHears(m)
        \/ Shut \/ Capture \/ Birth \/ Open \/ CallOff \/ Reap
Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
TypeOK ==
    /\ caller \in End /\ \A m \in Machines : machine[m] \in End \cup {None}
    /\ point \in End \cup {None} /\ phase \in {"whole", "shut", "captured", "born", "divided"}
    /\ gated \in BOOLEAN /\ owner \in Machines /\ wireIn \subseteq Packet
    /\ \A m \in Machines : queueIn[m] \subseteq Packet /\ queueOut[m] \subseteq Packet /\ wireOut[m] \subseteq Packet

(* What the caller believes delivered the owner has, and what the owner believes delivered the caller has. Neither *)
(* has what the other never sent. Where this fails the connection hangs forever: an end never sends again what it  *)
(* believes delivered.                                                                                             *)
Believed == /\ caller.acked <= machine[owner].has /\ machine[owner].acked <= caller.has
            /\ caller.has <= machine[owner].sent /\ machine[owner].has <= caller.sent

(* From the opening on, no further packet of the mother reaches the caller. *)
OnlyTheOwner == [][phase = "divided" => wireOut'["mother"] = wireOut["mother"]]_vars
=============================================================================
