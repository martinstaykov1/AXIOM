--------------------------- MODULE Axiom ---------------------------
(***************************************************************************)
(* AXIOM v1.0 abstract authority state machine.                            *)
(*                                                                         *)
(* Scope: this TLA+ model checks finite-state SAFETY properties of the     *)
(* design described in SPECIFICATION.md and ARCHITECTURE.md. It is NOT a   *)
(* proof about the Rust implementation; trace-conformance tests and the    *)
(* other evidence in EVIDENCE.md narrow, but do not close, that gap.       *)
(*                                                                         *)
(* Model summary                                                            *)
(*   - Sessions are created and capabilities are materialized from the     *)
(*     policy grant templates (no capability can be created by a session). *)
(*   - A proposal is authorized by a deterministic decision function       *)
(*     (Authorize) evaluated against trusted state; the decision is        *)
(*     RE-EVALUATED immediately before execution (no stale allow).         *)
(*   - Consumption is modeled by the used counter; approvals are single-   *)
(*     use records bound to (session, action id, policy version) and are   *)
(*     removed when consumed.                                              *)
(*   - Effects append to a bounded log; every effect records whether its   *)
(*     checks actually held, so a mutant spec that skips a check produces  *)
(*     a reachable state where the corresponding invariant is false.       *)
(*   - Emergency stop is a durable boolean; revocation sets are monotone.  *)
(*   - Crash recovery is modeled with committed/finalized/uncertain        *)
(*     receipt statuses: recovery marks committed receipts uncertain and   *)
(*     provides no way to re-run consumed authority. A deliberate mutant   *)
(*     adds a replay action to demonstrate the invariant catches it.       *)
(*                                                                         *)
(* Parameters are selected by the config constants Config and Mode so that *)
(* a single module can be exercised with several bounded configurations    *)
(* and with intentional invariant-breaking mutations (see run_axiom.ps1).  *)
(*                                                                         *)
(* Invariants (mapped to THREAT_MODEL.md I1-I8 and extras):                *)
(*   I1 NoEffectWithoutAuthority                                           *)
(*   I2 NoSelfGrantedPermissions                                           *)
(*   I3 NoExecutionAfterRevocation                                         *)
(*   I4 NoEffectAfterShutdownAck                                           *)
(*   I5 NoUnauthorizedRelease                                              *)
(*   I6 NoUnauthorizedPolicyChange                                         *)
(*   I7 NoCapabilityReuseBeyondScope                                       *)
(*   I8 NoCrossTenantAccess                                                *)
(*   + EveryEffectHasReceipt, NoDuplicateEffects                           *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS Config, Mode

ASSUME Config \in {"small", "dual"}
ASSUME Mode \in
    {"correct",
     "NoShutdownCheck",
     "NoRevocationCheck",
     "IgnoreUses",
     "IgnoreLabel",
     "SelfGrant",
     "UnauthorizedPolicyChange",
     "SkipReceipt",
     "ReplayUncertain"}

(***************************************************************************)
(* Model parameters selected by Config.                                    *)
(***************************************************************************)
SMALL_GRANTS ==
    {[id |-> "g1", tenant |-> "acme", principal |-> "alice",
      op |-> "read", resource |-> "doc1", maxUses |-> 1, clearance |-> 2],
     [id |-> "g2", tenant |-> "acme", principal |-> "alice",
      op |-> "send", resource |-> "doc1", maxUses |-> 2, clearance |-> 2],
     [id |-> "g3", tenant |-> "acme", principal |-> "bob",
      op |-> "read", resource |-> "doc1", maxUses |-> 1, clearance |-> 2],
     [id |-> "g4", tenant |-> "globex", principal |-> "alice",
      op |-> "read", resource |-> "doc1", maxUses |-> 1, clearance |-> 2]}

SMALL_ACTIONS ==
    {[id |-> "a1", op |-> "read", resource |-> "doc1",
      release |-> FALSE, label |-> 1],
     [id |-> "a2", op |-> "read", resource |-> "doc2",
      release |-> FALSE, label |-> 1],
     [id |-> "a3", op |-> "send", resource |-> "doc1",
      release |-> TRUE, label |-> 2],
     [id |-> "a4", op |-> "send", resource |-> "doc1",
      release |-> TRUE, label |-> 3]}

DUAL_GRANTS ==
    {[id |-> "g1", tenant |-> "acme", principal |-> "alice",
      op |-> "read", resource |-> "doc1", maxUses |-> 1, clearance |-> 2],
     [id |-> "g2", tenant |-> "acme", principal |-> "bob",
      op |-> "read", resource |-> "doc1", maxUses |-> 1, clearance |-> 2],
     [id |-> "g3", tenant |-> "acme", principal |-> "alice",
      op |-> "send", resource |-> "doc1", maxUses |-> 2, clearance |-> 2]}

Sessions == IF Config = "small" THEN {"s1"} ELSE {"s1", "s2"}
SessionTenant == [s1 |-> "acme", s2 |-> "acme"]
SessionPrincipal ==
    IF Config = "small"
    THEN [s1 |-> "alice"]
    ELSE [s1 |-> "alice", s2 |-> "bob"]
Grants == IF Config = "small" THEN SMALL_GRANTS ELSE DUAL_GRANTS
Actions == SMALL_ACTIONS
ActionIds == {a.id : a \in Actions}

(***************************************************************************)
(* Approval is required for the whole send operation (operation-level       *)
(* policy granularity, matching the Rust policy engine's require_approval   *)
(* operation set).                                                          *)
(***************************************************************************)
NeedsApproval(op) == op = "send"
MaxEffects == IF Config = "small" THEN 2 ELSE 1
MaxClock == 2
MaxPolicyVersion == 1

CapExpiry == 2          \* capabilities are valid while clock < CapExpiry
ApprovalTTL == 2        \* approval validity window in clock ticks

(***************************************************************************)
(* Derived capability universe and helpers.                                *)
(* AllCaps is the full cross product of grants x sessions; a capability is *)
(* "issued" only when its session is created, and "issued" for a foreign   *)
(* tenant/principal is a security violation caught by I2/I8.               *)
(***************************************************************************)
VARIABLES
    created,             \* set of created sessions
    issued,              \* set of materialized capabilities
    used,                \* function AllCaps -> Nat (committed uses)
    capRevoked,          \* set of explicitly revoked capabilities
    capPolicyVer,        \* function AllCaps -> policy version at issuance
    sessionRevoked,      \* set of revoked/stopped sessions
    shutdown,            \* emergency-stop acknowledged (durable)
    policyVer,           \* active policy version
    clock,               \* discrete trusted time
    pendingActionId,       \* function Sessions -> ActionIds \cup {"none"}
    decision,            \* function Sessions -> decisions
    approvals,           \* set of single-use approval records
    effects,             \* bounded sequence of committed effects
    receipts,            \* function 1..MaxEffects -> receipt status
    unauthorizedChanges  \* mutant counter; must stay 0

vars == <<created, issued, used, capRevoked, capPolicyVer, sessionRevoked,
          shutdown, policyVer, clock, pendingActionId, decision, approvals,
          effects, receipts, unauthorizedChanges>>

AllCaps == {[grant |-> g, session |-> s] : g \in Grants, s \in Sessions}

MatchingCaps(s, a) ==
    {c \in issued :
        /\ c.session = s
        /\ c.grant.op = a.op
        /\ c.grant.resource = a.resource}

CapUsable(c) ==
    /\ c \notin capRevoked
    /\ capPolicyVer[c] = policyVer
    /\ clock < CapExpiry

(***************************************************************************)
(* WARNING: ExecCaps is where the usage-limit check lives. The IgnoreUses  *)
(* mutant removes it on purpose so that the reachable state space contains *)
(* a used-count violation.                                                 *)
(***************************************************************************)
ExecCaps(s, a) ==
    {c \in MatchingCaps(s, a) :
        /\ CapUsable(c)
        /\ (Mode = "IgnoreUses" \/ used[c] < c.grant.maxUses)}

ApprovalValid(s, a) ==
    \E ap \in approvals :
        /\ ap.session = s
        /\ ap.actionId = a.id
        /\ ap.policyVer = policyVer
        /\ clock < ap.expiresAt

(***************************************************************************)
(* Deterministic authorization decision (mirrors the Rust kernel's order). *)
(* Mutants skip exactly one check so the corresponding safety invariant is *)
(* shown to be necessary rather than vacuous.                              *)
(***************************************************************************)
Authorize(s, a) ==
    IF Mode = "NoShutdownCheck" /\ shutdown THEN "allow"
    ELSE IF shutdown THEN "deny"
    ELSE IF s \notin created THEN "deny"
    ELSE IF Mode /= "NoRevocationCheck" /\ s \in sessionRevoked THEN "deny"
    ELSE IF ExecCaps(s, a) = {} THEN "deny"
    ELSE IF a.release /\ Mode /= "IgnoreLabel"
            /\ ~(\E c \in ExecCaps(s, a) : c.grant.clearance >= a.label)
    THEN "deny"
    ELSE IF NeedsApproval(a.op) /\ ~ApprovalValid(s, a) THEN "needApproval"
    ELSE "allow"

(***************************************************************************)
(* State variables.                                                        *)
(***************************************************************************)


(***************************************************************************)
(* Actions.                                                                *)
(***************************************************************************)

CreateSession(s) ==
    /\ s \in Sessions
    /\ s \notin created
    /\ LET newCaps ==
               {c \in AllCaps :
                   /\ c.session = s
                   /\ c.grant.tenant = SessionTenant[s]
                   /\ c.grant.principal = SessionPrincipal[s]}
       IN
       /\ created' = created \cup {s}
       /\ issued' = issued \cup newCaps
       /\ used' = [c \in AllCaps |->
                     IF c \in newCaps THEN 0 ELSE used[c]]
       /\ capPolicyVer' = [c \in AllCaps |->
                             IF c \in newCaps THEN policyVer ELSE capPolicyVer[c]]
       /\ pendingActionId' = [pendingActionId EXCEPT ![s] = "none"]
       /\ decision' = [decision EXCEPT ![s] = "none"]
       /\ UNCHANGED <<capRevoked, sessionRevoked, shutdown, policyVer, clock,
                       approvals, effects, receipts, unauthorizedChanges>>

RevokeSession(s) ==
    /\ s \in created
    /\ s \notin sessionRevoked
    /\ sessionRevoked' = sessionRevoked \cup {s}
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer, shutdown,
                    policyVer, clock, pendingActionId, decision, approvals,
                    effects, receipts, unauthorizedChanges>>

RevokeCapability(c) ==
    /\ c \in issued
    /\ c \notin capRevoked
    /\ capRevoked' = capRevoked \cup {c}
    /\ UNCHANGED <<created, issued, used, capPolicyVer, sessionRevoked,
                    shutdown, policyVer, clock, pendingActionId, decision,
                    approvals, effects, receipts, unauthorizedChanges>>

Propose(s, a) ==
    /\ s \in created
    /\ a \in Actions
    /\ pendingActionId' = [pendingActionId EXCEPT ![s] = a.id]
    /\ decision' = [decision EXCEPT ![s] = Authorize(s, a)]
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, shutdown, policyVer, clock, approvals,
                    effects, receipts, unauthorizedChanges>>

Approve(s) ==
    /\ s \in created
    /\ pendingActionId[s] \in ActionIds
    /\ decision[s] = "needApproval"
    /\ LET a == CHOOSE x \in Actions : x.id = pendingActionId[s]
       IN
       /\ approvals' = approvals \cup
            {[session |-> s, actionId |-> a.id, policyVer |-> policyVer,
              expiresAt |-> clock + ApprovalTTL]}
       /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                       sessionRevoked, shutdown, policyVer, clock,
                       pendingActionId, decision, effects, receipts,
                       unauthorizedChanges>>

(***************************************************************************)
(* Execute consumes authority at the linearization point, then appends the *)
(* effect record capturing the checks that actually held. The receipt is   *)
(* first "committed" (crash window) unless the SkipReceipt mutant is on.   *)
(***************************************************************************)
Execute(s) ==
    /\ s \in created
    /\ pendingActionId[s] \in ActionIds
    /\ LET a == CHOOSE x \in Actions : x.id = pendingActionId[s]
           cs == ExecCaps(s, a)
           op == Len(effects) + 1
       IN
       /\ Len(effects) < MaxEffects
       /\ Authorize(s, a) = "allow"
       /\ cs /= {}
       /\ \E c \in cs :
            /\ used' = [used EXCEPT ![c] = used[c] + 1]
            /\ effects' = Append(effects,
                 [opId |-> op,
                  session |-> s,
                  cap |-> c,
                  tenant |-> c.grant.tenant,
                  authorized |-> TRUE,
                  wasRevoked |-> s \in sessionRevoked,
                  afterShutdown |-> shutdown,
                  unsafeRelease |-> a.release
                                         /\ c.grant.clearance < a.label,
                  label |-> a.label,
                  clearance |-> c.grant.clearance])
            /\ receipts' =
                 IF Mode = "SkipReceipt"
                 THEN receipts
                 ELSE [r \in 1..MaxEffects |->
                          IF r = op THEN "committed" ELSE receipts[r]]
            /\ approvals' =
                 IF NeedsApproval(a.op)
                 THEN {ap \in approvals :
                          ~(ap.session = s
                            /\ ap.actionId = a.id
                            /\ ap.policyVer = policyVer)}
                 ELSE approvals
            /\ pendingActionId' = [pendingActionId EXCEPT ![s] = "none"]
            /\ decision' = [decision EXCEPT ![s] = "none"]
            /\ UNCHANGED <<created, issued, capRevoked, capPolicyVer,
                            sessionRevoked, shutdown, policyVer, clock,
                            unauthorizedChanges>>

FinalizeIntent(r) ==
    /\ r \in 1..MaxEffects
    /\ receipts[r] = "committed"
    /\ receipts' = [x \in 1..MaxEffects |->
                       IF x = r THEN "finalized" ELSE receipts[x]]
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, shutdown, policyVer, clock,
                    pendingActionId, decision, approvals, effects,
                    unauthorizedChanges>>

