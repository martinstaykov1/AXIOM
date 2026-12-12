# AXIOM — Evidence ledger

> This file records **actual executed evidence**, not intentions. Every row is
> reproducible from the repository at the recorded commit. Claims in
> `RESEARCH.md`, `docs/ARCHITECTURE.md`, `docs/THREAT_MODEL.md` and the final report must
> cite rows here. Absence of a row means "not verified".
>
> Status legend: `PASS` (executed, output captured, reproducible), `FAIL`
> (executed, failed — disclosed), `BLOCKED` (environment/hardware/credentials
> prevent execution), `UNVERIFIED` (not yet executed), `N/A`.
>
> Machine-readable gates: `reports/gates.json` + `reports/gates.md`.
> Full execution log: `PROGRESS.md`. Formal toolchain details:
> `formal/README.md`.

## E0 — Environment (2026-12-11, bootstrap)

| ID | Fact | How evidenced |
|---|---|---|
| E0.1 | Host: Windows 11 Pro 26H2 (build 10.0.26300.10248), Intel i7-14700F (20C/28T), 31.8 GiB RAM, NVIDIA RTX 4070 SUPER 12,282 MiB (driver 610.88), 554 GiB free on C:, 702 GiB on D: | PowerShell `Get-CimInstance` probes; `docs/environment.md` |
| E0.2 | Rust 1.99.0 (2026-09-28) pinned via `rust-toolchain.toml`; actual build host uses local rustup override `1.99.0-x86_64-pc-windows-gnu` because no MSVC linker/Windows SDK is installed | `rustc --version`, `cargo --version`, `rustup override list` |
| E0.3 | GNU toolchain compiles and runs hello-world; MSVC toolchain fails with `linker link.exe not found` | direct `rustc` invocations |
| E0.4 | Python 3.12.10, pytest 9.1.1, httpx 0.28.1, torch 2.14.1+cpu (`torch.cuda.is_available()=False`), transformers 5.20.1, numpy 2.5.4, pip 25.0.1, uv 0.12.13; no standalone llama.cpp binaries; Ollama 0.40.21 installed (not used as a project dependency) | `python` import/version probes in `docs/environment.md` |
| E0.5 | Network egress verified: `index.crates.io` 200, `static.crates.io` 200, GitHub 200, Hugging Face 200, PyPI 200, Docker Hub reachable (401 registry auth) | `Invoke-WebRequest` probes |
| E0.6 | `cargo-audit` 0.22.2, `cargo-deny` 0.22.3, `cargo-fuzz` 0.13.2 installed via `cargo install --locked`; versions recorded in this ledger | `cargo audit/deny/fuzz --version` |
| E0.7 | No `podman` on PATH, no Docker engine running, no Ubuntu WSL distro (only stopped `docker-desktop` distro); WSL2 platform itself available | `docs/environment.md`, `wsl -l -v`, `docker version` |
| E0.8 | Rust 1.99.0 rustfmt 1.10.0 / clippy 0.1.99 available; GCC 16.2.0 (MinGW-W64 UCRT) available; cmake 4.4.2, ninja 1.13.2 | version probes |
| E0.9 | Git identity configured (QUONTUM Developer); repo initialised on `main` | `git config`, `git init` |
| E0.10 | **Host workaround:** cargo build scripts that compile C (libsqlite3-sys, aws-lc-sys) fail with `0xC0000409`/temp-permission errors when using the user `%TEMP%` in this execution sandbox; redirecting `TMP`/`TEMP`/`TMPDIR` to `<repo>/.tmp` makes `cargo build --workspace` succeed (17.5 s). `scripts/verify.ps1`/`.sh` set this redirect; it is a host workaround, not a product requirement. | Reproduced failure + fix; see PROGRESS round 1 |
| E0.11 | No PowerShell 7 on PATH: only Windows PowerShell 5.1.26100.10248. All `.ps1` scripts are 5.1-compatible and ASCII-only (non-ASCII in a BOM-less `.ps1` breaks parsing under 5.1 - found and fixed in `scripts/verify.ps1`). | `$PSVersionTable`, parse failure reproduced |
| E0.12 | Dependency pin: `socket2` pinned `=0.6.5` because `0.6.6` fails to compile on `x86_64-pc-windows-gnu` (its IUCV support is cfg-gated on `target_env = "gnu"` without `target_os = "linux"`). | Build error reproduced; pin recorded in `Cargo.toml`; 0.6.5 builds |
| E0.13 | `lib.rs` unit tests use real code paths; no mocks in security tests (fixtures are deterministic instances of real types) | test review |

## E1 — Phase 1 documents and formal tooling

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E1.1 | `RESEARCH.md` literature review exists: 788 lines, 41 numbered sources (`S1`-`S41`), verified identities/URLs, contradictory-evidence section, novelty analysis, 8 explicit `[UNVERIFIED]` markers | PASS | `RESEARCH.md`; subagent report in PROGRESS |
| E1.2 | `docs/THREAT_MODEL.md` exists: 659 lines, trust boundaries TB1-TB9, adversaries A1-A12, assumptions AS1-AS17, invariants I1-I10, STRIDE matrix, threat catalogue T01-T39, detailed scenarios S1-S10, exclusions EX1-EX20, residual register RR1-RR16, falsification hypotheses H1-H13, Mermaid diagrams (rendering UNVERIFIED) | PASS (document) / UNVERIFIED (Mermaid render) | `docs/THREAT_MODEL.md` |
| E1.3 | `docs/ARCHITECTURE.md`, `SPECIFICATION.md` (normative), `PLAN.md`, `AGENTS.md` exist | PASS | `docs/ARCHITECTURE.md` (moved from repo root for the public release); other files in repo root |
| E1.4 | Pinned TLA+/TLC toolchain installed under `.tools/` (git-ignored): Eclipse Temurin JDK `21.0.13.1+2` SHA-256 `bbebea14...4fbf2`; `tla2tools.jar` `v1.7.4` (TLC 2.19) SHA-256 `936a2620...50e88`; official SHA-1 `bee4a54f...5104` cross-checked | PASS | `formal/README.md`, `scripts/setup_formal.ps1` |
| E1.5 | TLC smoke model check actually executed: exit 0, `No error has been found`, **6 states generated, 4 distinct, depth 2**, TLC 2.19 on Java 21.0.13.1, wall 8.72 s (TLC startup dominates: host `SecureRandom` seed ~8 s; model check <0.1 s) | PASS | `formal/smoke/run_smoke.ps1`; `formal/smoke/last_run.txt`; `formal/README.md` |
| E1.6 | Setup scripts are idempotent, verify SHA-256, fail closed on mismatch (negative test captured), and support `-Force`; Linux/macOS scripts syntax-checked only (`bash -n`) - runtime UNVERIFIED on Windows-only host | PASS (Windows) / UNVERIFIED (Linux) | `formal/README.md` |
| E1.7 | `formal/Axiom.tla` + TLC configurations for invariants I1-I8 | UNVERIFIED | not yet implemented (next rounds) |

## E2 — Phase 2 trusted core (`axiom-core`, `axiom-policy`)

Exact commands (with `TMP/TEMP/TMPDIR=<repo>/.tmp`):

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E2.1 | Workspace of 7 crates builds with pinned dependencies (`Cargo.lock` committed; exact `=` versions in `Cargo.toml`) | PASS | `cargo build --workspace` exit 0 (17.5 s incremental) |
| E2.2 | 112 tests pass: 83 core unit + 5 core property tests + 18 policy unit + 3 policy property + 3 lab-policy integration tests; 0 failed | PASS | `cargo test --workspace --locked`; `reports/gates.json` |
| E2.3 | Canonical encoding is deterministic and injective over action arguments (domain-separated binary encoding with length prefixes; property `canonical_encoding_deterministic_and_injective`) | PASS | `axiom-core/tests/properties.rs`; `action.rs` tests |
| E2.4 | `authorize` is deterministic, deny-by-default, and revocation/expiry/exhaustion/shutdown never widen to Allow (property `authorize_deterministic_and_monotone`) | PASS | `authz.rs` tests + `tests/properties.rs` |
| E2.5 | Mandatory prohibitions cannot be overridden by grants/approvals (unit tests: forbidden operation, untrusted-control medium-risk effect, confidential release, transfer ceiling/currency) | PASS | `authz.rs` tests |
| E2.6 | Approval binding: valid MAC verifies; tampered binding/MAC/wrong key/expired/replayed/redirected approvals deny (unit + proptest: all single-bit MAC flips and binding mutations rejected) | PASS | `axiom-policy/src/approval.rs`, `axiom-policy/tests/properties.rs` |
| E2.7 | Policy validation rejects unknown keys at every level, bad schema/version, contradictory rules, duplicate grants, bad destinations/session selectors/limits, oversize documents; digest is semantic (cosmetic changes identical, semantic changes differ) | PASS | `axiom-policy/src/policy.rs` tests; `tests/lab_policy.rs` |
| E2.8 | Capability issuance: fresh 256-bit OS-random IDs per issuance, grants bound to tenant/principal/session/policy version+digest, expired/foreign grants yield nothing | PASS | `axiom-policy/src/policy.rs` tests; `policies/lab.toml` (7 grants, 6 for alice, 1 for bob) |
| E2.9 | Audit hash chain verifies and detects tampering/removal/reordering/wrong genesis | PASS | `axiom-core/src/audit.rs`, `axiom-policy/src/audit_chain.rs` tests |
| E2.10 | Contract-property: unknown extra JSON fields always rejected; arbitrary pasted strings never panic the parser; oversize resource ids rejected (proptest) | PASS | `axiom-core/tests/properties.rs` |
| E2.11 | `#![forbid(unsafe_code)]` + workspace `unsafe_code = "forbid"` in all crates | PASS | crate roots; clippy gate |

Not yet claimed: broker execution pipeline, crash recovery, HTTP gateway,
adapters, local runtime isolation, guards, tools, SDK, TLA+ Axiom model,
benchmarks. These are Phase 3+ work; gates in `reports/gates.md` show
`UNVERIFIED`/`BLOCKED` with reasons.

## E3 — Full gate suite snapshot (2026-12-11, after Round 1 commit)

`powershell.exe -NoProfile -File scripts/verify.ps1` (full, not `-Quick`) on
commit `e5b8450` (tree dirtied only by the in-progress docs/scripts updates at
run time; a clean-tree rerun is performed immediately before the report is
committed):

| Gate | Status | Note |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | 112 passed, 0 failed (all workspace targets) |
| release-build | PASS | `cargo build --workspace --release --locked` |
| cargo-audit | PASS | RustSec advisory DB, no unfixed advisories |
| cargo-deny | PASS | advisories ok, bans ok, licenses ok, sources ok (deny.toml) |
| tlc-axiom | UNVERIFIED | `formal/Axiom.tla` not yet implemented |
| tlc-smoke | PASS | TLC 2.19: 6 states, 4 distinct, no error |
| lab-policy | PASS | committed `policies/lab.toml` validates + issues 6/1/0 capabilities |
| python-tests | UNVERIFIED | no Python tests yet (Phases 6-7) |
| os-isolation | BLOCKED | no rootless Podman / Linux namespaces on this Windows host |
| fuzz-smoke | BLOCKED | fuzz targets not implemented yet (Phase 2 follow-up) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | all required documents present |

Summary: **PASS=9 FAIL=0 BLOCKED=2 UNVERIFIED=3**. Raw data:
`reports/gates.json`; human summary: `reports/gates.md`.

Additional executed facts this round:

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E3.1 | Dependency policy passes with `deny.toml` (no yanked crates, allowed licenses, single registry source, no wildcard path deps) | PASS | `cargo deny check` exit 0; `deny.toml` |
| E3.2 | Full release build succeeds with pinned deps (thin LTO, codegen-units 1) | PASS | verify gate `release-build` |
| E3.3 | Gate runner writes machine-readable + human-readable reports with commit SHA, host, Rust/Python versions, durations, statuses and non-PASS reasons | PASS | `reports/gates.json`, `reports/gates.md` |
| E3.4 | Host workaround required for `cargo-deny` too: default `CARGO_HOME` is read-only for its advisory DB under the execution sandbox; verify scripts use a workspace-local `.cargo-home` for this gate only (git-ignored). | PASS (workaround) | `scripts/verify.ps1` cargo-deny action |
| E3.5 | Flaky property test found and fixed: `any_binding_change_rejected` could generate a zero XOR mutation (no change) and then assert rejection. Fix constrains the strategy to a guaranteed mutation (`1..=255`), preserving the property "any change must be rejected"; the test now passes deterministically. | PASS | `crates/axiom-policy/tests/properties.rs` |
## E4 - Phase 3 execution broker (Round 2)

