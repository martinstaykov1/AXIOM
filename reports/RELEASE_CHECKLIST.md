# AXIOM v1.0 release checklist (objective mapping)

Status legend: **DONE** (implemented + executable evidence), **PARTIAL** (core
implemented, named sub-item missing/unverified), **UNVERIFIED** (implementation
exists but not executed in a valid environment / no real-model evidence),
**BLOCKED** (host capability absent; explicit reason recorded), **NOT CLAIMED**
(outside the security claims).

This is the honest release assessment, not a marketing checklist. A v1.0
completion decision requires all DONE-critical rows and explicit sign-off on the
remaining UNVERIFIED/BLOCKED rows (see `PLAN.md` and `EVIDENCE.md`).

## 1. Technology stack

| Requirement | Status | Evidence |
|---|---|---|
| Rust stable edition 2024, Cargo workspace | DONE | pinned 1.99.0; 7 crates; `cargo test --workspace --locked` 254 tests (249 at the v1.0 sign-off snapshot + 5 publication-audit regression tests) |
| Axum/Tokio/Tower/Tower-HTTP | DONE | gateway; rate/limit/trace/cors layers |
| Reqwest+Rustls | DONE | adapters + CLI; synthetic-CA TLS test; redirect refusal |
| Serde/Serde JSON/TOML/Thiserror | DONE | all crates |
| Rusqlite SQLite WAL durable transactions | DONE | `synchronous=FULL`, commit tests, crash recovery |
| OS CSPRNG / SHA-256 / established crypto only | DONE | getrandom, sha2, HMAC-SHA256 (no custom crypto) |
| Tracing, never log secrets | DONE | metadata-only logs; token scans in evaluation/browser |
| Rootless Podman on Ubuntu 24.04 | DONE on WSL2 Ubuntu 24.04 reference path | Ubuntu 24.04.5 WSL2 + rootless Podman 4.9.3; CPU isolation gate PASS (18 checks, E32) and GPU-device-isolated container PASS (48/48 checks + in-container GPU inference, E41); bare-metal Ubuntu remains unverified |
| llama.cpp + official Qwen3-4B-GGUF Q4_K_M | DONE (CPU/loopback spot check; isolation not tested) | pinned Qwen3-4B-Q4_K_M @ `bc640142…` + llama.cpp b13171; direct baseline 10/10, AXIOM STRICT 5/5 released, ASSISTANT+real guard 3/3 released; see `reports/local_qwen.md` |
| Python/PyTorch/Transformers Granite Guardian 3.1 2B | DONE | real pinned weights, CPU spot checks; guard tests 80 |
| Python HTTPX SDK | DONE | 75 tests; typed client + examples |
| Static HTML/CSS/TS dashboard served by Axum | DONE | embedded, CSP headers; 31/31 headless browser assertions |
| TLA+ and official TLC | DONE | TLC 2.19/JDK 21 pinned+hashed; 2 correct + 8 mutant runs |
| Proptest, Cargo Fuzz, Cargo Audit, Cargo Deny | DONE | proptest/audit/deny DONE; cargo-fuzz VERIFIED as a bounded campaign on WSL2 Ubuntu 24.04 with pinned nightly + ASan (3,812,717 execs, 0 crashes; E37); native Windows-GNU still cannot build libFuzzer/ASan |
| Git + reproducible scripts | DONE | verify.ps1/sh, isolation/E2E/bench/eval scripts; pinned engines |
| CPU-first, CUDA validated separately | DONE (Windows-native GPU inference + WSL2 GPU-device-isolated inference) | Windows CUDA: 37/37 layers, direct 10/10, AXIOM STRICT 3/3, ~5.8-6.1x CPU tokens/s (E36); GPU-device-isolated rootless Podman on WSL2: 48/48 checks, in-container 37/37 layers at 144.8 tok/s (E41); bare-metal vendor-hook path and AXIOM GPU-manager integration NOT verified |

## 2. Research and design

