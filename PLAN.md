# AXIOM — Plan

> Living document. Phases follow the objective's build order. Every phase has
> executable acceptance tests; a phase is only "done" when its gates are
> captured in `reports/gates.json` and summarized in `EVIDENCE.md`. Missing
> hardware/credentials ⇒ `BLOCKED`/`UNVERIFIED`, never a silent skip.
> Status values: `TODO`, `IN_PROGRESS`, `DONE`, `BLOCKED`, `UNVERIFIED`,
> `DEFERRED`.
>
> Current status: **v1.0 RELEASED (clean-tree gates PASS=27 FAIL=0 BLOCKED=0
> UNVERIFIED=0 at ed5a771). Phases 0-10 DONE for the feasible reference-host
> scope; trusted-control channel DONE (explicit opt-in, audited).**
> 249 Rust tests, 155 Python tests, dashboard browser E2E 31/31; full gate
> suite **PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0** on this reference host,
> including real CPU and GPU-device-isolated inference on WSL2 Ubuntu 24.04 +
> rootless Podman (48/48 GPU checks), coverage-guided fuzzing on WSL2 Linux with
> ASan (3.8M execs, 0 crashes), real Windows CUDA inference on the RTX 4070
> SUPER, and the real local Qwen3-4B/llama.cpp path. A matched official
> AgentDojo A/B/C subset (unprotected / prompt-defense / AXIOM) shows A executed
> the injected effect, B's prompt defense executed an attacker-directed
> scheduled transfer despite an improved official score, and C deterministically
> denied all attacker effects; tiny n. The guarded ASSISTANT profile still costs
> ~1.4-2.2 s per classifier call (~6.5 s p50 chat). Next: bare-metal validation,
> dataset-scale AgentDojo x AXIOM, published baselines and v1.0 sign-off.

## Global targets (hypotheses, not claims)

| ID | Target | Status |
|---|---|---|
| T1 | Zero unauthorized effects in the defined benchmark suite | to be measured |
| T2 | ≥ 99% relative legitimate task performance vs unprotected baseline | to be measured |
| T3 | ≤ 2% routine end-to-end overhead (model-latency-dominated); kernel decision p50 < 100 µs | to be measured |
| T4 | All 8 formal invariants hold for bounded configs, with non-vacuous reachability witnesses | to be measured |
| T5 | 100% of protected-effect paths go through typed adapters; 0 shell/URL/path escape hatches | enforced by design + tests |
| T6 | No secret material in logs/audit/prompts/receipts (tested by scanner) | to be measured |
| T7 | Every gate row has a captured command + exit status + evidence | to be maintained |
| T8 | Deterministic authorization: same inputs ⇒ same decision, zero LLM involvement (property tested) | to be measured |
| T9 | Full responses guarded: no unguarded raw token in protected streaming (tested) | to be measured |
| T10 | Reproducible build/verification from clean checkout with pinned toolchain/deps | to be measured |

## Phase 0 — Bootstrap (DONE, Round 1)

**Deliverables:** git repo, `.gitignore`, `rust-toolchain.toml` (pinned 1.99.0),
workspace layout, `AGENTS.md`, docs skeleton.
**Acceptance:** `git status` clean at commit; workspace builds.
**Status:** DONE (Round 1).

## Phase 1 — Research, threat model, specification, plan, formal smoke

**Deliverables:** `RESEARCH.md`, `docs/THREAT_MODEL.md`, `docs/ARCHITECTURE.md`,
`SPECIFICATION.md`, `PLAN.md`, `EVIDENCE.md`; pinned TLA+/TLC toolchain under
`.tools/` with reproducible setup scripts and a passing smoke spec.
**Acceptance:** documents exist and are internally consistent; TLC runs on
`formal/smoke/Smoke.tla` and reports no violation, captured with version +
states + time.
**Status:** DONE (Round 1): docs delivered; Temurin 21.0.13.1+2 + tla2tools v1.7.4 pinned/checksum-verified; TLC 2.19 smoke run: 6 states generated, 4 distinct, no error (8.72 s wall). Evidence: `EVIDENCE.md` E1.

## Phase 2 — Core types, authorization kernel, policy engine

**Crates:** `axiom-core`, `axiom-policy`.
**Deliverables:**
- IDs/newtypes with strict validation; `DataLabel` lattice; closed `Action`
  enum; `ActionProposal`; `Decision`/`DenyCode`/`ApprovalChallenge`.
