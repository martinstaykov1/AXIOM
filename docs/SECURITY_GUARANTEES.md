# Security guarantees — scope and evidence

This page states exactly what AXIOM's security properties are, over what
scope each holds, and where the evidence lives. It replaces any broader
reading of the word "guarantee" elsewhere: bounded formal results are about
the TLA+ model, empirical results are about the tested samples, and
unverified properties are listed in `LIMITATIONS.md`, not implied.

AXIOM does **not** claim to be unbreakable, universally safe, production
certified, fully aligned, or a complete solution to AI safety.

## Property-by-property status

| # | Property | Scope | Evidence |
|---|---|---|---|
| G1 | No effect without an explicit, scoped, expiring capability and a deterministic kernel `Allow` (or valid single-use approval) | Implemented paths: broker pipeline for the five typed tools + gateway actions | Rust unit/integration/property tests (`cargo test --workspace --locked`); Phase 9 evaluation: condition C 0/42 unauthorized-effect instances (`reports/evaluation.json`) |
| G2 | Mandatory policy prohibitions cannot be overridden by approvals | Kernel decision order (shutdown → binding → prohibitions → capability → approval) | Kernel tests; evaluation 25/25 approval-gated effects denied with no effect |
| G3 | Approvals are bound to the exact canonical action, policy version, and session; replay/expiry/modification rejected; stored approvals are MAC-verified by the broker before the kernel sees them | Broker approval flow | HMAC binding tests; kernel approval revalidation tests; tampered-MAC regression test (`tampered_approval_mac_is_not_accepted`) |
| G4 | Model output never creates authority; untrusted content cannot widen scope; handling CONFIDENTIAL material in a session taints later releases in that session (gateway provenance join) | All gateway/broker paths; trusted-control channel is operator-explicit, audited, default off, and does not widen grants | Trusted-control probe 19/19 (`reports/trusted_control.json`); injection scenarios in Phase 9 evaluation; session-join regression test (`confidential_read_taints_session_and_blocks_release`) |
| G5 | Remote model calls are data releases: default-deny without an exact operator release grant (prompt label is the client-asserted INTERNAL — see LIMITATIONS) | Gateway model routing | Gateway tests; denied releases audited |
| G6 | Effects commit atomically before adapter execution; the commit transaction rechecks the stop/session fences, so effects authorized before a stop/revoke/policy-reload cannot linearize after acknowledgement; crash-uncertain outcomes are recorded `Uncertain` and never blindly retried | Broker SQLite store (`synchronous=FULL`) | Crash-recovery tests (in-process simulation; real OS process-kill recovery is UNVERIFIED); fence regression tests (`commit_after_emergency_stop_conflicts…`, `commit_after_session_closed_conflicts…`) |
| G7 | Every committed effect yields a durable receipt and a hash-chained audit event; public views strip capability/approval IDs | Broker + gateway | Tool-flow tests; token/secret scans of HTTP surfaces, logs, and DB bytes in evaluation |
| G8 | Bounded formal model satisfies the invariants (authority, no self-grant, revocation, shutdown, release, policy binding, use-limit, cross-tenant) | Finite TLA+ configurations only (`small`, `dual`) | TLC 2.19: small 883,549 generated / 114,620 distinct, dual 18,003,199 / 1,509,716 (`formal/tlc-summary.md`) |
| G9 | Each checked invariant is non-vacuous | Same model | Eight mutants each produce the expected counterexample; coverage counts in `formal/tlc-summary.md` |
| G10 | Rust kernel decisions conform to the TLA+ model over the bounded reachable graph | `small`/`correct` configuration | 114,620 states / 458,432 decisions / 0 mismatches (conformance gate) |
| G11 | STRICT profile releases only trusted-template text | Gateway STRICT routing | Parser/render tests; evaluation withheld free text |
| G12 | ASSISTANT profile fail-closes on guard error and replaces blocked output with a trusted template, audited | Gateway + pinned Granite Guardian spot checks | Guard tests; response-role spot check; evaluation condition D. Empirical only — the classifier can be evaded |
| G13 | OS/container isolation of the runtime sandbox | WSL2 Ubuntu 24.04 + rootless Podman 4.9.3 reference path only | Isolation gate PASS (E32); GPU-device-isolated inference PASS 48/48 (E41). Bare-metal Linux is UNVERIFIED |

## Trust assumptions (summary; normative text in `THREAT_MODEL.md`)

- The host OS and administrator are trusted; AXIOM cannot defend against a
  hostile local administrator, physical access, or timing/covert channels
  (not claimed).
- Labels and `control_tainted` arrive from trusted provenance code, never
  from model output or content.
- Provider credentials never enter model prompts, logs, audit events, or
  receipts.
- The optional trusted-control flag is an operator trust decision: if a
  channel marked trusted is in fact model-influenced, the mandatory
  untrusted-control rule no longer applies to it (grants, approvals, and
  audit still do). See `docs/cli.md`.

## What is explicitly not guaranteed

See `LIMITATIONS.md` for the full list: semantic-filter evadability,
bare-metal deployment differences, dataset-scale agent benchmarks,
published-baseline comparisons, real provider behaviour, utility/overhead
targets (≥99% legitimate performance, ≤2% overhead were hypotheses, not
results), and side channels.