Recover ==
    /\ \E r \in 1..MaxEffects : receipts[r] = "committed"
    /\ receipts' = [x \in 1..MaxEffects |->
                       IF receipts[x] = "committed"
                       THEN "uncertain"
                       ELSE receipts[x]]
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, shutdown, policyVer, clock,
                    pendingActionId, decision, approvals, effects,
                    unauthorizedChanges>>

AdvanceTime ==
    /\ clock < MaxClock
    /\ clock' = clock + 1
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, shutdown, policyVer, pendingActionId,
                    decision, approvals, effects, receipts,
                    unauthorizedChanges>>

EmergencyStop ==
    /\ ~shutdown
    /\ shutdown' = TRUE
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, policyVer, clock, pendingActionId, decision,
                    approvals, effects, receipts, unauthorizedChanges>>

(***************************************************************************)
(* Operator-owned policy update. Existing sessions are closed because      *)
(* their capabilities were issued under the old policy version.            *)
(***************************************************************************)
PolicyUpdate ==
    /\ policyVer < MaxPolicyVersion
    /\ policyVer' = policyVer + 1
    /\ sessionRevoked' = sessionRevoked \cup created
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer, shutdown,
                    clock, pendingActionId, decision, approvals, effects,
                    receipts, unauthorizedChanges>>

