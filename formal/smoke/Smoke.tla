---- MODULE Smoke ----
\* AXIOM formal-verification smoke test.
\*
\* A two-process token-based mutual-exclusion specification.  A process may
\* enter its critical section only while it holds the token (turn = p); leaving
\* the critical section hands the token to the other process.  Both processes
\* loop forever, so the reachable state graph is finite and deadlock-free.
\* MutualExclusion must hold in every reachable state; TLC must report
\* "No error has been found" for this module.  This is a toolchain check, not a
\* claim about the AXIOM runtime itself.
EXTENDS Naturals

CONSTANTS Procs

VARIABLES pc, turn

vars == <<pc, turn>>

Init ==
    /\ turn \in Procs
    /\ pc = [p \in Procs |-> "idle"]

Enter(p) ==
    /\ pc[p] = "idle"
    /\ turn = p
    /\ pc' = [pc EXCEPT ![p] = "crit"]
    /\ turn' = turn

Exit(p) ==
    /\ pc[p] = "crit"
    /\ pc' = [pc EXCEPT ![p] = "idle"]
    /\ turn' = IF p = 1 THEN 2 ELSE 1

Next == \E p \in Procs : Enter(p) \/ Exit(p)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ turn \in Procs
    /\ \A p \in Procs : pc[p] \in {"idle", "crit"}

MutualExclusion ==
    /\ \A p, q \in Procs : p # q => ~(pc[p] = "crit" /\ pc[q] = "crit")

====