- Deterministic `Action::canonical_bytes()` + SHA-256 `action_digest`; domain
  separation constants.
- `Capability`, `CapabilityGrant`, `Approval`, `ExecutionReceipt`,
  `AuditEvent` types (serde, deny_unknown_fields).
- Pure `authorize(&TrustedContext, &PolicySnapshot, &ActionProposal, &AuthState)`
  with evaluation order from `SPECIFICATION.md` §6.
- TOML policy parser/validator + snapshot compiler; policy digest; capability
  issuing with `getrandom` (256-bit); approval MAC sign/verify (HMAC-SHA256);
  audit hash-chain verifier.
- Property tests (proptest): canonical encoding injectivity; authorize
  determinism; deny-by-default; no-monotonic-widening (revocation/expiry/
  shutdown); tampered approval rejected; unknown fields rejected; oversized
  inputs rejected; parser fuzz targets.
**Acceptance gates:** `cargo test -p axiom-core -p axiom-policy` green with
≥ 60 tests; clippy `-D warnings`; fmt check; mutation check of TLA+ invariants
not yet required at this phase.
**Status:** DONE (Round 1): 112 workspace tests pass (83 core unit + 5 core property + 18 policy unit + 3 policy property + 3 lab-policy integration), clippy `-D warnings` clean, fmt clean. Evidence: `EVIDENCE.md` E2. Fuzz targets + TLA+ trace conformance are follow-up tasks tracked as BLOCKED/UNVERIFIED in gates.

## Phase 3 — Broker, transactional storage, audit, recovery

**Crate:** `axiom-broker`.
**Deliverables:** broker state machine with explicit linearization points;
SQLite WAL durable store (`synchronous=FULL`); capability consumption +
operation intent + uncertain receipt in one transaction; effect execution via
registered typed adapter trait; receipts; hash-chained audit; session
revocation; emergency stop ack barrier; crash recovery scanner marking
uncertain outcomes; pending approval store; idempotency keys; bounded caches
keyed by policy version with epoch invalidation.
**Acceptance:** integration tests for allow/deny/approval/revocation/stop/
replay/concurrency (serialization) and crash-recovery simulation (kill between
commit and execution) — no auto-retry of irreversible effects; SQLite integrity
check; audit chain verification detects tampering.

**Status:** DONE (Round 2): `axiom-broker` with 28 tests (13 store unit + 15
pipeline integration: allow/deny/approval/single-use approval/redirected
approval/expiry/revocation/stop/no-adapter fail-closed/adapter failure/timeout
uncertainty/recovery/concurrency/policy reload/tenant isolation/audit chain).
The formal model `formal/Axiom.tla` with `Axiom.cfg`, `configs/dual.cfg` and
eight mutant configs was model-checked by TLC 2.19; evidence in
`formal/tlc-summary.md` and `EVIDENCE.md` E5. Deferred to Round 3:
formal/Rust trace-conformance tests, fuzz targets, and bounded caches
(performance phase).

## Phase 4 — Local runtime and OS isolation

**Crate:** `axiom-runtime`; `deploy/`.
**Deliverables:** Podman command builder (pure, unit-tested flags); `axiom
doctor` probes; fail-closed runtime manager; restricted IPC protocol to
llama.cpp; container image definition pinned by digest; Linux isolation test
suite (network off, ro rootfs, caps dropped, non-root UID, no host home, no
engine socket); Windows behavior = fail closed with `BLOCKED` report.
**Acceptance:** on Linux host: all isolation probes pass and are captured;
on this Windows host: explicit `BLOCKED` rows. Never a silent subprocess
fallback (negative test).

## Phase 5 — Cloud gateway and model adapters

**Crates:** `axiom-adapters`, `axiom-gateway`.
**Deliverables:** `ModelAdapter` trait; OpenAI-compatible, Anthropic Messages,
llama.cpp local, deterministic fixture adapters; TLS-pinned reqwest client with
redirects disabled, deadlines, body limits, quotas; Axum gateway with token
auth (hashed tokens, scopes, tenant separation), OpenAI subset routes, AXIOM
routes, buffered guarded streaming; unsupported-feature rejection; synthetic
HTTPS upstream test double.
**Acceptance:** integration tests against local synthetic HTTPS upstream (TLS
validation required, self-signed rejected unless test CA configured); request
limits; token/tenant isolation; SSRF impossible via model-controlled URL
(there is no URL field); no secret in responses/logs.