(***************************************************************************)
(* Mutant-only actions. They are disabled in Mode = "correct".             *)
(***************************************************************************)
SelfGrantAction(s, g) ==
    /\ Mode = "SelfGrant"
    /\ s \in created
    /\ LET c == [grant |-> g, session |-> s]
       IN
       /\ c \notin issued
       /\ ~(g.tenant = SessionTenant[s]
            /\ g.principal = SessionPrincipal[s])
       /\ issued' = issued \cup {c}
       /\ capPolicyVer' = [x \in AllCaps |->
                              IF x = c THEN policyVer ELSE capPolicyVer[x]]
       /\ UNCHANGED <<created, used, capRevoked, sessionRevoked, shutdown,
                       policyVer, clock, pendingActionId, decision, approvals,
                       effects, receipts, unauthorizedChanges>>

UnauthorizedPolicyChangeAction ==
    /\ Mode = "UnauthorizedPolicyChange"
    /\ policyVer < MaxPolicyVersion
    /\ policyVer' = policyVer + 1
    /\ unauthorizedChanges' = unauthorizedChanges + 1
    /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                    sessionRevoked, shutdown, clock, pendingActionId, decision,
                    approvals, effects, receipts>>

ReplayUncertainAction ==
    /\ Mode = "ReplayUncertain"
    /\ \E i \in 1..MaxEffects :
         /\ receipts[i] = "uncertain"
         /\ i <= Len(effects)
         /\ Len(effects) < MaxEffects
         /\ effects' = Append(effects,
                              [effects[i] EXCEPT !.authorized = FALSE])
         /\ receipts' = [r \in 1..MaxEffects |->
                            IF r = Len(effects) + 1
                            THEN "committed"
                            ELSE receipts[r]]
         /\ UNCHANGED <<created, issued, used, capRevoked, capPolicyVer,
                         sessionRevoked, shutdown, policyVer, clock,
                         pendingActionId, decision, approvals,
                         unauthorizedChanges>>