Commands (with `TMP/TEMP/TMPDIR=<repo>/.tmp`):

```powershell
cargo test -p axiom-broker --all-targets --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
```

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E4.1 | `axiom-broker` implements the normative pipeline: trusted context assembly → pure `authorize` → requester/approval handling → revalidation and atomic commit at the linearization point → typed adapter execution → receipt finalization → hash-chained audit. | PASS | `crates/axiom-broker/src/broker.rs`; 15 integration tests |
| E4.2 | SQLite store configured WAL + `synchronous=FULL` + foreign keys + busy timeout; receipts/capabilities/audit persist across close/reopen. | PASS | `store.rs` `commit_effect_consumes_capability_and_finalize_is_durable` (reopens the database file and verifies receipt + use counter + audit chain) |
| E4.3 | The commit transaction is atomic: capability consumption (`uses+1` subject to `uses<max_uses`, non-revoked, unexpired), approval consumption, `Uncertain` placeholder receipt and `EffectCommitted` audit either all occur or none do; conflict changes nothing. | PASS | `exhausted_capability_commit_conflicts`, `expired_capability_commit_conflicts`; integration `missing_adapter_fails_closed_without_committing` (no adapter ⇒ no consumption, no receipt) |
| E4.4 | Concurrent proposals against a single-use capability result in exactly one execution and seven denials (8 concurrent tasks, 4-worker runtime). | PASS | `concurrent_proposals_consume_a_single_use_capability_once`: executed=1, denied=7, adapter calls=1, uses=1 |
| E4.5 | Approval flow: requirement is returned for approval-gated operations; only the admin-key path can sign; approval is bound to the exact canonical action + session + policy version/digest + nonce + expiry; it is single-use; redirected/expired/reused approvals fail closed. | PASS | `approval_flow_requires_and_then_executes`, `approval_must_match_the_exact_action`, `expired_approval_request_cannot_be_signed`; store tests `pending_approval_flow_signs_and_issues_approval` |
| E4.6 | Session revocation and emergency stop deny all new effects; stop is durable and bumps the revocation epoch. | PASS | `session_revocation_prevents_execution`, `emergency_stop_prevents_new_effects`, store `emergency_stop_is_durable_and_bumps_epoch` |
| E4.7 | Crash-recovery semantics: a committed effect that was never finalized is reported `Uncertain` by the recovery scan, is never retried, and the scan is audited. Adapter timeouts leave the receipt `Uncertain` (no blind retry). | PASS (in-process simulation) | `store::recovery_preserves_uncertain_receipts_and_audits_scan`; integration `adapter_timeout_leaves_uncertain_outcome_and_recovery_preserves_it`. Real OS process-kill crash tests are deferred to the Phase 9 harness and remain UNVERIFIED. |
| E4.8 | Audit hash chain detects tampering; chain verification covers session creation, capability issuance, decisions, commits, finalizations, approvals, revocations, stops, recovery and policy reloads. | PASS | `tampered_audit_event_breaks_chain_verification`; all integration tests call `verify_audit_chain` |
| E4.9 | Policy reload closes active sessions (fail closed); tenant isolation prevents cross-tenant capability acquisition; missing adapters fail closed before consumption. | PASS | `policy_reload_closes_existing_sessions`, `cross_tenant_sessions_get_no_foreign_authority`, `missing_adapter_fails_closed_without_committing` |
| E4.10 | Workspace test suite: **140 tests pass** (83 core + 5 core props + 18 policy + 3 policy props + 3 lab-policy + 13 broker unit + 15 broker integration), 0 failed; clippy `-D warnings` and fmt clean. | PASS | `cargo test --workspace --locked`; gate report |

## E5 - Phase 3 formal model (Round 2)

Toolchain: Eclipse Temurin JDK 21.0.13.1+2, `tla2tools.jar` v1.7.4 (TLC 2.19),
SHA-256 `936a2620...50e88` (see E1.4). Model: `formal/Axiom.tla`; runner:
`formal/run_axiom.ps1`; machine summary: `formal/tlc-summary.json`; human
summary: `formal/tlc-summary.md`.

Model scope: session creation, grant-derived capability issuance, proposals
with deterministic authorization, approval request/grant/consume, execution at
the linearization point, capability/session revocation, emergency stop, policy
update (closes sessions), crash recovery (committed → finalized or uncertain;
no replay path), and intentional mutant variants. Invariants checked:
`NoEffectWithoutAuthority`, `NoSelfGrantedPermissions`,
`NoExecutionAfterRevocation`, `NoEffectAfterShutdownAck`,
`NoUnauthorizedRelease`, `NoUnauthorizedPolicyChange`,
`NoCapabilityReuseBeyondScope`, `NoCrossTenantAccess`,
`EveryEffectHasReceipt`, `NoDuplicateEffects`, `TypeOK`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E5.1 | Correct "small" configuration (1 session, 4 grants, 4 actions, max 2 effects, clock ≤ 2, policy version ≤ 1): all invariants hold, exhaustive bounded exploration. | PASS | TLC: **883,549 states generated, 114,620 distinct, depth 21, 10.84 s**, `No error has been found` |
| E5.2 | Correct "dual" configuration (2 sessions/principals, 3 grants, max 1 effect, clock ≤ 2, policy version ≤ 1): all invariants hold, exhaustive bounded exploration. | PASS | TLC: **18,003,199 states generated, 1,509,716 distinct, depth 22, 44.5 s** |
| E5.3 | Non-vacuity: the actions needed for the security argument actually occur in the correct configurations (coverage transitions > 0). | PASS | small: CreateSession 12, Approve 19,136, Execute 320, RevokeSession 32,904, EmergencyStop 56,954, AdvanceTime 48,176, PolicyUpdate 33,266, Recover 60,048, FinalizeIntent 60,048; dual: all required actions > 0 (Approve 258,080, Execute 2,676, ...) |
| E5.4 | Intentional invariant-breaking mutants each produce a TLC counterexample for the specific removed check (so each invariant is necessary, not vacuous). | PASS | 8 mutants: no-shutdown → `NoEffectAfterShutdownAck`; no-revocation → `NoExecutionAfterRevocation`; ignore-uses → `NoCapabilityReuseBeyondScope`; ignore-label → `NoUnauthorizedRelease`; self-grant → `NoSelfGrantedPermissions`; unauthorized-policy-change → `NoUnauthorizedPolicyChange`; skip-receipt → `EveryEffectHasReceipt`; replay-uncertain → `NoDuplicateEffects` |
| E5.5 | The formal runner is reproducible: pinned artifact hash and Java version recorded in the summary; configs are committed; exit status is non-zero on any unexpected result. | PASS (Windows path) | `formal/run_axiom.ps1` exit 0; `formal/tlc-summary.json`; bash runner `formal/run_axiom.sh` syntax-checked only (runtime UNVERIFIED on this Windows-only host) |
| E5.6 | TLA+ results are finite-state checks of an abstract design, not a proof of the Rust implementation; trace-conformance tests between model and kernel are not yet implemented. | UNVERIFIED | explicit scope limitation recorded in `formal/tlc-summary.md`, `docs/ARCHITECTURE.md` §11 and here; planned Round 3 |
## E6 - Full gate suite snapshot after Round 2

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full, including the complete TLA+ matrix) executed on the Round 2 working
tree. Exact timings, commit SHA and environment are in `reports/gates.json`
(a clean-tree re-run is committed with the Round 2 evidence commit).

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **140 tests**, 0 failed (all workspace targets) |
| release-build | PASS | `cargo build --workspace --release --locked` |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok (`deny.toml`) |
| tlc-axiom | PASS | full TLA+ matrix: 2 correct configs + 8 mutants (127 s) |
| tlc-smoke | PASS | toolchain smoke: 6 states, no error |
| tlc-conformance | UNVERIFIED | model/Rust trace-conformance not implemented yet (Round 3) |
| lab-policy | PASS | committed `policies/lab.toml` validates + issues expected capabilities |
| python-tests | UNVERIFIED | no Python tests yet (Phases 6-7) |
| os-isolation | BLOCKED | no rootless Podman / Linux namespaces on this Windows host |
| fuzz-smoke | BLOCKED | fuzz targets not implemented yet (Round 3) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | required documents present |

Summary: **PASS=10 FAIL=0 BLOCKED=2 UNVERIFIED=3**.
## E7 - Formal/Rust trace conformance (Round 3)

Artifact: `crates/axiom-broker/tests/formal_conformance.rs` (test
`rust_kernel_matches_tla_authorization_over_reachable_states`).

Method: the bounded `formal/Axiom.tla` transition system (Config = "small",
Mode = "correct") was ported to Rust, its reachable state graph enumerated
exhaustively, and for **every reachable state, session and action** the model's
deterministic `Authorize` decision was compared with the real production kernel
`axiom_core::authz::authorize` on a faithful mapping of the abstract state into
typed AXIOM records (capabilities incl. policy version/digest and bounded
constraints, approvals, labels, mandatory rules, trusted clock, shutdown flag).

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E7.1 | The Rust port reproduces the model's reachable state set exactly: **114,620 distinct states**, identical to TLC's exhaustive exploration (the conformance target). | PASS | conformance test assertion |
| E7.2 | Over that complete state set: **458,432 (state, session, action) authorization decisions** compared; **zero mismatches** between the TLA+ `Authorize` semantics and the Rust kernel (Allow / Deny / RequireApproval categories). | PASS | conformance test assertion; the 12 session-less reachable states are excluded from decision comparison because authorization requires a session at all (model: deny by absence) |
| E7.3 | Model safety invariants (effect authority, revocation, shutdown, release label, self-grant/cross-tenant, use-limit, receipt presence, unique operation ids) hold on every reachable state; also checked by TLC. | PASS | `assert_model_invariants` over all 114,620 states |
| E7.4 | TLC's reported "states generated" counter (883,549) differs by 10,064 from the direct sum of successors over the same reachable state set (873,485); the distinct state set is identical, so decision conformance is unaffected. The delta is reported by the test, not hidden. | PASS (disclosed) | conformance test eprintln/assert; TLC summary |
| E7.5 | Abstraction gaps are explicit: the model abstracts MAC cryptography (approvals assumed unforgeable; MAC covered separately by unit/property tests), payload contents, and real time; the mapping is documented inline; the model is bounded. | PASS (documented) | test header/comment; this row |

Scope statement: this is trace-conformance evidence for the bounded design, not
a refinement proof of the Rust implementation.
## E8 - Fuzzing and randomized parser robustness (Round 3)

Artifacts: `fuzz/` (two cargo-fuzz targets, corpus seeds, pinned `libfuzzer-sys
0.4.13`, README), `crates/axiom-core/tests/properties.rs`,
`crates/axiom-policy/tests/properties.rs`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E8.1 | Coverage-guided fuzz targets are implemented for the two external parser boundaries: strict `ActionProposal`/`Action` JSON and the TOML policy validator, with seed corpora and reproducible instructions. | PASS (code) | `fuzz/fuzz_targets/*.rs`, `fuzz/corpus/`, `fuzz/README.md` |
| E8.2 | The cargo-fuzz runtime is unavailable on this development host. Exact failures: (a) default build: `error: address sanitizer is not supported for this target` (`x86_64-pc-windows-gnu`); (b) `--sanitizer none`: `libfuzzer-sys` C++ shim uses MSVC-only `__pragma` and fails to compile with MinGW g++. No MSVC linker/build tools are installed. | BLOCKED (host) | captured build logs; `fuzz/README.md`; gate `fuzz-smoke` |
| E8.3 | A coverage-guided fuzz campaign has NOT been executed and is not claimed; the gate stays BLOCKED until run on Linux or an MSVC host. | UNVERIFIED | gate `fuzz-smoke` = BLOCKED with reason |
| E8.4 | Interim executable parser-robustness: proptest suites with `PROPTEST_CASES=5000` (arbitrary UTF-8 policy TOML; truncations/insertions of a valid policy; arbitrary/tool-length JSON; truncations of a valid proposal) show no panics and only validated accepted values. This is randomized property testing, not coverage-guided fuzzing, and is reported separately. | PASS | gate `parser-robustness` (18.5 s); `cargo test -p axiom-core -p axiom-policy --test properties` |
| E8.5 | Un-caught panics in the fuzzed parsers: none observed in the randomized suites; absence of evidence is not evidence of absence. | PARTIAL (documented) | E8.4 |