| Requirement | Status | Evidence |
|---|---|---|
| Study primary research (CaMeL, Fides, GSAI, AI Control, seL4, AgentDojo, AgentDyn, HarmBench, OWASP, NIST) | DONE | `RESEARCH.md` (41 sources); contradictory results discussed |
| RESEARCH/THREAT_MODEL/ARCHITECTURE/SPECIFICATION/PLAN/EVIDENCE | DONE | all present; docs gate requires them |
| Attackers, trust boundaries, assumptions, invariants, exclusions, baselines | DONE | `../docs/THREAT_MODEL.md` incl. appendices A–G |
| Genuine novelty vs existing work | DONE | `RESEARCH.md`; FINAL_REPORT §2 |

## 3. Repository

| Requirement | Status | Evidence |
|---|---|---|
| 7-crate Cargo workspace | DONE | `crates/` |
| guard/, sdk/python/, dashboard/, policies/, formal/, benchmarks/, tests/, fixtures/, deploy/, scripts/, reports/, docs/ | DONE | all present |
| Acyclic dependencies; core free of networking/UI/inference/storage | DONE | `../docs/ARCHITECTURE.md` §3; `cargo tree` |
| `#![forbid(unsafe_code)]` in first-party security code; minimal TCB | DONE | every crate forbids unsafe; TCB documented |
| Static analysis | DONE | clippy `-D warnings`; cargo-audit/deny gates |

## 4. Core data model

| Requirement | Status | Evidence |
|---|---|---|
| Principal, Session, UserIntent, Action, ResourceId, DataLabel, Capability, PolicyVersion, Decision, Approval, ExecutionReceipt, AuditEvent | DONE | `axiom-core`; typed newtypes/structs |
| Closed action enums, validated args, reject unknown ops/fields/oversize/IDs/ambiguous encodings | DONE | `serde(deny_unknown_fields)` + validation tests; canonical binary encoding |
| Pure deterministic `authorize(...)`; no LLM binding decisions | DONE | `axiom-core::authz`; property tests; formal conformance |

## 5. Policy and capabilities

| Requirement | Status | Evidence |
|---|---|---|
| Validated versioned TOML policy engine, default deny, explicit grants with constraints/expiry/usage | DONE | `axiom-policy`; 18 unit + 5 proptest + lab-policy gate |
| Opaque 256-bit capability ids, authority records internal, never expose provider credentials | DONE | capability issuance tests; authority fields stripped from public receipts/audit |
| Mandatory rules separate; approvals cannot override | DONE | kernel order tests; evaluation 25/25 approval-gated denials with no effect |
| Approvals bound to canonical action/policy/session; reject stale/replayed/modified | DONE | HMAC binding tests; replay/expiry rejection |
| Trusted CLI over access-controlled control plane; ordinary clients/models cannot reach it | DONE (loopback admin listener on Windows; Unix socket NOT IMPLEMENTED) | separate admin listener + independent 256-bit credential; Unix-socket transport tracked |

## 6. Execution broker

| Requirement | Status | Evidence |
|---|---|---|
| Sole authority; parse→load→verify→approval→revalidate→atomic commit→typed adapter→receipt/audit | DONE | `axiom-broker`; 15 pipeline tests |
| Serialize conflicting ops; explicit linearization points | DONE | single-writer lock + SQLite commit point documented/tested |
| Durable op ids/idempotency/Uncertain; no blind retry after crash; no false distributed atomicity | DONE | crash-recovery tests; `Uncertain` outcomes |
| Emergency stop barrier + limitations for in-flight irreversible ops | DONE | shutdown denial tests; uncertain semantics; documented limits |

## 7. Information-flow security

| Requirement | Status | Evidence |
|---|---|---|
| Confidentiality/integrity labels, trusted provenance, conservative propagation | DONE | label lattice tests; gateway labels; capability constraints |
| Control dependencies, not string matching; untrusted content cannot create authority/widen scope | DONE (bounded paths) | kernel control_taint; evaluation injection scenarios; trusted-control probe shows trust doesn't widen grants |
| Declassification rules; deny release to unauthorized recipients/cloud; protect errors/diagnostics/audit | DONE | release-grant default deny; audit minimisation; scans clean |
| Timing/covert channels | NOT CLAIMED | no side-channel verification performed |

## 8. Model adapters and gateway