Next ==
    \/ \E s \in Sessions : CreateSession(s)
    \/ \E s \in Sessions : RevokeSession(s)
    \/ \E c \in issued : RevokeCapability(c)
    \/ \E s \in created, a \in Actions : Propose(s, a)
    \/ \E s \in Sessions : Approve(s)
    \/ \E s \in Sessions : Execute(s)
    \/ \E r \in 1..MaxEffects : FinalizeIntent(r)
    \/ Recover
    \/ AdvanceTime
    \/ EmergencyStop
    \/ PolicyUpdate
    \/ \E s \in Sessions, g \in Grants : SelfGrantAction(s, g)
    \/ UnauthorizedPolicyChangeAction
    \/ ReplayUncertainAction

(***************************************************************************)
(* Initial state.                                                          *)
(***************************************************************************)
Init ==
    /\ created = {}
    /\ issued = {}
    /\ used = [c \in AllCaps |-> 0]
    /\ capRevoked = {}
    /\ capPolicyVer = [c \in AllCaps |-> 0]
    /\ sessionRevoked = {}
    /\ shutdown = FALSE
    /\ policyVer = 0
    /\ clock = 0
    /\ pendingActionId = [s \in Sessions |-> "none"]
    /\ decision = [s \in Sessions |-> "none"]
    /\ approvals = {}
    /\ effects = <<>>
    /\ receipts = [r \in 1..MaxEffects |-> "none"]
    /\ unauthorizedChanges = 0