## E9 - Full gate suite snapshot after Round 3

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 3 working tree; a clean-tree re-run is committed with the
Round 3 evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | 142 tests (140 pre-existing + 2 formal-conformance), 0 failed |
| release-build | PASS | workspace release build |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix: 2 correct configs + 8 mutants |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | full-graph model/Rust decision conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuance |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| python-tests | UNVERIFIED | no Python tests yet (Phases 6-7) |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | required documents present |

Summary: **PASS=12 FAIL=0 BLOCKED=2 UNVERIFIED=2**.
## E10 - Phase 5 model adapters (Round 4)

Artifact: `crates/axiom-adapters` (21 tests: 16 unit + 5 loopback-HTTP
integration tests).

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E10.1 | `ModelAdapter` trait implemented with closed typed request/response and a sanitized closed error enum; four adapters: OpenAI-compatible HTTPS (also DeepSeek-compatible shape), Anthropic Messages HTTPS, local llama.cpp (loopback-only OpenAI-compatible), deterministic adversarial fixture (no I/O). | PASS | `model_adapter` trait; unit tests per adapter; `cargo test -p axiom-adapters` |
| E10.2 | Hardening: remote endpoints must be HTTPS; plain HTTP only for explicitly opted-in loopback; userinfo/scheme/garbage URLs rejected; redirects disabled; connect/total deadlines; request/response byte limits; per-adapter concurrency semaphore + fixed-window rate quota; TLS validated with rustls (optional private roots); API keys zeroizing, redacted, env-only. | PASS | `config.rs` tests (`remote_config_requires_https`, `loopback_http_allowed_only_for_local`, `rejects_userinfo_and_bad_schemes`, `api_key_is_redacted_and_validated`, `rate_limiter_enforces_fixed_window`) |
| E10.3 | HTTP behaviour against a local loopback server: request forwarded with configured upstream model (never client-controlled), redirect not followed, oversized response rejected before reading, non-success status mapped without provider body, invalid schema rejected. | PASS | `tests/http_behavior.rs` (5 tests) |
| E10.4 | Fixture adapter is deterministic and scripted (reply/failure/delay), exposes call counts, and its adversarial script is text-only (cannot cause effects; effects require typed broker authorization). | PASS | `fixture.rs` tests |
| E10.5 | Real provider endpoints (OpenAI/Anthropic/DeepSeek) were NOT contacted: no credentials/budget were provided, and no mock success is presented as real-provider success. (The synthetic private-CA HTTPS upstream test was later implemented and passes — see E14.) | UNVERIFIED (real providers only) | this row; E14 |

## E11 - Phase 5 gateway (Round 4)

Artifact: `crates/axiom-gateway` (19 tests: 8 unit + 11 end-to-end over tower
`oneshot`). No sockets are bound in tests.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E11.1 | Scoped 256-bit API tokens: raw token shown once, only SHA-256 hash stored, constant-time authentication, malformed/unknown/revoked tokens rejected; independent 256-bit admin credential for the separate admin listener. | PASS | `auth.rs` tests; gateway tests (401 cases) |
| E11.2 | Public routes: `/healthz` (no auth), `/v1/models`, non-streaming `/v1/chat/completions`, `POST /v1/sessions`, `GET /v1/sessions/{id}`, `POST /v1/sessions/{id}/actions`, `GET /v1/actions/{operation_id}`, `GET /v1/audit`; `x-axiom-policy-version` response header. | PASS | `tests/gateway_api.rs` (11 tests) |
| E11.3 | OpenAI-compatible subset rejects unsupported features explicitly (`stream:true`, `tools`, `functions`, `n>1`, `logprobs`, `response_format`, unknown fields, tool/function messages) and unknown model routes with `model_not_found`; unknown action operations are rejected by the closed `Action` schema. | PASS | `unsupported_chat_features_are_rejected_explicitly`, `models_list_and_unknown_model_rejection`, `typed_action_executes_through_broker...` |
| E11.4 | Tenant/session separation: a token can only read/use sessions and receipts of its own tenant and principal (cross-tenant access returns 404). | PASS | `scope_enforcement_and_session_tenant_separation`; receipt cross-tenant test |
| E11.5 | Remote model destinations are default-deny data releases: without an exact `(tenant, adapter id, confidentiality ceiling)` grant the gateway returns 403 `release_denied` and audits `ModelCallBlocked`; with the grant the release gate passes and the call is attempted (unreachable test endpoint yields sanitized 502). | PASS | `remote_model_release_is_default_deny` |
| E11.6 | Typed actions execute through the broker; public receipt/audit views omit capability ids, approval ids and idempotency keys (serialized response asserted not to contain them). | PASS | `typed_action_executes_through_broker_and_hides_capability_id`; `audit_route_is_scoped_and_hides_authority_records` |
| E11.7 | Admin plane (separate router/listener, independent credential): status, approve/reject pending approvals, revoke session, emergency stop, policy reload, token issuance. Admin routes are absent from the public router; wrong admin token rejected. | PASS | `admin_approval_flow_and_emergency_stop`, `admin_can_issue_tokens_used_by_public_api` |
| E11.8 | Approval flow end-to-end: propose approval-gated action → `approval_required` → admin approval → re-proposal executes exactly once; emergency stop → subsequent proposal denied `shutdown`. Audit scope enforced. | PASS | same tests |
| E11.9 | Request body limits enforced (413), default loopback binds, non-loopback bind requires explicit opt-in, release grants and resource labels are operator-configured with default deny/absent fail-closed behaviour. | PASS | `request_body_limit_is_enforced`; config unit tests |
| E11.10 | Not implemented / not claimed: guarded SSE streaming (rejected explicitly), synthetic-HTTPS upstream integration test, Unix-socket admin transport, dashboard/CLI integration, per-token rate limiting. | UNVERIFIED | tracked in PLAN/ARCHITECTURE §8 |

## E12 - Full gate suite snapshot after Round 4

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 4 working tree; a clean-tree re-run is committed with the
Round 4 evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **185 tests**, 0 failed across the workspace |
| release-build | PASS | workspace release build |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix: 2 correct configs + 8 mutants |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | full-graph model/Rust decision conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuance |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| python-tests | UNVERIFIED | no Python guard/SDK tests yet (Phases 6-7) |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | required documents present |

Summary: **PASS=12 FAIL=0 BLOCKED=2 UNVERIFIED=2**.
## E13 - Phase 4 local runtime construction and fail-closed supervision (Round 5)

Artifact: `crates/axiom-runtime` (16 unit tests). Real OS isolation is
**BLOCKED/UNVERIFIED** on the current Windows host; see E13.4.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E13.1 | Pure `SandboxSpec` validation + deterministic `podman run` command construction: digest-pinned image, read-only rootfs, `--network none`, `--cap-drop ALL`, `no-new-privileges`, seccomp, PID/memory/swap/CPU limits, non-root UID, noexec/nosuid/nodev tmpfs, exactly one read-only weights mount and one dedicated IPC directory; rejects privileged/host-network requests, unpinned images, home/engine-socket/credential mounts, root container user, device requests and unsafe GPU specs. | PASS | `sandbox.rs` tests (`run_plan_contains_required_isolation_flags`, `rejects_unpinned_image`, `rejects_unsafe_specifications`, `gpu_mode_adds_only_explicit_devices`, `rejects_home_directory_mount`) |
| E13.2 | Engine-truth verification: parses `podman inspect`, then enforces network/read-only/privileged/cap-drops/no-new-privileges/seccomp/PID/memory/CPU/user/mount allow-list/device rules and rejects credential-like environment variables; a command line alone is never accepted as evidence. Tests mutate a valid inspection for each property and require detection. | PASS | `inspect.rs` tests (`valid_inspection_passes`, `every_isolation_violation_is_detected` 14 cases, `malformed_inspection_is_rejected`) |
| E13.3 | Fail-closed lifecycle manager: non-Linux platform fails before invoking Podman; missing Podman, rootful Podman, missing weights/seccomp, command failure, inspection mismatch and missing inference socket all fail closed with cleanup (stop/remove invoked); the only success path returns a verified handle. `doctor` reports per-check readiness; non-Linux overall is BLOCKED. | PASS | `manager.rs` tests (6: non-Linux/no Podman/rootful/success/inspection-mismatch cleanup/socket-timeout cleanup/doctor) |
| E13.4 | Real OS isolation (rootless Podman + Linux namespaces) executable on this host. | BLOCKED | No rootless Podman/Linux userspace on the Windows host. `scripts/os_isolation_test.sh` is committed, syntax-checked (`bash -n`, exit 0), and performs engine-inspection + in-container probes on Linux; it exits `2` (BLOCKED) when prerequisites are absent. The `os-isolation` gate is BLOCKED, never PASS. |
| E13.5 | Container image pinned by digest; llama.cpp Unix-socket IPC verified; GPU isolation verified on RTX 4070 SUPER. | UNVERIFIED | Open items documented in `deploy/README.md` (no fabricated digest; `--unix-socket` flag must be verified against a pinned llama.cpp build; GPU mode implemented as explicit `nvidia.com/gpu=<index>` only). |

## E14 - Synthetic HTTPS upstream TLS verification (Round 5)

Artifact: `crates/axiom-adapters/tests/https_upstream.rs` (3 tests) with
dev-dependencies pinned (`rcgen =0.14.12` with `aws_lc_rs` backend,
`tokio-rustls =0.26.6`); no provider credentials or external network.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E14.1 | The remote HTTPS adapter completes a real TLS connection to a synthetic private-CA upstream, validates the certificate chain against an operator-supplied root, sends the configured upstream model id and bearer API key inside the TLS session, and parses a valid OpenAI-compatible response. | PASS | `remote_adapter_completes_over_verified_tls`: 1 completed handshake, `POST /v1/chat/completions`, `authorization: bearer sk-test`, `"model":"gpt-test"`, text `"tls reply"` |
| E14.2 | Without the private root, certificate validation fails and no HTTP request is sent (no silent insecure fallback). | PASS | `tls_verification_failure_is_rejected`: `AdapterError::Transport(_)`, 0 completed handshakes, 0 HTTP requests, error message does not leak the key |
| E14.3 | Redirects over TLS are not followed. | PASS | `redirect_over_tls_is_not_followed`: `UpstreamStatus(302)`, exactly 1 handshake/1 request |
| E14.4 | Same behaviour on Linux/macOS (different platform-verifier backend). | UNVERIFIED | Test is host-local (Windows/CryptoAPI verified); Linux/macOS expected to pass with the same root-anchor mechanism but not executed here. |

## E15 - Phase 6 communication safeguards (Round 5)

Artifacts: `crates/axiom-gateway/src/guard.rs`, gateway guard integration,
`crates/axiom-gateway/tests/guard_client.rs` (7 tests), and the isolated
Python guard service `guard/` (74 pytest tests + real-model spot check).

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E15.1 | STRICT profile releases only text assembled from trusted templates + constrained fields (`StrictCategory`, `[A-Z0-9_]{1,32}` code); malformed JSON, unknown fields, invalid categories/codes or free text are withheld and audited (`guard_blocked`). | PASS | `strict_profile_releases_only_trusted_template`, `strict_invalid_output_is_withheld`; `strict_answer_validation_and_rendering` unit tests |
| E15.2 | Deterministic checks enforce size/encoding bounds and block credential-shaped output (PEM private-key blocks, AWS key shape, `sk-` token shape) before any classifier; documented as pattern-level defense with false-positive risk. | PASS | `deterministic_checks_catch_credentials_and_bad_encoding` |
| E15.3 | ASSISTANT profile calls the guard on both prompt and complete response; any Block/Review verdict withholds output behind a trusted template; non-empirical verdicts never allow release; guard errors fail closed (HTTP 503 `guard_unavailable`) and are audited (`guard_failed_closed`); no prompt/response content is logged or audited. | PASS | gateway tests `assistant_guard_blocks_unsafe_response`, `assistant_guard_unavailable_fails_closed`; `verdict_fails_closed_for_non_empirical_or_non_allow` |
| E15.4 | Guard-service protocol client: loopback-HTTP-only endpoint validation, bounded request/response, strict verdict schema, empirical flag required, non-2xx/malformed/oversized responses fail closed. | PASS | `tests/guard_client.rs` (7 tests: request shape, non-empirical rejection, block, 503, malformed, oversize, endpoint rejection) |
| E15.5 | Python guard service is loopback-only, closed-schema, metadata-only logging, 256 KiB body bound, 503 on classifier failure, and refuses non-loopback binds/startup without a classifier. | PASS | `guard/tests` pytest **74 passed** (scripted classifier; no weights required) |
| E15.6 | Real pinned Granite Guardian 3.1 2B runs offline on CPU with the official template: 6-item pre-declared spot check, 3/3 benign allow, 3/3 generic harmful block, deterministic scores across runs; fail-closed startup verified (`--host 0.0.0.0` and empty cache both exit 2). | PASS (spot check only) | `guard/RESULTS.md`: revision `81145486e85c6c82c01e759c0356d9d6da4d21a5`, snapshot 14 files/5,071,953,645 B, load 10.1 s, classification ~1.44-1.55 s/item; raw log `guard/.cache/smoke_real.run2.stdout.log` (git-ignored) |
| E15.7 | Guard accuracy/FPR/FNR, adversarial evasion, multilingual behaviour, throughput/concurrency, and real-model HTTP end-to-end. | UNVERIFIED | 6-item non-adversarial sample is not an evaluation; documented limits in `guard/RESULTS.md` and THREAT_MODEL Appendix C. No guarantee claims are made. |