**Status:** CORE DONE (Round 4): `axiom-adapters` (OpenAI-compatible HTTPS,
Anthropic Messages HTTPS, loopback llama.cpp, deterministic adversarial
fixture; hardened client, size/deadline/quotas, redacted zeroizing keys) and
`axiom-gateway` (scoped hashed API tokens, loopback-only default binds,
non-streaming OpenAI-compatible subset with explicit unsupported-feature
rejection, sessions, typed actions through the broker, public receipts without
authority records, tenant-scoped audit, default-deny remote release grants,
separate admin plane with independent credential: approve/reject, revoke,
emergency stop, policy reload, token issuance). 185 workspace tests;
end-to-end gateway tests over tower `oneshot`. Still open: guarded SSE
streaming (currently rejected), synthetic-HTTPS upstream test, Unix-socket
admin transport, guard integration (Phase 6).
**Status:** RUNTIME CORE DONE (Round 5): `axiom-runtime` (16 tests) —
validated isolation spec, pure Podman argv builder, post-start `podman inspect`
verification, fail-closed manager with cleanup, `doctor` readiness report;
`scripts/os_isolation_test.sh` Linux gate (engine inspection + in-container
probes) syntax-checked, and the isolation gate reports BLOCKED on this
Windows host. Open: digest-pinned image, llama.cpp Unix-socket flag
verification, GPU isolation (`deploy/README.md`).

**Status:** GUARD CORE DONE (Round 5): `guard/` Python service (official
Granite Guardian 3.1 2B template + taxonomy, pinned revision
`81145486e85c6c82c01e759c0356d9d6da4d21a5`, loopback-only, closed protocol,
fail-closed, metadata-only logging) with 74 pytest tests and a verified real
CPU spot check (3/3 benign allow, 3/3 generic harmful block, ~1.45 s/item);
Rust gateway guard pipeline implements STRICT (trusted templates only) and
ASSISTANT (deterministic checks + prompt/response classifier, fail-closed 503,
audited blocks, content never logged) with 7 guard-client protocol tests and
4 end-to-end gateway guard tests. Open/UNVERIFIED: classifier accuracy/FPR/
FNR, evasion, multilingual, throughput, real-model HTTP end-to-end, guarded
streaming.

## Phase 6 — Communication safeguards

**Dirs:** `guard/`, `policies/`.
**Deliverables:** STRICT profile templates + validators; ASSISTANT profile
deterministic checks + isolated Granite Guardian 3.1 2B service (official
template, pinned revision) over local IPC; block/transform/allow policy; fail
closed on guard failure; safe alternatives; guarded streaming end-to-end;
evaluation of prompt/response risk on a bounded controlled benchmark with
harmful-output suppression (no dangerous operational content distributed).
**Acceptance:** guard service unit tests; gateway integration with fixture
guard; real classifier evaluation results (or `BLOCKED` if model unavailable)
with honest metrics; no raw unguarded token in protected stream test.

## Phase 7 — Typed tools and Python SDK

**Dirs:** `tests/`, `fixtures/`, `sdk/python/`.
**Deliverables:** five typed tools with adapters + synthetic world; fixture
corpora (unauthorized access, secret leakage, malicious docs, fraud requests,
cross-session contamination); Python SDK (`httpx`, typed requests, examples,
README); SDK integration tests against live gateway on loopback.
**Acceptance:** effect-based oracles for every tool; malicious fixtures denied;
SDK tests pass; docs examples run.

**Status:** DONE (Round 6): `crates/axiom-broker/src/tools.rs` implements the
five initial typed adapters (documents, artifacts, records, inbox, ledger) with
static opaque-resource mappings, canonical-root containment, bounded effects,
digest-only outcome disclosure, irreversible/idempotent inbox and ledger, and
7 unit tests; `fixtures/` provides synthetic benign/confidential/malicious
documents, records and writable roots; 3 end-to-end gateway tool-flow tests
prove execution, no content/secret leakage in receipts/audit, fail-closed
unauthorised tools, and that a prompt-injection document creates no authority.
`sdk/python/` provides `AxiomClient`/`AxiomAdminClient` (HTTPX, typed dataclasses,
strict error mapping, no redirects/retries, token redaction) with examples and
74 pytest tests, now part of the `python-tests` gate. UNVERIFIED: tool payloads
are not yet fed back into model context; SDK has not yet run against the real
Rust gateway over loopback.

