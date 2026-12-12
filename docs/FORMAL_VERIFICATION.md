# Formal verification — what was checked, and what it does not prove

AXIOM's formal evidence is **bounded model checking of an abstract design
plus a Rust↔model conformance test**. It is not a machine-checked proof of
the Rust implementation, and no document in this repository claims
otherwise.

## Artifacts

- Model: `formal/Axiom.tla` with configurations `formal/Axiom.cfg`,
  `formal/configs/dual.cfg`, and eight mutant configurations.
- Runner: `formal/run_axiom.ps1` / `formal/run_axiom.sh` (TLC 2.19 on a
  pinned Temurin JDK 21; `tla2tools.jar` SHA-256
  `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`).
- Summary: `formal/tlc-summary.md` / `.json` (committed).
- Conformance: `crates/axiom-broker/tests/formal_conformance.rs`.

Reproduce:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File formal/run_axiom.ps1
cargo test -p axiom-broker --test formal_conformance --locked
```

## Results (committed summary)

| Run | Expectation | States generated | Distinct | Depth |
|---|---|---|---|---|
| small-correct | pass | 883,549 | 114,620 | 21 |
| dual-correct | pass | 18,003,199 | 1,509,716 | 22 |
| 8 mutants | counterexample expected | 26–4,630 | 23–1,200 | 3–8 |

Each mutant removes exactly one enforcement mechanism (shutdown check,
revocation, use-limit, label check, self-grant prevention, policy-change
authorization, receipt recording, replay handling) and must violate the
corresponding invariant — all eight do, which shows the invariants are
non-vacuous. Coverage in the correct configurations is non-zero for every
required action class (CreateSession, Approve, Execute, RevokeSession,
EmergencyStop, AdvanceTime, PolicyUpdate, Recover, FinalizeIntent); see
`formal/tlc-summary.md`.

Trace conformance: a Rust interpreter of the bounded transition system
enumerates the same 114,620 distinct reachable states as TLC's small
configuration and compares `authorize()` decisions against the production
kernel for every reachable state/session/action: **458,432 decisions, 0
mismatches**. (TLC's "states generated" counter differs from the direct
successor sum by a disclosed constant — a metric-counting difference,
recorded in `EVIDENCE.md` E7.4; the conformance target is the distinct
state set and the decisions.)

## Scope and assumptions

- Finite-state, bounded parameters (sessions, actions, time steps) chosen
  in each `.cfg`. Exhaustiveness holds **within** those bounds.
- The model abstracts cryptography (HMAC, hashes), parsing, storage, and
  OS behaviour; those are covered by tests, not by TLC.
- Invariants checked: authority (no effect without capability/approval),
  no self-grant, revocation, shutdown, release default-deny, policy
  binding, use-limit, cross-tenant isolation — as specified in
  `SPECIFICATION.md` §9 and `docs/THREAT_MODEL.md`.
- Known gap (disclosed): conformance covers the `small/correct`
  configuration; the `dual` configuration is TLC-checked but not
  Rust-conformance-checked.