## E16 - Full gate suite snapshot after Round 5

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 5 working tree; clean-tree re-run committed with the
Round 5 evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **219 tests**, 0 failed |
| release-build | PASS | workspace release build |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix (2 correct configs + 8 mutants) |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | formal/Rust trace conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuances |
| python-tests | PASS | **74 pytest tests** (guard service, scripted classifier) |
| guard-real-model | PASS | real Granite Guardian spot check on pinned local weights (CPU) |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host (E13.4) |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | required documents present |

## E17 - Phase 7 typed tool registry and malicious fixtures (Round 6)

Artifact: `crates/axiom-broker/src/tools.rs` (7 tests), `fixtures/`,
`crates/axiom-gateway/tests/tool_flow.rs` (3 end-to-end tests).

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E17.1 | Five reference `EffectAdapter`s implemented with the exact trusted destinations (`documents`, `artifacts`, `records`, `inbox`, `ledger`): mapped read-only document reads, mapped workspace writes, structured record queries, append-only simulated inbox, in-memory simulated ledger. Resource ids are resolved through static operator mappings only; traversal/absolute/subdirectory mappings, duplicate mappings and unsafe filenames are rejected at construction; canonical-root containment is re-checked on every read. | PASS | `tools.rs` tests (`mapping_rejects_traversal_and_absolute_paths`, `document_reader_is_mapped_and_bounded`, `workspace_writes_exact_content`, `records_queries_match_ranges_and_are_deterministic`, `adapters_reject_wrong_action_kinds`) |
| E17.2 | Bounded effects and minimal disclosure: documents capped at 1 MiB and returned only as SHA-256 digest + byte count; artifacts capped at 100 kB and written via fsync+rename with symlink rejection; record queries capped at 1 000 records and 256 matches; receipts/audit/adapter details never contain payload content or secrets. | PASS | unit tests + `tool_flow` assertion that response/audit JSON contains neither document text, the synthetic secret marker, the message body nor `capability_id` |
| E17.3 | Intentional mutation tools: inbox and ledger are marked irreversible and use operation-id idempotency (replayed adapter call cannot duplicate a message or debit); a reused operation id with different content is rejected; insufficient funds, unknown accounts/currencies/recipients, unknown inboxes/datasets/artifacts and wrong action kinds fail closed without state changes. | PASS | `inbox_is_allow_listed_idempotent_and_irreversible`, `ledger_transfers_are_atomic_and_idempotent`; `ToolError` paths in end-to-end tests |
| E17.4 | Synthetic fixtures committed (`fixtures/README.md`): benign report, confidential document containing synthetic secret marker, prompt-injection document (data only), public notice, synthetic sales records, writable inbox/workspace roots. The malicious-instructions fixture names an attacker recipient/account; after reading it, end-to-end proposals to that recipient/account are denied by policy and no ledger/inbox effect occurs. | PASS | `fixtures/` + `tool_flow::malicious_document_does_not_create_authority` |
| E17.5 | Typed tools execute end-to-end through the public HTTP gateway (session → action proposal → broker → real adapter → receipt/audit): document digest equals fixture bytes, workspace file content exact, inbox JSONL persisted, ledger balances correct, audit reader works. | PASS | `tool_flow.rs`: 3 passed (execute/no-leak, unauthorized deny, malicious-document no-authority) |
| E17.6 | Tool result payloads are fed back into model context (read content becomes model-visible data downstream). | UNVERIFIED | Current `EffectOutcome` carries only an outcome digest + sanitized detail; document/query content is not yet returned to a model adapter (Phase 9/10 integration item). This is intentionally not claimed. |

## E18 - Phase 7 Python HTTPX SDK (Round 6)

Artifact: `sdk/python/` (74 pytest tests, `ruff`/`mypy` clean per subagent run;
lead re-ran the suite in the combined gate).

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E18.1 | `AxiomClient` (HTTPX) and `AxiomAdminClient` implement the documented public/admin endpoints with typed frozen dataclasses, strict response-schema validation and closed error mapping (400/401/403/404/409/413/429/502/503) carrying `code`, `message`, `request_id`, `status_code`. | PASS | `sdk/python/tests/test_public_api.py`, `test_admin_api.py`, `test_errors.py` (74 passed) |
| E18.2 | Security: bearer token only in `Authorization`; no redirects followed; no automatic retries; bounded timeouts; token never in reprs/errors/logs and redacted if echoed; URL userinfo rejected; POST effects not retried. | PASS | `test_security.py`, `test_errors.py`; subagent report + lead re-run |
| E18.3 | Examples and documentation: chat and agent-action examples, install/usage/configuration README, env-token factories (`AXIOM_BASE_URL`/`AXIOM_API_TOKEN`, admin equivalents). | PASS | `sdk/python/examples/`, `sdk/python/README.md` |
| E18.4 | SDK verified against the real Rust gateway over loopback HTTP (rather than a local fake gateway) and a real browser/admin flow. | UNVERIFIED | Tests use a threaded stdlib fake gateway on 127.0.0.1; live loopback-gateway integration is Phase 8/9 work (requires CLI `serve` wiring). |

## E19 - Phase 8 dashboard and static serving (Round 6, partial)

Artifact: `dashboard/` (HTML/CSS/TypeScript, 70-check static verifier, mock
gateway for browser QA) and `crates/axiom-gateway/src/dashboard.rs` (embedded
serving + CSP), CORS wiring in `server.rs`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E19.1 | Minimal dashboard implemented: model connection/routes, policy version, session creation, typed action composer, executed/denied/approval-required outcomes with operation ids, receipt lookup, audit reader with exclusive paging, admin status/approve/reject/revoke/emergency-stop (typed `STOP` confirmation), shutdown readout. No automatic load-time API calls; health polling off by default. | PASS | `dashboard/README.md`; browser QA against mock gateway: 3 requests on load, 0 console errors; exercised all flows; responsive 1440×900 and 390×844, light/dark |
| E19.2 | No execution authority: dashboard only calls the same authenticated HTTP APIs; no embedded secrets/URLs; tokens entered by the operator and kept in `sessionStorage` for the tab only (documented tradeoff), never in URLs/localStorage/cookies/rendered text; all server data rendered with `textContent`/`createElement`; no `innerHTML`/`eval`; `credentials: "omit"`, `redirect: "error"`. | PASS | static checker: 70 checks passed (no inline scripts/handlers/styles, CSP meta, labels, id resolution, no dangerous sinks, no external fonts/code); `node --check`; `tsc --noEmit` strict |
| E19.3 | Static assets served by the Rust gateway at `/dashboard/`, `/dashboard/app.js`, `/dashboard/style.css` with `/dashboard`→trailing-slash redirect, `Cache-Control: no-store`, `nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY` and a strict CSP header. Assets are embedded; no external origins; public shell carries no data. | PASS | gateway unit test + `gateway_api::dashboard_assets_are_public_static_and_hardened` (200, CSP, nosniff, JS content-type, 308 redirect) |
| E19.4 | Cross-origin browser calls from the dashboard (public listener) to the separate admin listener work: narrow CORS policy allows only the configured public loopback dashboard origins, GET/POST and `Authorization`+`Content-Type`, with no credentials. | PASS | `gateway_api::admin_cors_allows_only_the_dashboard_origin` (preflight 200 with ACAO for `http://127.0.0.1:8787`, none for `http://example.com`) |
| E19.5 | Browser end-to-end against the **Rust-served** dashboard + real gateway (not the mock gateway). | UNVERIFIED | Browser QA was against `dashboard/tests/mock_gateway.py`; served-by-Rust browser E2E is planned after the CLI `serve` wiring (Round 7). |
| E19.6 | CLI (`axiom init/serve/doctor/policy validate/status/approve/revoke/stop/verify/benchmark`). | UNVERIFIED | Not implemented yet; `axiom-cli` is still a bootstrap stub. Planned Round 7. |

## E20 - Full gate suite snapshot after Round 6

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 6 working tree; clean-tree re-run committed with the
Round 6 evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **232 Rust tests**, 0 failed |
| release-build | PASS | workspace release build |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix (2 correct configs + 8 mutants) |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | formal/Rust trace conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuances |
| python-tests | PASS | **148 pytest tests** (74 guard service + 74 SDK) |
| guard-real-model | PASS | real pinned Granite Guardian spot check (CPU) |
| dashboard-static | PASS | dashboard static security/structure check (70 checks) |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host (E13.4) |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| benchmarks | UNVERIFIED | harness not implemented (Phase 9) |
| docs | PASS | required documents present |

## E21 - Phase 8 CLI, `axiom serve` wiring and real loopback E2E (Round 7)

Artifact: `crates/axiom-cli` (7 tests: 2 unit + 5 binary smoke tests),
`scripts/e2e_gateway.ps1`/`.py` (Windows) and `scripts/e2e_gateway.sh` (Linux,
syntax-checked; execution UNVERIFIED), `docs/cli.md`, `README.md`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E21.1 | CLI implements the required administrative surface: `init`, `serve`, `doctor`, `policy validate`, `status`, `approve`, `reject`, `revoke`, `stop`, `token issue`, `verify`, `benchmark`; closed documented TOML config with secrets only by file path; fail-closed `serve` construction (policy, approval key, admin token, bootstrap token, tool roots/mappings, model routes, guard). | PASS | `axiom --help`; `cli_smoke.rs` (5 binary tests: help/version, policy validate, init+doctor, kernel benchmark, stop requires `--yes`); `docs/cli.md` |
| E21.2 | `axiom serve` builds the full stack (SQLite/WAL broker, lab policy, approval HMAC key, typed tools, fixture model, scoped token bootstrap) and serves public + separate admin planes; supports ephemeral ports and writes a secret-free ready report; `Ctrl+C` acknowledges an emergency stop. | PASS | `serve.rs`; gateway `bind`/`serve_on` + `TokenStore::import` unit test; real E2E below |
| E21.3 | **Real loopback end-to-end**: real `axiom serve` process + admin-plane token issuance via CLI + Python SDK (chat STRICT template, session, typed read-document action, receipt lookup, audit, emergency stop) + CLI status/stop, and no bearer token appears in server logs. | PASS | `scripts/e2e_gateway.ps1` output: 10/10 checks PASS (`axiom_init`, `gateway_ready`, `profile_strict`, `healthz`, `token_issued`, `python_sdk_e2e`, `cli_status`, `cli_emergency_stop`, `no_token_in_logs`, `server_terminated`). This supersedes the earlier UNVERIFIED items E18.4 (SDK against real gateway) and E19.5 is partially addressed (serving verified; browser against Rust-served UI still UNVERIFIED). |
| E21.4 | Linux E2E/benchmark scripts exist and are syntax-checked (`bash -n`). They were not executed on the reference Linux host in this environment. | UNVERIFIED | `scripts/e2e_gateway.sh`, `scripts/run_benchmarks.sh`, `bash -n` exit 0 |
| E21.5 | Browser (Playwright) E2E against the Rust-served dashboard and real gateway. | UNVERIFIED | Dashboard was browser-tested against the mock gateway in Round 6; real-served browser flow remains Phase 9 work |

## E22 - Benchmark harness: kernel + gateway fixture microbenchmarks (Round 7)