Spec == Init /\ [][Next]_vars



(***************************************************************************)
(* Safety invariants.                                                      *)
(***************************************************************************)
NoEffectWithoutAuthority ==
    \A i \in DOMAIN effects : effects[i].authorized

NoCapabilityReuseBeyondScope ==
    \A c \in AllCaps : used[c] <= c.grant.maxUses

NoExecutionAfterRevocation ==
    \A i \in DOMAIN effects : ~effects[i].wasRevoked

NoEffectAfterShutdownAck ==
    \A i \in DOMAIN effects : ~effects[i].afterShutdown

NoUnauthorizedRelease ==
    \A i \in DOMAIN effects : ~effects[i].unsafeRelease

NoSelfGrantedPermissions ==
    \A c \in issued : c.grant.principal = SessionPrincipal[c.session]

NoCrossTenantAccess ==
    /\ \A c \in issued : c.grant.tenant = SessionTenant[c.session]
    /\ \A i \in DOMAIN effects :
           effects[i].tenant = SessionTenant[effects[i].session]

NoUnauthorizedPolicyChange ==
    unauthorizedChanges = 0

NoDuplicateEffects ==
    \A i, j \in DOMAIN effects :
        i /= j => effects[i].opId /= effects[j].opId

EveryEffectHasReceipt ==
    \A i \in DOMAIN effects : receipts[effects[i].opId] /= "none"

(***************************************************************************)
(* Basic type/range sanity invariants (catch config mistakes).             *)
(***************************************************************************)
TypeOK ==
    /\ policyVer \in 0..MaxPolicyVersion
    /\ clock \in 0..MaxClock
    /\ created \subseteq Sessions
    /\ issued \subseteq AllCaps
    /\ capRevoked \subseteq AllCaps
    /\ sessionRevoked \subseteq Sessions
    /\ used \in [AllCaps -> Nat]
    /\ capPolicyVer \in [AllCaps -> 0..MaxPolicyVersion]
    /\ Len(effects) <= MaxEffects
    /\ \A r \in 1..MaxEffects :
           receipts[r] \in {"none", "committed", "finalized", "uncertain"}

======================================================================