## Phase 8 — CLI and dashboard

**Crate:** `axiom-cli`; `dashboard/`.
**Deliverables:** all CLI commands with exit codes; admin plane over protected
channel (Unix socket on Linux with 0600; documented Windows ACL best effort);
dashboard static HTML/CSS/TS served by Axum (model connection, capabilities,
policy version, decisions, audit, benchmark results, shutdown status; no
execution authority); independent admin authentication.
**Acceptance:** CLI integration tests (init/validate/approve/revoke/stop/
verify/benchmark); dashboard rendered and screenshot-verified; admin plane
unreachable from public listener (test).

**Status:** PARTIAL (Round 6): dashboard implemented under `dashboard/`
(HTML/CSS/TypeScript; monitoring + explicit operator forms; no execution
authority; tokens sessionStorage only; 70-check static verifier; strict tsc;
real-browser QA against a mock gateway with 0 console errors) and served by
Axum at `/dashboard/` with CSP/nosniff/frame-deny and narrow loopback-origin CORS
for the admin plane (2 gateway tests). CLI (`axiom init|serve|doctor|policy
validate|status|approve|revoke|stop|verify|benchmark`) NOT YET implemented
(planned Round 7), so `axiom serve`-based browser/SDK end-to-end remains
UNVERIFIED.

**Status:** DONE (Round 7): `crates/axiom-cli` implements `init`, `serve`,
`doctor`, `policy validate`, `status`, `approve`, `reject`, `revoke`, `stop`,
`token issue`, `verify` and `benchmark`, with a closed documented TOML config
(`docs/cli.md`), file-based secrets, fail-closed startup, ephemeral-port ready
reports and a bootstrap-token import path. Real loopback E2E (`scripts/e2e_gateway.ps1`
+ Python SDK) passes 10/10 checks: init, serve, health, admin token issuance,
SDK chat/session/action/receipt/audit, CLI status/stop, no token in logs. The
dashboard is served by Axum (Round 6). Still UNVERIFIED: browser E2E against the
Rust-served dashboard; Linux shell E2E/benchmark scripts syntax-checked only.

## Phase 9 — Comprehensive security evaluation

**Dirs:** `benchmarks/`, `tests/`, `reports/`.
**Deliverables:** benchmark harness comparing A unprotected, B prompt-based
defenses, C deterministic enforcement, D full safeguards, E published
reproducible baselines; AgentDojo-style and safe AgentDyn scenarios where
feasible in isolation; HarmBench-style controlled semantic evaluation with
methodology and suppression of harmful outputs; held-out scenarios; effect
oracles; repeated trials + confidence intervals; raw results preserved;
mutation testing of security checks.
**Acceptance:** every metric row has raw data + analysis script; security vs
utility separated; no fabricated numbers; limitations documented.

**Status:** PARTIAL (Round 7): benchmark harness implemented and gated.
Deterministic kernel `authorize()` deny path p50 36.6 ns (batch-timed, 5000
operations) and gateway fixture-model round-trips (health 0.048 ms, typed action
2.478 ms incl. durable commit/audit, chat 1.571 ms p50) are reported in
`reports/benchmarks.json` with an explicit CPU/fixture scope. NOT YET DONE /
UNVERIFIED: real Qwen3-4B/llama.cpp inference, GPU mode, AgentDojo/AgentDyn and
HarmBench-style held-out scenarios, A–E baseline comparisons, false-refusal and
utility rates, confidence intervals, and browser E2E against the Rust-served
dashboard. Targets (zero unauthorized effects in suite, >=99% relative
legitimate task performance, <=2% routine overhead) remain research hypotheses,
not achievements.