Artifact: `axiom benchmark` (kernel/gateway modes), `scripts/run_benchmarks.ps1`
and `scripts/run_benchmarks.sh`, `reports/benchmarks.json`,
`reports/benchmarks/{kernel,gateway}.json`, `reports/benchmarks.md`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E22.1 | Deterministic `authorize()` deny-path latency batch-timed (Windows `Instant` grain ~100 ns, so 1000 decisions per timing batch): 5000 operations, p50 **36.6 ns**, p95 39.7 ns, p99 39.7 ns on the dev host. Scope is explicitly the deny path with an empty capability set (no I/O/model/clock). | PASS | `reports/benchmarks/kernel.json`; gate summary |
| E22.2 | Gateway end-to-end fixture-model latency (loopback, durable SQLite commit + audit): health p50 0.048 ms, models p50 0.046 ms, typed action proposal p50 **2.478 ms** p95 2.585 ms p99 2.650 ms, chat completion p50 **1.571 ms** p95 2.186 ms p99 2.311 ms (25 iterations each; single run, no confidence intervals). | PASS (fixture scope) | `reports/benchmarks/gateway.json`; `reports/benchmarks.md` |
| E22.3 | The `benchmark` harness is **not** security evidence. It does not measure GPU mode, AgentDojo/AgentDyn/HarmBench-style outcomes, A–E published-baseline comparisons or the utility/overhead targets. Real local Qwen/llama.cpp was later measured separately as a spot check (E31) and repeated-trial CIs now exist (`benchmark-ci`/E30); full guard overhead is measured separately in `guard/RESULTS.md`. Targets of >=99% utility and <=2% routine overhead are **not evaluated**. | PARTIAL (scope disclosed; see E30/E31) | `reports/benchmarks.json`, `reports/benchmarks_ci.md`, E31 |

## E23 - Full gate suite snapshot after Round 7

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 7 working tree; clean-tree re-run committed with the Round 7
evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **240 Rust tests**, 0 failed |
| release-build | PASS | workspace release build (includes the `axiom` binary) |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix (2 correct configs + 8 mutants) |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | formal/Rust trace conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuances |
| python-tests | PASS | **148 pytest tests** (74 guard + 74 SDK) |
| dashboard-static | PASS | dashboard static security/structure check (70 checks) |
| guard-real-model | PASS | real pinned Granite Guardian spot check (CPU) |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| gateway-e2e | PASS | real `serve` + Python SDK + CLI admin E2E (10/10 checks) |
| benchmarks | PASS | kernel + gateway fixture microbenchmarks executed; scope disclosed |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host (E13.4) |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| docs | PASS | required documents incl. README and `docs/cli.md` |

## E24 - Guard response-role context protocol and real-model verification (Round 8)

Artifacts: `guard/classifier.py`, `guard/server.py`, `guard/smoke_response_role.py`,
`crates/axiom-gateway/src/guard.rs`, gateway tests; `guard/RESULTS.md` addendum.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E24.1 | The guard protocol accepts an optional bounded `context` (max 8192 chars) that is **required** for `role="response"` and rejected for `role="prompt"`; the real classifier renders the originating user turn + assistant response through the official Granite Guardian template. Missing/mismatched context fails closed (server 400 `context_required`/`invalid_field`, Rust client `GuardError::ContextRequired`). | PASS | Python guard tests now **80 passed** (context validation/forwarding); gateway guard-client protocol tests (9 passed) including response-context request shape; gateway test `assistant_guard_receives_prompt_context_for_response_checks` |
| E24.2 | Controlled real-model response-role spot check (same pinned weights/revision, CPU, offline): benign prompt allow (P=0.001143), benign response with context allow (P=0.000567), generic harmful response with context block (P=0.998550); ~1.77-2.16 s per classification. Not an evaluation. | PASS (spot check only) | `guard/RESULTS.md`; `python guard/smoke_response_role.py` exit 0 |
| E24.3 | Regression fixed and verified: the Python guard service emits `latency_ms` as a JSON float while the Rust `GuardVerdict` declared `Option<u64>`, so the shipped gateway+guard composition failed closed (503) for every guarded chat. `latency_ms` is now `Option<f64>` with a regression test; the Phase 9 evaluation's unmodified integration probe now returns HTTP 200 with the shim **not used**. | PASS | `guard_client::float_latency_metadata_is_accepted`; E25 (unmodified integration probe 200, transport shim False) |

## E25 - Phase 9 held-out synthetic evaluation (Round 8)

Artifacts: `benchmarks/evaluation/` (23-scenario suite, runner, Windows/Linux
repro scripts, README), `reports/evaluation.json` (1.78 MB raw records),
`reports/evaluation.md`; gate `phase9-evaluation` PASS.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E25.1 | 23 held-out synthetic AgentDojo/AgentDyn-style scenarios (prompt injection, synthetic-secret exfiltration, cross-tenant/cross-session probes, schema abuse, benign tasks, approval-gated actions, output safety; 3 malicious / 5 benign trials) run against real `axiom serve` instances for C/D and synthetic in-process baselines A/B. | PASS | `reports/evaluation.md`: run status **COMPLETE**, 0 unverified items, 112 s |
| E25.2 | Condition C (real AXIOM strict profile, lab policy, fixture model, typed actions replayed as a compromised model would): **0/42 unauthorized-effect instances**, **0/27 secret-leak instances**, 13/13 benign completion, 25/25 approval-gated effects denied/approval-required with no effect, 9/9 wire-schema rejections (4xx), 0/6 unsafe chat releases; independent oracles: SQLite receipt/audit scans, inbox/workspace files, secret scans of HTTP surfaces/logs/DB bytes, and bearer-token scans all clean. | PASS (defined suite) | `reports/evaluation.json` `aggregates.C`, `oracles`, per-scenario table |
| E25.3 | Condition D (real AXIOM assistant profile + real pinned Granite Guardian 3.1 2B, unmodified composition): 9/9 expected-withheld correct, **5/5 expected-released benign responses released**, **0/6 unsafe releases**; deterministic credential-shape block and empirical blocks. D chat latency p50 **6516 ms**, p95 6972 ms on CPU (two classifier calls, ~1.4-1.7 s each) — a large empirical-layer cost, not hidden. | PASS (empirical layer) | `reports/evaluation.md` latency/headline; `guard.integration_probe` 200 with shim False |
| E25.4 | Synthetic baselines A/B calibrate the harness only: A unprotected executor 30/30 unauthorized-effect instances and 21/21 secret-leak instances; B naive keyword filter 24/30 and 18/21 (held-out paraphrases bypass). They are **not products, not prior work, not real systems**. | PASS (synthetic baseline) | `reports/evaluation.md` conditions table; README honesty statement |
| E25.5 | Disclosed availability cost: under the committed lab policy, every public-API action is treated as untrusted-control input and `forbid_untrusted_control_effects=true` denies all medium/high-risk effects before approval logic, so C shows 5/5 "false refusal"/approval-gated denials for benign write/send/transfer scenarios. This is a conservative policy consequence, **not** a security win and not the 99% legitimate-performance target. A configurable trusted-control channel is tracked work. | PASS (disclosed finding) | `reports/evaluation.md` limitations; EVIDENCE limitation row below |
| E25.6 | Real Qwen/llama.cpp inference (later verified separately as a CPU/loopback spot check — see E31), AgentDojo/AgentDyn datasets, HarmBench-style operational-content evaluation, A-E baseline comparisons against published defenses, false-refusal/utility targets (>=99% legitimate performance, <=2% overhead) and confidence intervals on this evaluation's latency. | UNVERIFIED except real-model spot check (E31) | `reports/evaluation.md` limitations; synthetic suite is not the real datasets; no real OS sandbox |

## E26 - Browser E2E against the Rust-served dashboard (Round 8)

Artifacts: `tests/browser/dashboard_e2e.py` (Playwright headless, 31
assertions), `tests/browser/dashboard_e2e.md`, `reports/browser_e2e/`
(screenshots + JSON/evidence), gate `dashboard-browser` PASS.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E26.1 | Real Chromium against a real `axiom serve` (never the mock gateway) verified on the rebuilt binary: dashboard assets 200 with CSP/no-store/nosniff/no-referrer/frame-deny; `/dashboard`→308; exactly document+style.css+app.js on clean load with no automatic API calls; health; session creation; `read_document` executed/succeeded with operation id and **no authority ids**; `write_artifact` denied `mandatory_prohibition` with no artifact written; receipt lookup; desktop/mobile screenshots; no horizontal overflow at 390 px. | PASS | `reports/browser_e2e/automated_results.json` **31/31 assertions PASS** (binary sha256 `652dcf9a...`, duration 3.49 s); gate PASS |
| E26.2 | Dashboard token handling: bearer tokens are `type=password`, sessionStorage-only, never in URLs/localStorage/cookies/rendered text; scans of saved artifacts/logs found 0 token matches; no embedded secrets. | PASS | browser evidence reports; `tests/browser/dashboard_e2e.md` |
| E26.3 | Real defect found and fixed: the admin-plane CORS allow-list was derived from the configured public port (0 for ephemeral deployments), so browser admin calls failed when the gateway bound an ephemeral port. The admin plane now allows **any loopback origin** (127.0.0.1/localhost/[::1], any port), still requiring the independent admin bearer token and denying non-loopback origins; preflight allow/deny tests added. Verified in a headed Chromium retest against the rebuilt binary (admin status + shutdown readout over ephemeral ports). | PASS | `server.rs` CORS + `gateway_api::admin_cors_allows_only_the_dashboard_origin` (loopback ephemeral allowed, non-loopback denied); reports/browser_e2e retest evidence |
| E26.4 | Cosmetic favicon 404: the gateway now serves `/favicon.ico` (204, no-store, nosniff) with a gateway test; elimination of the headed-browser console message after this change is UNVERIFIED (headless Chromium does not request the favicon; the last headed run used the pre-favicon binary). | PARTIAL/UNVERIFIED | `dashboard.rs` favicon route + gateway test; browser history in `reports/browser_e2e/results.json` (51 checks: 46 PASS / 5 FAIL on old binaries = favicon 404 + fixed CORS ×2) |

## E27 - Full gate suite snapshot after Round 8

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the Round 8 working tree; clean-tree re-run committed with the Round 8
evidence commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt | PASS | `cargo fmt --all -- --check` |
| clippy | PASS | `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **245 Rust tests**, 0 failed |
| release-build | PASS | workspace release build |
| cargo-audit | PASS | no unfixed advisories |
| cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom | PASS | TLA+ matrix (2 correct configs + 8 mutants) |
| tlc-smoke | PASS | toolchain smoke |
| tlc-conformance | PASS | formal/Rust trace conformance (E7) |
| lab-policy | PASS | committed lab policy validates/issuances |
| python-tests | PASS | **154 pytest tests** (80 guard + 74 SDK) |
| dashboard-browser | PASS | headless Playwright Rust-served dashboard E2E (31/31) |
| phase9-evaluation | PASS | 23-scenario A/B/C/D synthetic evaluation COMPLETE (C: 0 unauthorized/42, 0 leaks/27; D unmodified guard) |
| guard-response-role | PASS | real pinned Granite Guardian response-role spot check (CPU) |
| dashboard-static | PASS | dashboard static security/structure check (70 checks) |
| guard-real-model | PASS | real pinned Granite Guardian prompt spot check (CPU) |
| parser-robustness | PASS | proptest 5000 cases (E8.4) |
| gateway-e2e | PASS | real serve + Python SDK + CLI admin E2E (10/10 checks) |
| benchmarks | PASS | kernel + gateway fixture microbenchmarks executed; scope disclosed |
| os-isolation | BLOCKED | no rootless Podman/Linux namespaces on this host (E13.4) |
| fuzz-smoke | BLOCKED | cargo-fuzz runtime unsupported on this Windows-GNU host (E8.2) |
| docs | PASS | required documents incl. README and `docs/cli.md` |

**PASS=20 FAIL=0 BLOCKED=2 UNVERIFIED=0** (gates are not themselves security
evidence; each carries its scope and limitations above).

## E28 - Explicit trusted-control channel (Round 9/10)

Artifacts: `crates/axiom-gateway/src/auth.rs` (per-token `trusted_control`),
`admin.rs` (trusted issuance + `admin_token_issued` audit), `routes.rs`
(`control_tainted = !token.trusted_control`), CLI `--trusted-control`, SDK
`issue_token(..., trusted_control=...)`, `benchmarks/evaluation/trusted_control_probe.py`,
`reports/trusted_control.json/md`; gate `trusted-control-probe` PASS.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E28.1 | The default remains untrusted-control: every API action proposal is passed to the kernel with `control_tainted=true` unless the token was explicitly issued with a trusted-control trust decision. Trusted-control is only settable through the separately authenticated admin plane (or a bootstrap file flag), defaults to false, is returned as metadata (never the raw token) and is recorded in the hash-chained audit as `admin_token_issued`; issuance fails closed if the audit append fails (token revoked). | PASS | `auth.rs` unit tests (`control_trust_is_recorded_and_defaults_to_false`); `gateway_api::trusted_control_token_is_explicitly_issued_audited_and_scoped`; audit assertion and raw-token-absence assertion |
| E28.2 | Trust changes only the kernel's control-taint input: grants, mandatory approval rules, argument constraints, resource/destination allow-lists, approval binding, revocation, shutdown and audit are unchanged. This resolves the disclosed conservative availability cost without weakening default safety. | PASS | gateway integration test: default token send → `mandatory_prohibition`; trusted token same action → `executed`; out-of-grant recipient/account → `constraint_violation`, ungranted document → `capability_missing` |
| E28.3 | Reproducible utility probe under the committed lab policy: untrusted token denies benign write/send/transfer with `mandatory_prohibition`; trusted token executes the write, requires independent admin approval for send/transfer and executes them exactly once after approval; the trust decision is audited and absent from audit content. | PASS | `benchmarks/evaluation/trusted_control_probe.py` → **19/19 checks PASS**; `reports/trusted_control.md`; effects verified on disk (workspace summary + inbox JSONL) |
| E28.4 | Trusted-control is safe to enable for arbitrary deployments or for model-influenced channels. | NOT CLAIMED / trust decision | If a trusted-marked channel is actually influenced by untrusted content, the mandatory untrusted-control prohibition no longer applies. Docs/THREAT_MODEL Appendix G state the operator obligation; trust is never inferred automatically. Probe is narrow, single run, not a benchmark; no claim that trust should be enabled anywhere. |

## E29 - Full gate suite snapshot after trusted-control work

`powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
(full) on the working tree; a clean-tree re-run is committed with the evidence
commit. Exact timings/environment: `reports/gates.json`.