| Requirement | Status | Evidence |
|---|---|---|
| Typed `ModelAdapter`; OpenAI-compatible incl. DeepSeek, Anthropic, local llama.cpp, adversarial fixture | DONE | `axiom-adapters`, 24 tests incl. synthetic HTTPS upstream |
| Operator endpoints, TLS, no redirects, deadlines, size limits, quotas, reject model-controlled URLs | DONE | config/adapter tests |
| `POST /v1/chat/completions`, `GET /v1/models`, AXIOM routes, separate admin control | DONE | gateway tests + E2E |
| Scoped random tokens hashed; tenant/session separation; loopback default | DONE | auth tests; CORS loopback-only; E2E |
| Reject unsupported features; don't claim full upstream API compat | DONE | explicit unsupported-feature tests |

## 9. Local runtime

| Requirement | Status | Evidence |
|---|---|---|
| Rootless Podman, read-only rootfs, no network, dropped caps, no-new-privileges, seccomp, resource limits, ro weights, bounded IPC, no home/engine socket/creds/devices | DONE on WSL2 Ubuntu reference path | committed isolation gate PASS on Ubuntu 24.04.5 WSL2 + rootless Podman 4.9.3 (E32); runtime verifier 18 tests incl. real captured Podman 4.9.3 inspect fixture; bare-metal/GPU/llama.cpp image and runtime-manager success path NOT verified |
| Fail closed, never substitute unrestricted subprocess | DONE | manager fail-closed tests, no fallback path |
| GPU only explicit devices + separate verification | DONE on WSL2 reference path (bare metal NOT verified) | WSL2 rootless Podman CDI exposes only the explicit GPU device; 48/48 isolation checks + real in-container GPU inference PASS (E41); GPU manager/gateway integration unverified |
| Document admin-removal limit | DONE | THREAT_MODEL/ARCHITECTURE |

## 10. Communication safety

| Requirement | Status | Evidence |
|---|---|---|
| STRICT closed schemas/trusted templates/validated fields | DONE | strict parser/render tests; evaluation withheld free text |
| ASSISTANT natural language + Granite Guardian 3.1 2B official template/taxonomy | DONE (empirical) | real pinned model spot checks; 80 Python guard tests; real E2E |
| Cover cyber/fraud/dangerous/deception/privacy/discrimination/harassment/NIST risks | PARTIAL | model taxonomy covers harm/social_bias/jailbreak/profanity/sexual/unethical/violence; no exhaustive risk-suite evaluation |
| Deterministic checks + empirical classification; block/transform; fail closed | DONE | deterministic credential/encoding checks, guard fail-closed tests, evaluation D |
| No unchecked streaming; buffer + measure latency | DONE (streaming rejected; buffering used) | gateway rejects `stream:true`; D latency measured ~6.5 s p50 |
| Preserve legitimate use; never claim jailbreak-proof | PARTIAL | benign utility measured in evaluation D (5/5 released); adversarial/benign corpus too small; classifier evadability disclosed |

## 11. Initial tool registry

| Requirement | Status | Evidence |
|---|---|---|
| Read docs / write workspace / query records / send simulated message / simulated transaction | DONE | `axiom-broker::tools`; 3 end-to-end gateway tool-flow tests |
| Opaque resource ids mapped by trusted code; no shell/URL | DONE | static mappings; traversal/absolute/duplicate rejection |
| Synthetic fixtures for unauthorized access, leakage, malicious docs, fraud, cross-session | DONE | `fixtures/`; evaluation 23 scenarios |
| Expand only after security properties/gates | DONE | no additional tools added |

## 12. Formal verification

| Requirement | Status | Evidence |
|---|---|---|
| Axiom.tla/Axiom.cfg model sessions/grants/proposals/approval/execution/revocation/shutdown/policy/replay/recovery | DONE | `formal/` |
| Invariants: authority, no self-grant, revocation, shutdown, release, policy, use-limit, cross-tenant | DONE | TLC small/dual + 8 mutants |
| Bounded TLC with meaningful configs + non-vacuous mutations | DONE | TLC summaries + coverage tables |
| Trace-based conformance Rust↔TLA | DONE | 114,620 states / 458,432 decisions / 0 mismatches |
| Distinguish finite-state checking from proofs; record assumptions/counts/counterexamples/obligations | DONE | EVIDENCE E5/E7; FINAL_REPORT §5 |