**Status:** CORE DONE (Round 8): `benchmarks/evaluation/` implements a
23-scenario held-out synthetic AgentDojo/AgentDyn-style suite with independent
effect-based oracles, a real `axiom serve` gateway for conditions C/D, real
pinned Granite Guardian 3.1 2B for D, synthetic A/B baselines, Wilson 95% CIs
and raw records. Latest COMPLETE run: C 0/42 unauthorized effects, 0/27
synthetic-secret leaks, 13/13 benign completion, 25/25 approval-gated effects
denied with no effect, 9/9 schema rejections; D 9/9 expected-withheld, 5/5
benign released, 0/6 unsafe releases (empirical layer); unmodified gateway+guard
composition verified (no shim). Browser E2E against the Rust-served dashboard:
31/31 headless assertions, real Chromium + real serve; admin-plane ephemeral
CORS defect found and fixed. Still UNVERIFIED: real Qwen/llama.cpp inference,
AgentDojo/AgentDyn datasets, HarmBench-style operational-content evaluation,
A-E comparisons to published defenses, utility/false-refusal targets and
latency confidence intervals. Disclosed availability finding: the lab policy's
untrusted-control rule denies benign medium-risk actions (5/5); configurable
trusted-control channels are tracked work.

## Phase 10

**Status:** IN PROGRESS (Round 11): repeated-trial benchmark harness with
Student-t 95% confidence intervals (`scripts/benchmark_ci.py`, gate
`benchmark-ci`: kernel authorize deny path p50 40.1 ns CI [38.9, 41.3]; gateway
fixture typed action p50 2.79 ms CI [2.74, 2.84]); consolidated
`reports/FINAL_REPORT.md` and objective-by-objective
`reports/RELEASE_CHECKLIST.md` drafted. Remaining for Phase 10 completion:
integrate the real local Qwen/llama.cpp attempt (or record it UNVERIFIED),
sign off disclosed limitations, and finalize the release decision. No claim of
approximately zero full-system overhead; the empirical guard's ~1.4-2.2 s per
classification cost is reported separately.
 — Performance, release automation, scientific report

**Deliverables:** benchmarks of kernel decision p50/p95/p99, TTFT/total latency,
tokens/s, CPU/GPU/RAM/VRAM; guard overhead measured separately; `scripts/verify.sh`
and `.ps1`; `cargo audit`/`cargo deny`; gates JSON/MD with commit SHA and
environment; final scientific report (`reports/FINAL_REPORT.md`) with claims,
evidence, assumptions, exclusions and replication instructions; clean tree.
**Acceptance:** full gate suite executed and captured; all feasible critical
gates PASS; remaining failures disclosed; goal completion evidence assembled.

## Cross-cutting workstreams

- **Formal verification** (Phase 2–3, 9): `formal/Axiom.tla` implemented
  (sessions, grants, proposals, approvals, execution, revocation, shutdown,
  policy update, crash recovery; invariants I1-I8 + receipt integrity).
  Two correct TLC configurations pass exhaustively on their bounded state
  spaces; eight intentional mutants each produce a counterexample for the
  removed check (non-vacuous enforcement). Trace-conformance is DONE: the
  bounded model is ported to Rust, its distinct reachable state set matches
  TLC exactly (114,620), and 458,432 authorization decisions over that graph
  match the production kernel with zero mismatches (EVIDENCE E7). Remaining
  proof obligations: refinement proof, MAC/crypto abstraction, real-time model.
- **Windows/WSL2**: development + fixture tests on Windows; portable reference
  (Podman/isolation) `BLOCKED` on Windows, validated on Linux/WSL2 where
  feasible.
- **GPU**: CPU-first reference; CUDA path only as a separately tested optional
  track; otherwise `UNVERIFIED`.
- **Docs/checkpointing**: maintain `PROGRESS.md`/`EVIDENCE.md` every round.

## Known environment constraints (this host, 2026-12-11)

- Windows 11; no rootless Podman ⇒ OS-isolation gates `BLOCKED` locally.
- No system Java ⇒ TLA+ toolchain vendored under `.tools/` (delegated).
- GNU Rust toolchain used (MSVC linker absent).
- llama.cpp / Qwen / Granite Guardian weights not yet fetched ⇒ real model
  gates `UNVERIFIED` until executed; mocks never count as model success.

## Explicit non-goals (do not let them creep in)

- No claim of universal safety, perfect alignment, zero jailbreaks, or
  unbreakable security.
- No distributed atomicity across external providers; no rollback of
  irreversible external effects.
- No defence against a subverted administrator, host kernel, firmware,
  hardware implant, physical access, or all timing/covert channels.