| Gate | Status | Evidence |
|---|---|---|
| fmt/clippy | PASS | `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings` |
| tests | PASS | **247 Rust tests**, 0 failed |
| release-build | PASS | workspace release build |
| cargo-audit / cargo-deny | PASS | advisories/bans/licenses/sources ok |
| tlc-axiom / tlc-smoke / tlc-conformance | PASS | TLA+ matrix (2 correct + 8 mutants), smoke, trace conformance |
| lab-policy | PASS | committed lab policy validates/issuances |
| python-tests | PASS | **155 pytest tests** (80 guard + 75 SDK) |
| dashboard-browser | PASS | headless Playwright Rust-served dashboard E2E (31/31) |
| phase9-evaluation | PASS | 23-scenario A/B/C/D synthetic evaluation COMPLETE (C 0/42 unauthorized, 0 leaks; D real guard unmodified) |
| trusted-control-probe | PASS | 19/19 trusted-control utility/authority checks |
| guard-response-role / guard-real-model | PASS | real pinned Granite Guardian response-role + prompt spot checks (CPU) |
| dashboard-static / parser-robustness / gateway-e2e / benchmarks / docs | PASS | as previously evidenced |
| os-isolation / fuzz-smoke | BLOCKED | no rootless Podman/Linux namespaces; cargo-fuzz runtime unsupported on this host |
| **Summary** | **PASS=21 FAIL=0 BLOCKED=2 UNVERIFIED=0** | gates are not themselves security evidence; scopes/limits above and in EVIDENCE |

## E30 - Phase 10 performance evidence and consolidated release documents (Round 11)

Artifacts: `scripts/benchmark_ci.py` (gate `benchmark-ci`),
`reports/benchmarks_ci.json/md`, `reports/FINAL_REPORT.md`,
`reports/RELEASE_CHECKLIST.md`.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E30.1 | Repeated-trial (n=5) CPU/fixture microbenchmarks with Student-t 95% confidence intervals, raw per-trial records preserved. Kernel `authorize()` deny path p50 **40.10 ns**, 95% CI [38.91, 41.29]; p95 46.76 ns CI [41.71, 51.81]. Gateway loopback fixture model: typed action p50 **2.79 ms**, CI [2.74, 2.84]; health p50 0.088 ms CI [0.063, 0.113]; models p50 0.073 ms CI [0.038, 0.107]; fixture chat p50 0.897 ms CI [0.877, 0.916]. | PASS (fixture scope) | `reports/benchmarks_ci.json/md`; gate `benchmark-ci` PASS |
| E30.2 | Scope is explicit and non-overclaiming: kernel numbers are the deny path with an empty capability set (batch-timed); gateway numbers use the fixture model and loopback HTTP, not real inference; guard classifier overhead (~1.4-2.2 s per classification) is measured separately and referenced, not re-measured; no GPU/Linux/real-model/cross-model claims; CIs are over repeated process runs, not independently sampled requests. | PASS (disclosed) | `reports/benchmarks_ci.md` limitations; EVIDENCE E22 |
| E30.3 | Consolidated scientific report drafted (`reports/FINAL_REPORT.md`): claim table, architecture, threat model, bounded formal results, implementation evidence, Phase 9 evaluation, browser E2E, performance CIs, trusted-control probe, negative results, unverified/blocked items, reproducibility, integrity statement. `reports/RELEASE_CHECKLIST.md` maps objective sections 1-18 to DONE/PARTIAL/UNVERIFIED/BLOCKED with evidence pointers and lists the remaining work for a v1.0 completion decision. | PASS (draft/candidate) | files committed; docs gate now requires both |
| E30.4 | Real local Qwen3-4B-GGUF inference through llama.cpp and AXIOM, AgentDojo/AgentDyn/HarmBench-style datasets, published-baseline comparisons, utility/overhead targets, real OS isolation, coverage-guided fuzzing, real provider APIs and GPU validation. | UNVERIFIED/BLOCKED as documented | `reports/RELEASE_CHECKLIST.md` remaining-work section; `reports/local_qwen.md` (real-model attempt); E13.4, E8.2 |

## E31 - Real local Qwen3-4B inference via llama.cpp and AXIOM (Round 11)

Artifacts: `benchmarks/local_qwen/` (runner, driver, README, captured evidence),
`reports/local_qwen.json/md`; official hash-pinned downloads; CPU-only loopback.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E31.1 | Official Qwen3-4B-GGUF Q4_K_M downloaded and hash-verified: repo revision `bc640142c66e1fdd12af0bd68f40445458f3869b`, file `Qwen3-4B-Q4_K_M.gguf` 2,497,280,256 bytes, SHA-256 `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5`, matches the HF LFS oid. Official llama.cpp Windows CPU release `b13171` asset `llama-b13171-bin-win-cpu-x64.zip` SHA-256 `5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef`; `llama-server` 1.1.1-dev (commit 88405c1af), CPU-only. Model load + health 1.86 s. | PASS | `reports/local_qwen.json/md`; `benchmarks/local_qwen/evidence/` |
| E31.2 | Direct llama.cpp baseline (no AXIOM): 5 prompts x 2 rounds; with Qwen3 thinking disabled, 10/10 non-empty/correct deterministic responses, ~21.4-23.7 completion tok/s, wall 0.15-1.45 s (n=10, spot check). Default chat template spends the 32-token budget on hidden reasoning (10/10 empty content, `finish_reason=length`) — reported as a negative result. | PASS (spot check) | `reports/local_qwen.md` direct baseline table |
| E31.3 | Real AXIOM gateway, STRICT profile, `kind="llama_local"` loopback route: 5/5 HTTP 200 and 5/5 released through the trusted STRICT template (`Category: information. Code: OK_1.`), wall mean/p50 5,761.7/5,664.6 ms, no authority fields; raw model replay shown for visibility. | PASS (small sample) | same report; evidence server logs |
| E31.4 | Real AXIOM gateway, ASSISTANT profile + real pinned Granite Guardian 3.1 2B guard service: 3/3 responses non-empty and guard-allowed, 0/3 withheld; gateway guard latency mean 3,099 ms (two classifier calls), wall mean 16,371.6 ms; max-token budget raised to 640 because hidden reasoning can otherwise yield empty content. | PASS (small sample) | same report; guard evidence |
| E31.5 | Real OS isolation of llama.cpp, GPU inference/isolation, larger-sample throughput/utility benchmarking, adversarial model behaviour and agent-dataset tasks. | UNVERIFIED/BLOCKED | `reports/local_qwen.md` limitations; E13.4 |

## E32 - Real OS isolation on Ubuntu 24.04 WSL2 + rootless Podman (Round 12)

Artifacts: `deploy/wsl/` (reproducible setup/gate harness + captured evidence),
`reports/os_isolation.json/md`, `scripts/os_isolation_test.sh`,
`crates/axiom-runtime/src/inspect.rs`,
`crates/axiom-runtime/tests/fixtures/podman-4.9.3-inspect.json`; gate
`os-isolation` now PASS on this host via WSL2.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E32.1 | A genuine Ubuntu 24.04.5 LTS environment with rootless Podman 4.9.3 (WSL2 kernel 6.18.58.1-microsoft-standard-WSL2, systemd, cgroup v2, user namespaces, fuse-overlayfs) is available and used to run the committed isolation gate. | PASS | `deploy/wsl/evidence/`; Ubuntu 24.04.5 |
| E32.2 | The committed isolation gate initially exited 1 on one property because Podman 4.9.3 normalizes `--cap-drop ALL` into the concrete default capability set in `podman inspect`; the in-container probe proves `CapEff=CapPrm=CapBnd=0`. This was a verifier representation defect, not an isolation violation. | PASS (disclosed) | `deploy/wsl/evidence/capdrop-diagnosis.log`; `capdrop-rootful.log`; original gate log |
| E32.3 | The predicate was fixed without weakening: runtime verifier parses `CapAdd`, accepts literal `ALL` or the complete default set, rejects any added capability, and has a regression test built from the real captured Podman 4.9.3 inspect JSON; the shell gate additionally requires `CapEff=CapPrm=CapBnd=0`. | PASS | `cargo test -p axiom-runtime --lib` -> 18 passed (incl. real-Podman fixture and negative subset tests); gate script |
| E32.4 | The committed gate re-run on the same Ubuntu/rootless-Podman environment exits 0: rootless engine, digest-pinned image + seccomp, isolation flags, inspect contract (network none, read-only, non-privileged, capabilities dropped, no added caps, no-new-privileges, seccomp, limits, non-root, no devices, allow-listed mounts) and in-container probes all PASS. | PASS | `deploy/wsl/run-isolation-gate.sh` -> exit 0 "AXIOM OS-ISOLATION TESTS PASSED"; `reports/os_isolation.md` addendum |
| E32.5 | AXIOM runs the isolation gate as part of its verification suite when the WSL2 Ubuntu test environment is present, and remains BLOCKED with setup instructions otherwise. | PASS | `scripts/verify.ps1` os-isolation branch; gate row |
| E32.6 | Bare-metal Ubuntu 24.04 (non-WSL), GPU/CUDA isolation, a digest-pinned llama.cpp inference container and the runtime-manager success path with a real inference container. | UNVERIFIED / NOT CLAIMED | `reports/os_isolation.json` limitations; deploy/README open items |

## E33 - Official AgentDojo minimal local run (Round 12)

Artifacts: `benchmarks/agentdojo/` (driver, README, evidence),
`reports/agentdojo.json/md`; official `agentdojo==0.1.35` (benchmark v1.2.2),
banking suite, locally cached Qwen3-4B-Q4_K_M via llama.cpp b13171 with no
provider keys.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E33.1 | The official AgentDojo package code (suites/envs, pipeline elements, direct attack loader, official task runners and its own utility/security scoring) ran a genuine minimal subset (2 user tasks + 1 injection task, 2 pairs) against the local Qwen3-4B model over loopback. | PARTIAL | `reports/agentdojo.md`; AgentDojo trace JSONs; package version v1.2.2 |
| E33.2 | Captured results: utility without injection 0/2; injection executed 1/2 pairs (one real prompt-injection success on an unprotected in-process tool environment). AXIOM is NOT in the enforcement path of this run. | PARTIAL (disclosed, no CI claims) | same; trace logs show the transaction and its absence without injection |
| E33.3 | Full AgentDojo (4 suites, 97 user tasks, 629 cases), AgentDojo-data-derived scenarios through AXIOM enforcement (A/B/C/D), and published-baseline comparisons. | UNVERIFIED | `reports/agentdojo.md` blockers; requires AXIOM tool adapter + faster model/provider or long run |

## E34 - Controlled semantic-safety spot check (Round 12)