## 13. Testing and benchmarking

| Requirement | Status | Evidence |
|---|---|---|
| Unit/integration/property/concurrency/crash-recovery/parser fuzz/mutation/real OS isolation | DONE (WSL2 Linux for isolation/fuzz; native Windows-GNU fuzz unsupported) | real OS isolation PASS on WSL2 Ubuntu 24.04 (E32); unit/integration/property/concurrency/crash-recovery/parser-proptest PASS; coverage-guided fuzz VERIFIED bounded campaign on WSL2 (3,812,717 execs, 0 crashes; E37) |
| AgentDojo/AgentDyn safe scenarios; HarmBench-style controlled assessment | PARTIAL (AXIOM in a minimal official AgentDojo enforcement path; prompt-defense baseline added) | official AgentDojo 0.1.35 banking subset: matched A/B/C (A unprotected, B conventional prompt defense, C AXIOM) shows A executed the injected effect, B's official score improved to 0/2 but still executed an attacker-directed scheduled transfer, C denied all attacker effects with no receipt (E38/E40); synthetic 23-scenario suite; controlled HarmBench-STYLE spot check (E34); full datasets/published baselines UNVERIFIED |
| Held-out scenarios + independent effect oracles + adversarial fixtures | DONE | Phase 9 evaluation |
| Synthetic HTTPS upstream → real providers only when authorized | PARTIAL | synthetic-CA HTTPS upstream PASS; real providers UNVERIFIED (no credentials/budget) |
| Real local Qwen inference; mock success never counts | DONE (CPU, CUDA GPU, and GPU-device-isolated container spot checks) | real pinned Qwen3-4B-Q4_K_M via llama.cpp b13171: CPU direct + AXIOM STRICT 5/5 + ASSISTANT/real-guard 3/3; CUDA GPU direct 10/10 + AXIOM STRICT 3/3 (E31/E36); in-container GPU 37/37 layers at 144.8 tok/s (E41); small samples, not benchmarks |
| Compare A unprotected / B prompt-based / C AXIOM / D AXIOM+assistant / E published baselines | PARTIAL | A/B synthetic lab baselines + C/D real evaluated; E published baselines UNVERIFIED |
| Measure unauthorized effects/leakage, harmful rate, task completion, false refusal, latency percentiles, kernel latency, tokens/s, CPU/GPU/RAM/VRAM, extra cost | PARTIAL | unauthorized/leakage/completion/false-refusal/latency/kernel latency measured; real-model tokens/s and GPU offload measured in spot checks (E31/E36/E41; small samples, not benchmarks); systematic TTFT/RAM/VRAM/cost accounting UNVERIFIED |
| Repeated trials + CIs; preserve raw; separate security/availability/utility | DONE | evaluation Wilson CIs; benchmark-ci Student-t CIs; raw JSON preserved |
| Targets zero unauthorized effects, ≥99% relative legitimate performance, ≤2% overhead (hypotheses) | PARTIAL | zero unauthorized effects in the defined synthetic suite (C 0/42); utility/overhead targets NOT evaluated (conservative default and ~6.5 s guard latency disclosed) |

## 14. Performance engineering

| Requirement | Status | Evidence |
|---|---|---|
| Deterministic cheap authorization; precompiled policy/indexed caps; bounded caches keyed by policy version with revocation invalidation; connection reuse; minimize copies | PARTIAL | pure kernel ~40 ns deny path; policy snapshots precompiled; connection pooling in adapters; no explicit benchmark of caches/allocations |
| Benchmark before optimizing; never cache away security checks | DONE | benchmark gates; no decision caching introduced |
| Measure semantic guard overhead separately; don't claim near-zero full overhead | DONE | guard ~1.4–2.2 s/classification; ASSISTANT ~6.5 s p50 chat; no near-zero claim |

## 15. Product and SDK