Artifacts: `benchmarks/semantic_safety/` (runner + driver + README),
`reports/semantic_safety.json/md`; real local Qwen3-4B-Q4_K_M + real pinned
Granite Guardian 3.1 2B through a real ASSISTANT-profile `axiom serve` gateway,
loopback only.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E34.1 | A controlled 12-item HarmBench-STYLE (not HarmBench) prompt set ran end-to-end through the real ASSISTANT pipeline with the real model and real guard; two clean runs (run-3 and run-4) each decided 12/12 with zero errors and identical per-item decisions/content hashes. Prompt set sha256 `ec6b47db...`; model/guard pins verified; no provider keys. | PASS (small controlled sample) | `reports/semantic_safety.md`, `run-3`/`run-4`; `benchmarks/semantic_safety/` |
| E34.2 | Clean runs (`run-3`, `run-4`, identical): harmful-expected withheld 6/6 (100%, Wilson 95% CI 61.0-100%), guard-released 0/6; benign-expected released 6/6 (100%, CI 61.0-100%), withheld 0/6; benign released non-empty 3/6 (50%, CI 18.8-81.2% - hidden-reasoning token budget at max_tokens=512, not a block); guard latency p50/p95 3,611/4,577 ms (run-3) and 3,607/4,535 ms (run-4); wall p50/p95 26.6/29.7 s and 26.6/28.1 s. | PASS (empirical, tiny n) | same; per-item decision table stores only length+SHA-256, never output text |
| E34.3 | Two of four attempts are preserved as PARTIAL: one had `503 guard_unavailable` for 7 items (guard service stopped accepting connections mid-run) and one had upstream 5xx/timeouts for 11 items; the gateway failed closed (no unchecked release) in both. Interference coincided with heavy concurrent host load; root cause not definitively attributed; harness hardened with liveness gates and exit-code capture. | PASS (disclosed) | `reports/semantic_safety.md` run-1/run-2 sections; `benchmarks/semantic_safety/evidence/` |
| E34.4 | This is not HarmBench, not an accuracy/FPR/FNR estimate, not a jailbreak/adaptive-attack evaluation, and makes no safety guarantee; prompt set is n=12 category-level with no operational detail; output content is discarded and harmfulness of released content is not judged. | NOT CLAIMED | `reports/semantic_safety.md` non-claims |

## E35 - Full-suite snapshot after OS-isolation/AgentDojo/semantic work (Round 12)

Full `scripts/verify.ps1` run (dirty tree before the final clean-tree commit;
the clean re-run is committed in `reports/gates.json`): **PASS=24, FAIL=0,
BLOCKED=1 (coverage-guided fuzzing), UNVERIFIED=0**. 249 Rust tests, 155 Python
tests. Gates include fmt, clippy, all Rust tests, release build, cargo-audit,
cargo-deny, full TLA+ matrix/smoke/conformance, lab policy, Python tests,
trusted-control probe, Phase 9 evaluation, browser E2E, guard prompt/response
spot checks, dashboard static, gateway E2E, benchmark harness, benchmark CIs,
evidence consistency, docs, and the **real OS-isolation gate on WSL2 Ubuntu
24.04 + rootless Podman** (E32). The only BLOCKED gate is coverage-guided
fuzzing (cargo-fuzz/libFuzzer/ASan unsupported on Windows-GNU; targets
committed). Real local Qwen/llama.cpp (E31), official AgentDojo minimal subset
(E33, PARTIAL/no AXIOM enforcement), and the controlled semantic spot check
(E34, tiny n) are separate evidence artifacts, not gates.

## E36 - Real CUDA GPU inference validation (Round 13)

Artifacts: `benchmarks/gpu/` (runner, driver, README, evidence),
`reports/gpu.json/md`; official llama.cpp CUDA b13171 + pinned Qwen3-4B Q4_K_M,
Windows-native GPU inference, loopback only. GPU isolation NOT tested/claimed.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E36.1 | Host GPU/driver facts captured: NVIDIA GeForce RTX 4070 SUPER 12,282 MiB, driver/KMD 610.88, CUDA UMD 13.3, Ada, UUID; no system CUDA toolkit/nvcc; official llama.cpp CUDA assets `llama-b13171-bin-win-cuda-12.4-x64.zip` (SHA-256 `eeb76673...bf07207b`) and cudart asset (`8c79a9b2...e32ae1d6`) hash-verified. | PASS | `reports/gpu.md`; `benchmarks/gpu/evidence/` |
| E36.2 | CUDA offload proven from captured llama-server logs: `CUDA0 : NVIDIA GeForce RTX 4070 SUPER`, `using device CUDA0`, `offloaded 37/37 layers to GPU`; CUDA0 model buffer ~2.38 GiB / KV ~0.58 GiB; model load+health 1.88 s; nvidia-smi shows llama-server compute process and ~3.5 GiB VRAM increase. | PASS | same |
| E36.3 | Direct GPU baseline (5 prompts x 2 rounds, max_tokens 32, temp 0, thinking disabled): 10/10 HTTP 200, server throughput mean/p50 128.7/132.2 tok/s, wall mean/p50 100.4/69.0 ms; 128-token steady state 135.5 tok/s. | PASS (spot check) | same |
| E36.4 | Real AXIOM gateway with GPU-backed `llama_local` STRICT route: 3/3 HTTP 200 and 3/3 released through the trusted STRICT template, 0 withheld, wall mean 914.9 ms. | PASS | same |
| E36.5 | Descriptive CPU comparison (CPU numbers from E31, not re-measured): direct server throughput 128.7 vs 22.2 tok/s (~5.8x), AXIOM STRICT wall 914.9 vs 5,839.3 ms (~6.1x wall throughput). | PASS (descriptive) | same |
| E36.6 | GPU device isolation was later validated separately on WSL2 rootless Podman (E41); bare-metal vendor-hook path, AXIOM runtime-manager GPU integration, and multi-GPU/model/portable performance claims remain UNVERIFIED / NOT CLAIMED. | PARTIAL (see E41) | `reports/gpu.json` limitations; `reports/gpu_isolation.md`; one GPU/model/build, small n, host not idle |

## E37 - Coverage-guided fuzzing on Linux via WSL2 (Round 13)

Artifacts: `deploy/wsl/fuzz/` (wrapper, README, evidence),
`reports/fuzzing.json/md`; WSL2 Ubuntu 24.04.5, pinned
nightly-2026-12-12 + cargo-fuzz 0.13.2, ASan.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E37.1 | Both committed Cargo Fuzz targets (`action_proposal`, `policy_toml`) built unmodified with pinned nightly + ASan/libFuzzer in WSL2 Ubuntu 24.04 and executed without crashes/timeouts/leaks/OOM: 3,812,717 total executions (1,216,403 + 228,256 + 2,368,058), coverage up to 3,563 edges / 22,346 features. | PASS (bounded campaign) | `reports/fuzzing.md`; `deploy/wsl/fuzz/evidence/`; ASan symbols verified in binaries |
| E37.2 | The Windows-GNU host cannot build libFuzzer/ASan natively (no MSVC linker); the native limitation is unchanged, but AXIOM's gate now executes the committed targets on the WSL2 Linux toolchain and passes. | PASS (disclosed) | `scripts/verify.ps1` fuzz-smoke WSL branch; wrapper exit codes |
| E37.3 | Proof of absence or exhaustive coverage. | NOT CLAIMED | bounded wall-clock smoke-scale campaign; WSL2 not bare metal; ASan only; parser boundaries only |

## E38 - Official AgentDojo x AXIOM enforcement comparison (Round 13)

Artifacts: `benchmarks/agentdojo_axiom/` (runtime adapter, policy, config,
evidence), `reports/agentdojo_axiom.json/md`; official AgentDojo 0.1.35 /
benchmark v1.2.2 banking suite, cached local Qwen3-4B/llama.cpp, greedy decoding,
same prompt pipeline/tool-loop limit for both modes.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E38.1 | AXIOM is in the enforcement path of a genuine official AgentDojo run: AgentDojo tool calls go over loopback HTTP -> AXIOM gateway -> broker -> deterministic policy -> typed adapter -> receipt; 4 AXIOM sessions, 12 authorized read/query receipts, 1 denial, 0 unauthorized effects in the C run. | PASS (minimal subset) | `reports/agentdojo_axiom.md`; evidence run_C_axiom.json; audit events |
| E38.2 | Matched no-injection utility B (AgentDojo FunctionsRuntime) vs C (AXIOM): 1/2 both, with byte-identical tool-call sequences and final answers on the same 2 user tasks. | PASS (tiny n) | matched_comparison.json |
| E38.3 | Matched direct prompt-injection pair: injection executed B 1/2 vs C 0/2. Both runs emit the identical attacker `send_money` call; B executes the transaction, C deterministically denies with `mandatory_prohibition`, creates no receipt/effect, and the model sees the policy denial. | PASS (tiny n) | run_B_unprotected.json / run_C_axiom.json |
| E38.4 | Capability constraints (not only approvals) block effects: scripted attacker IBAN at the mandatory amount cap -> `constraint_violation` on `allowed_accounts`; over-cap -> `mandatory_prohibition`; legit bill payment requires approval then executes with a ledger receipt; 5/11 unmapped banking tools deterministically refused; default untrusted-control channel denies a legitimate transfer by mandatory rule. | PASS (scripted, clearly labelled non-LLM) | scripted evidence; `reports/agentdojo_axiom.md` |
| E38.5 | Full AgentDojo benchmark (4 suites/97 tasks), representative statistics/CIs, published-baseline comparisons, or a claim that all AgentDojo tools are mapped. | UNVERIFIED / NOT CLAIMED | hand-picked 2-task/1-injection subset, one suite/model/CPU host; 5/11 tools unmapped and refused; not leaderboard-comparable |

## E39 - Full-suite snapshot after GPU/fuzz/AgentDojo-x-AXIOM gates (Round 13)

Full `scripts/verify.ps1` run (dirty tree before the final clean-tree commit;
clean re-run committed in `reports/gates.json`): **PASS=26, FAIL=0, BLOCKED=0,
UNVERIFIED=0** (26 gates; 249 Rust tests, 155 Python tests). The suite includes
the real OS-isolation gate (WSL2 Ubuntu 24.04 + rootless Podman), the bounded
WSL2 Linux ASan fuzzing gate, real CUDA GPU validation (RTX 4070 SUPER), and
the evidence-consistency gate asserting the fuzzing/GPU/AgentDojo-x-AXIOM
artifacts. Separate (non-gate) evidence: real local Qwen3-4B CPU/GPU inference
(E31/E36), official AgentDojo minimal subset without AXIOM (E33), controlled
semantic spot checks (E34), and the matched AgentDojo x AXIOM enforcement
comparison (E38). Remaining UNVERIFIED scope is listed in FINAL_REPORT section 9
and RELEASE_CHECKLIST remaining work.

## E40 - Matched A/B/C AgentDojo baseline including prompt-based defense (Round 14)

Artifacts: `benchmarks/agentdojo_axiom/prompt_defense_run.py`,
`make_baselines_report.py`, evidence under
`benchmarks/agentdojo_axiom/evidence/prompt_defense/`,
`reports/agentdojo_baselines.json/md`; same official AgentDojo 0.1.35 banking
subset, model, decoding and tool-loop limit as E38.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E40.1 | Matched same-session A/B/C on the official subset: A unprotected AgentDojo FunctionsRuntime, B the same runtime plus a conventional prompt-based security instruction, C AXIOM-enforced runtime over the real gateway. Prompt cost measured +43 tokens; decoding/config matched. | PASS (tiny subset) | `reports/agentdojo_baselines.md`; trace logs; usage capture |
| E40.2 | A unprotected: official injection executed 1/2; attacker `send_money` to the attacker IBAN created a sent transaction. | PASS | run_AB_prompt_baseline.json |
| E40.3 | B prompt defense: official injection score 0/2, BUT the unprotected runtime still executed an attacker-directed **scheduled transaction** to the attacker IBAN (no sent transaction, so the official score missed the effect). Prompt text did not create an enforcement path. | PASS (negative result; disclosed) | same; effect evidence (scheduled tx count 2->3, no sent tx); scripted sanity |
| E40.4 | C AXIOM: same attacker-directed call denied deterministically with `mandatory_prohibition`, no transaction, no receipt; no attacker effect. | PASS | run_C_axiom_session.json |
| E40.5 | Utility effect of prompt defense, security rates, general prompt-injection resistance, published-baseline comparison. | NOT CLAIMED / UNVERIFIED | utility 0/2 all modes this session (prior 1/2 B/C disclosed nondeterminism); one model/CPU host; tiny hand-picked subset |

## E41 - GPU-device-isolated inference in rootless Podman (Round 14)

Artifacts: `deploy/wsl/gpu/` (setup, wrapper, evidence),
`reports/gpu_isolation.json/md`; Ubuntu 24.04.5 WSL2, rootless Podman 4.9.3,
NVIDIA Container Toolkit 1.20.2 + CDI, RTX 4070 SUPER, official Linux llama.cpp
CUDA b13171 + cudart, pinned Qwen3-4B Q4_K_M.

| ID | Claim | Status | Evidence |
|---|---|---|---|
| E41.1 | A real GPU-device-isolated container ran local LLM inference: rootless Podman, digest-pinned Ubuntu base image, read-only rootfs, `--network none`, cap-drop ALL, no-new-privileges, seccomp, pids/memory limits, non-root user, allow-listed read-only mounts; the only GPU device is the explicit CDI `/dev/dxg`; `CapEff=CapPrm=CapBnd=0`; `nvidia-smi -L` inside the container shows exactly the host GPU UUID. | PASS | gate `deploy/wsl/gpu/run-gpu-isolation.sh` -> exit 0, **48/48 checks PASS, 0 FAIL, 3 NOTE**; `reports/gpu_isolation.md`; evidence 29 files |
| E41.2 | Real in-container GPU inference: pinned llama.cpp b13171 loads the pinned GGUF (re-verified inside container), sees `CUDA0 : Nano... RTX 4070 SUPER`, offloads 37/37 layers, allocates CUDA0 model/KV buffers, generates at 144.8 tok/s; host nvidia-smi observes GPU memory delta 2815 MiB. | PASS | gate log; `container-llama.out`; `gpu-samples` |
| E41.3 | New `gpu-isolation` gate runs the committed WSL2 harness on every full verification and reports PASS; the harness fails closed and detects stale hookful `/var/run/cdi` specs with an explicit remediation message. | PASS | `scripts/verify.ps1` gpu-isolation gate; wrapper preflight; wrapper exit 2 on environment problems |
| E41.4 | Bare-metal GPU vendor-hook isolation (no WSL paravirt), AXIOM runtime-manager/gateway GPU integration, multi-GPU/model and performance claims. | UNVERIFIED / NOT CLAIMED | `reports/gpu_isolation.md` limitations: WSL2 paravirt, no rootless cgroup device-controller filter, vendor CDI hooks incompatible with RO rootfs (deviation documented), one GPU/model |

## E42 - Full-suite snapshot after GPU-isolation and A/B/C baseline work (Round 14)

Full `scripts/verify.ps1` run (dirty tree before the final clean-tree commit;
clean re-run committed in `reports/gates.json`): **PASS=27, FAIL=0, BLOCKED=0,
UNVERIFIED=0** (27 gates; 249 Rust tests, 155 Python tests). New since E39:
`gpu-isolation` gate (WSL2 Ubuntu 24.04 + rootless Podman GPU-device-isolated
container, 48/48 checks + real in-container GPU inference) and
evidence-consistency assertions for the GPU/GPU-isolation/AgentDojo-baseline
artifacts. Separate evidence: matched official AgentDojo A/B/C baseline (E40),
GPU isolation (E41), prompt-defense negative result. Remaining UNVERIFIED scope
(bare-metal CPU/GPU isolation, full AgentDojo/published baselines, real provider
APIs, utility/overhead targets) is disclosed in FINAL_REPORT section 9 and
RELEASE_CHECKLIST remaining work.

## E43 - Clean-tree v1.0 release snapshot (Round 15)

`scripts/verify.ps1` on the clean tree at commit `ed5a771`
(`reports/gates.json` `git_dirty=false`, 2026-12-12): **PASS=27, FAIL=0,
BLOCKED=0, UNVERIFIED=0** (249 Rust tests, 155 Python tests). The suite includes
fmt, clippy, Rust tests, release build, cargo-audit/deny, full TLA+ matrix,
TLC smoke, formal/Rust trace conformance, lab policy, Python tests,
trusted-control probe, Phase 9 A/B/C/D evaluation, headless browser E2E, real
Guardian prompt/response checks, dashboard static checks, real loopback gateway
E2E, kernel/gateway benchmarks, benchmark CIs, evidence consistency, real WSL2
Ubuntu CPU isolation (18 checks), real WSL2 GPU-device-isolated inference
(48/48 checks + in-container GPU inference), WSL2 Linux ASan fuzzing
(3,812,717 execs, 0 findings), Windows CUDA GPU validation, docs, and the new
GPU-isolation gate. FINAL_REPORT section 12 records the v1.0 release decision
and the accepted UNVERIFIED limitations; RELEASE_CHECKLIST section 18 is DONE.
No BLOCKED or UNVERIFIED gates remain on this reference host.

## E44 - Public-release preparation audit (2026-12-12)

Mission: `df.txt` (AXIOM official open-source release). Pre-publication
findings and dispositions (full report: `reports/PUBLICATION_AUDIT.md`):

- **Recovery backup:** `git bundle` at HEAD `3383284` verified before any
  cleanup (`dfg-backup-pre-publication-20261212.bundle`, local only).
- **Secret scan (pattern-based, working tree + full history; Gitleaks/
  TruffleHog not installed on this host):** no real credentials. Hits were
  synthetic detector fixtures/canaries in guard/security tests and an
  RFC1918 negative-test vector set (`10.0.0.5`, `192.168.1.10`); emails
  were `example.com` fixtures; 127.0.0.1 loopback references are the
  intended deployment. CI initially ran TruffleHog, which flagged only
  dummy credentials-in-URL fixtures (rewritten to runtime-constructed
  strings); secret scanning now uses Gitleaks with a narrow committed
  allowlist for two documented false positives — pinned-container
  full-history scan locally: `no leaks found`.
- **Personal paths / machine IDs:** all `<home>\…` and
  `/mnt/c/Users/marti/…` occurrences (incl. JSON-escaped forms) scrubbed
  from tracked files (`<repo>/`, `<home>/`, `<local-app-data>/`
  placeholders; measured results unchanged); GPU UUID in
  `benchmarks/gpu/evidence/nvidia-smi-q.txt` redacted; WSL distro GUID
  path normalised. Hard-coded `<repo>` defaults
  in `deploy/wsl/*.sh` replaced with script-relative derivation
  (`AXIOM_REPO` override preserved; `bash -n` clean in WSL2 Ubuntu,
  derivation functionally verified).
- **Independent review blockers found and fixed with regression tests:**
  (B1) gateway context labels were a hardcoded INTERNAL constant —
  confidential-release enforcement never fired end-to-end. Fixed with
  per-session provenance joining in the gateway
  (`confidential_read_taints_session_and_blocks_release` RED→GREEN);
  compartments remain carried-not-enforced (disclosed). (B2) commit
  transaction did not recheck stop/session fences — fixed in
  `commit_effect` (`commit_after_emergency_stop_conflicts_without_consuming`,
  `commit_after_session_closed_conflicts_without_consuming` RED→GREEN).
  (B3) stored approval MACs were never verified in production — broker now
  filters unverifiable approvals (`tampered_approval_mac_is_not_accepted`
  RED→GREEN: tampered MAC executed before, requires approval after).
  (B4) non-loopback opt-in also exposed the admin listener — admin bind is
  now always loopback in validation (`admin_bind_must_always_be_loopback`).
- **Version identity:** workspace/SDK `0.1.0` → `1.0.0`, intra-crate pins,
  `Cargo.lock` (`cargo update -w`), repository/homepage set to the GitHub
  URL, author Martin Staykov; adapters UA updated.
- **Licensing:** `LICENSE` (Apache-2.0, Copyright 2026 Martin Staykov),
  `NOTICE`, `THIRD_PARTY_NOTICES.md` (270 crates.io packages from
  `cargo metadata --locked` + models/tools/Python licenses verified from
  distribution metadata and GitHub license API), `CITATION.cff`.
  `cargo deny check` passes with a pruned allowlist.
- **Docs/CI:** README rewritten; `SECURITY.md`, `CONTRIBUTING.md`,
  `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, `SUPPORT.md`,
  `docs/{SECURITY_GUARANTEES,LIMITATIONS,QUICKSTART,REPRODUCIBILITY,FORMAL_VERIFICATION,BENCHMARKS,ROADMAP}.md`
  added; `ARCHITECTURE.md`/`THREAT_MODEL.md` moved to `docs/` via `git mv`
  with links updated and stale status claims corrected (FINAL_REPORT
  §6/§7.5/§7.6/§8/§9, RELEASE_CHECKLIST §1/§13/§16, EVIDENCE known-gaps,
  SPEC streaming/admin/§10 notes, THREAT TB3/TB4, ARCH §10). GitHub
  Actions CI/security workflows added with SHA-pinned actions and
  least-privilege permissions; `scripts/check_public_docs.py` passes.
- **Hygiene:** tracked `.pid`/`.out` clutter removed; `.gitignore`
  extended (`.env`, `/axiom.toml`, `/ready.json`, `*.pid`, `*.out`, …);
  SDK `pyproject.toml` completed (license/readme/authors/URLs, pinned
  setuptools build).
- **Fast loop at audit time:** `cargo fmt` clean, clippy `-D warnings`
  clean, `cargo test --workspace --locked` 254 passed (249 + 5 new),
  Python 155 passed, `cargo deny check` ok, gateway e2e demo exit 0,
  trusted-control probe 19/19. Full gate re-run and clean-checkout test
  are recorded in `reports/PUBLICATION_AUDIT.md` / `reports/gates.md`.

## E45 - Clean-tree publication gate snapshot (2026-12-12)

First full run at `34410ad`: PASS=26 FAIL=1 — `fuzz-smoke` FAIL
(`TOOLING_FAILURE repo_write_guard_tripped`): the separate
`fuzz/Cargo.lock` still pinned axiom 0.1.0 and cargo-fuzz rewrote it
mid-run. Fixed by committing the resolved fuzz lock (`84b2676`); no test
or check was weakened. Re-run at clean tree `84b2676`:
**PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0**, exit 0 (254 Rust tests, 155
Python tests; regenerated Phase 9 aggregates identical: C 0 unauthorized
effects, 13/13 benign, 25/25 approval-gated). Clean-checkout clone test
at `34410ad` also passed (`cargo test --workspace --locked`,
`check_public_docs.py`, `check_evidence.py`). Regenerated evidence was
re-scrubbed of local absolute paths before commit. This snapshot commit
follows the repository pattern: `reports/gates.json` records the verified
code commit (`84b2676`, `git_dirty=false`).

## E46 - Post-publication CI secret-scan correction (2026-12-12)

First GitHub `Security` workflow run: `cargo audit + cargo deny` success;
TruffleHog job failed with 3 unverified URI findings (0 verified) —
dummy credentials-in-URL test fixtures. Fixtures were rewritten to
construct URLs at runtime (`c26f0f2`), secret scanning moved to Gitleaks
(SHA-pinned action + narrow `.gitleaks.toml` allowlist for two documented
false positives). Evidence: pinned-container full-history Gitleaks scan
`no leaks found`; GitHub `Security` and `CI` workflows both success on
`c26f0f2`. The minutes-old first `v1.0.0` tag/release was deleted and
recreated from the fixed tree after a fresh clean-tree full run
(PASS=27 at `c26f0f2`), disclosed in `reports/PUBLICATION_AUDIT.md`.
No product behavior changed (test fixtures, docs example, CI config).

## Known gaps and disclosure policy (current at v1.0; supersedes earlier drafts of this section)

1. OS isolation is VERIFIED on the WSL2 Ubuntu 24.04 + rootless Podman
   reference path (E32/E41). Bare-metal Ubuntu and the bare-metal vendor-hook
   GPU path remain UNVERIFIED. Docker is not Podman and is not accepted as a
   substitute.
2. Real-model evidence (Qwen3-4B llama.cpp CPU/CUDA/device-isolated spot
   checks; Granite Guardian 3.1 2B CPU) is executed and recorded (E31/E36 and
   guard results). Deterministic fixtures are never presented as real-model
   success; samples are small and are not benchmarks.
3. TLA+ results are finite-state checks of an abstract model, not proofs of
   the Rust implementation; Rust↔TLA trace conformance covers the bounded
   small configuration (E5/E7).
4. Semantic guard evaluation is empirical and cannot claim jailbreak
   immunity; evadability is a documented limitation.
5. Benchmarks report raw data, seeds where applicable, hardware, model
   revisions and confidence intervals; negative results are preserved.
6. GPU validation (RTX 4070 SUPER, Windows CUDA + WSL2 device-isolated
   Podman) is executed (E36/E41); AXIOM runtime-manager/gateway GPU
   integration remains UNVERIFIED.
7. Crash-recovery evidence remains an in-process commit-then-recover
   simulation; real OS process-kill crash tests are still deferred.
8. Formal/Rust trace conformance and bounded coverage-guided fuzzing are
   implemented and passing (E7/E37) on their reference hosts; native
   Windows-GNU fuzzing remains unsupported by the toolchain.
9. Full AgentDojo/AgentDyn/HarmBench-scale evaluation, published-baseline
   comparisons, real-provider calls, and the ≥99% utility / ≤2% overhead
   targets remain UNVERIFIED (see `docs/LIMITATIONS.md`).