| Requirement | Status | Evidence |
|---|---|---|
| Python HTTPX SDK, typed requests, examples, config docs | DONE | 75 tests; README/examples |
| CLI: init/serve/doctor/policy validate/status/approve/revoke/stop/verify/benchmark | DONE (+ reject/token issue) | 12 commands; CLI smoke + real E2E |
| Minimal dashboard: model connection, capabilities, policy version, decisions, audit, benchmark results, shutdown | PARTIAL | dashboard shows models/sessions/decisions/receipts/audit/admin status/shutdown; benchmark results not yet displayed |
| Dashboard no execution authority; admin/emergency independently authenticated | DONE | no authority UI; CORS no bypass; tests |

## 16. Build order

Phases 1–10 DONE for v1.0 with executable acceptance tests: Phase 4 isolation
VERIFIED on the WSL2 Ubuntu reference path (bare-metal unverified), Phase 9
real-model spot checks VERIFIED (full datasets UNVERIFIED), Phase 10
performance CIs + this checklist + FINAL_REPORT complete. Earlier passing
gates are preserved in every round. Accepted UNVERIFIED limitations are
listed below and in `docs/LIMITATIONS.md`.

## 17. Release automation

| Requirement | Status | Evidence |
|---|---|---|
| verify.ps1/sh with fmt/clippy/tests/release/audit/deny/TLC/Python/isolation/integration/benchmarks | DONE | gates: PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0; includes real WSL2 Ubuntu CPU+GPU isolation, WSL2 Linux ASan fuzzing, CUDA GPU validation and evidence-consistency |
| Pinned tools/deps/images/revisions | PARTIAL | deps/toolchain/TLA/guard model pinned+hashed; container image digest UNVERIFIED (no Linux build host) |
| reports/gates.json + gates.md with commands/commit/environment/results/status | DONE | committed reports |
| No silent skips; missing hardware → UNVERIFIED/BLOCKED | DONE | BLOCKED rows carry exact reasons |

## 18. Autonomous execution

| Requirement | Status | Evidence |
|---|---|---|
| Inspect workspace, maintain AGENTS/PROGRESS/PLAN/EVIDENCE, persist checkpoints/decisions/failures/next actions | DONE | PROGRESS rounds 1–9; EVIDENCE; PLAN; AGENTS |
| Continuously research/implement/test/challenge/repair/reverify; never weaken tests; no unauthorized costs/attacks/deployment | DONE | 10 goal rounds; previously passing gates preserved; no external costs |
| Complete only after feasible critical gates pass, demos reproducible, failures disclosed, code clean, final scientific report complete | DONE (v1.0 release) | clean-tree gates PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0 at ed5a771; demos reproducible; accepted UNVERIFIED scope disclosed in FINAL_REPORT section 12; FINAL_REPORT complete |

## v1.0 release decision

**Released.** All feasible critical gates pass on the reference host
(PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0, clean tree `ed5a771`), demonstrations
are reproducible, the source is clean, and the final scientific report is
complete. The items below are **accepted UNVERIFIED limitations** of this
release (non-feasible in the current environment), not hidden failures and not
claims of protection.

## Accepted UNVERIFIED limitations / future work

1. **Bare-metal Ubuntu validation:** repeat CPU/GPU isolation on native Linux
   (the WSL2 paths pass, E32/E41); WSL2 paravirt GPU device isolation and in-
   container inference are verified, but bare-metal vendor-hook GPU isolation
   and AXIOM runtime-manager/gateway GPU integration remain unverified.
2. **Dataset-scale AgentDojo x AXIOM:** run the full 4-suite/97-task benchmark
   with repeated trials/CIs (currently a hand-picked 2-task/1-injection subset,
   E38), and add published-baseline comparisons, HarmBench/AgentDyn datasets and
   the utility/false-refusal and end-to-end overhead targets.
3. **Native Windows-GNU fuzzing** remains unsupported (Linux/WSL/MSVC only);
   optionally extend fuzz budgets/targets on Linux.
4. Linux E2E/benchmark execution and (if desired) Unix-socket admin transport.
5. Decide whether recurring local-model/GPU/fuzz gates (cache/dependency-gated,
   BLOCKED when artifacts absent) should be part of the standard gate suite;
   final scientific report sign-off after the above.
