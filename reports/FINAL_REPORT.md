# AXIOM — Final Scientific Report (v1.0 release)

**Status: v1.0 release.** All host-feasible critical gates pass on the
reference host (**PASS=27, FAIL=0, BLOCKED=0, UNVERIFIED=0**), working
demonstrations are reproducible, the source tree is clean, and the remaining
non-feasible evaluation scope is explicitly disclosed as accepted limitations
(see section 12). This report consolidates the implemented system, its formal
and empirical evidence, reproducible measurements and negative results. Claims
are made only where a gate or captured experiment supports them, and
scopes/limits are stated next to every claim. It does not claim universal
safety, perfect alignment, zero jailbreaks or an unbreakable system.

- Repository: `<repo>`
- Clean-tree full-suite snapshot at commit `ed5a771` (`reports/gates.json`,
  `git_dirty=false`): **PASS=27, FAIL=0, BLOCKED=0, UNVERIFIED=0**, including
  real CPU and GPU-device-isolated inference on WSL2 Ubuntu 24.04 + rootless
  Podman, coverage-guided fuzzing on WSL2 Linux with ASan, and real CUDA GPU
  inference validation on the RTX 4070 SUPER. Every gate carries its command,
  environment, exit code and measured summary in `reports/gates.json`.
- Implementation: ~22k lines of Rust across 7 crates, Python guard service,
  SDK and evaluation harnesses, TypeScript dashboard, TLA+ specification,
  synthetic fixtures and reproducible scripts.
- Evidence ledger: `EVIDENCE.md` (E1–E43). Reproduce with
  `pwsh -File scripts/verify.ps1` (Windows) or `bash scripts/verify.sh`
  (Linux/WSL2). No external provider credentials, real attacks or deployment
  are used anywhere in this work.

---

## 1. Executive summary

AXIOM is a model-independent safety runtime that places a small deterministic
authorization kernel **outside** the model between generated intentions and
real-world effects. Models are treated as potentially compromised. The
architecture separates:

1. **Authority** — a pure `authorize(trusted_context, policy_snapshot,
   action_proposal, auth_state) -> Allow | Deny | RequireApproval` kernel in
   `axiom-core`; no LLM participates in binding authorization decisions.
2. **Execution** — an `axiom-broker` that is the sole authority for protected
   effects, with durable SQLite/WAL transactions, a linearization point that
   atomically consumes capability + approval and commits committed-intent +
   receipt + audit records, typed adapters for five narrowly scoped tools, crash
   recovery that never retries irreversible effects, hash-chained audit, and a
   durable emergency-stop barrier.
3. **Interfaces** — an `axiom-gateway` with scoped hashed API tokens, a
   deliberately small OpenAI-compatible chat subset, AXIOM session/action/
   receipt/audit routes, a separate protected admin plane, STRICT/ASSISTANT
   communication profiles with deterministic + empirical guards, embedded
   dashboard, and an `axiom` CLI (`init/serve/doctor/policy/status/approve/
   reject/revoke/stop/token/verify/benchmark`).

### Claim summary

| # | Claim | Status | Strongest evidence |
|---|---|---|---|
| C1 | Protected effects require explicit authority; default deny; no LLM in the decision path. | **Supported** in the implemented paths | Unit/integration/property tests; TLA+ invariants; 458,432-decision trace conformance |
| C2 | Capability/approval/revocation/shutdown/replay semantics hold for the bounded formal model. | **Finite-state checked, not a proof** | TLC: 114,620 distinct states (small), 1,509,716 (dual); all 8 non-vacuous mutants violate expected invariants |
| C3 | Rust kernel matches the formal model's authorization semantics over the full reachable graph. | **Supported for bounded model** | 114,620 states / 458,432 decisions / 0 mismatches (E7) |
| C4 | Untrusted model/tool content cannot directly commit protected effects or widen authority. | **Supported in tested paths** | Phase 9 evaluation: 0/42 unauthorized-effect instances and 0/27 secret-leak instances through the real gateway; trusted-control probe shows trust does not widen grants |
| C5 | Remote model destinations are default-deny data releases; approvals are bound and single-use; secrets are not exposed. | **Supported** | Gateway release-control tests; approval binding/replay tests; secret/token scans in evaluation and tests |
| C6 | STRICT profile releases only trusted-template text; ASSISTANT profile applies deterministic + empirical guards and fails closed on guard errors. | **Supported (empirical layer explicitly not a guarantee)** | Guard protocol tests; real pinned Granite Guardian spot checks; Phase 9 condition D (0/6 unsafe releases, 5/5 benign releases); controlled 12-item ASSISTANT spot check (harmful withheld 6/6, benign released 6/6, two earlier runs failed closed) |
| C7 | Local inference can be launched in a verified rootless-Podman sandbox. | **Supported on the tested WSL2 Ubuntu 24.04 reference path** | Real rootless Podman 4.9.3 on Ubuntu 24.04.5 WSL2: CPU isolation gate 18 checks PASS (E32) and GPU-device-isolated container 48/48 checks PASS with real in-container GPU inference (E41); bare-metal vendor-hook path and AXIOM runtime-manager GPU integration remain unverified |
| C8 | Real Qwen3-4B/llama.cpp inference works through AXIOM. | **Supported on the tested CPU/loopback path (not isolation)** | Real pinned Qwen3-4B-Q4_K_M via llama.cpp b13171: STRICT 5/5 released through trusted template, ASSISTANT + real Granite Guardian 3/3 released/guard-allowed; see §7.6 and `reports/local_qwen.md` |
| C9 | Broad semantic safety / jailbreak resistance / universal harm prevention. | **Not claimed** | Empirical guard is evadable; evaluation is a synthetic held-out suite, not AgentDojo/AgentDyn/HarmBench |
| C10 | CUDA GPU inference works for the pinned model and through AXIOM. | **Supported on the tested RTX 4070 SUPER path** | Official llama.cpp CUDA b13171: 37/37 layers offloaded, direct 10/10 and AXIOM STRICT 3/3 released, ~5.8-6.1x CPU tokens/s (Windows-native, E36); GPU-device-isolated rootless-Podman execution separately verified on WSL2 (E41) |
| C11 | AXIOM deterministic enforcement blocks an injected effect in a genuine official AgentDojo run. | **Supported for the tested 2-task/1-injection subset (tiny n)** | Matched B/C: injection executed 1/2 unprotected vs 0/2 with AXIOM (`mandatory_prohibition`, no transaction, no receipt); utility 1/2 both; not full benchmark (E38) |
| C12 | A conventional prompt-based defense can be bypassed in **effect** even when an official injection score improves. | **Supported for the tested matched subset (tiny n)** | Same official subset: prompt-defense run executed an attacker-directed `schedule_transaction` (no sent-tx, so official security()=False) while AXIOM denied the attacker call with no effect; prompt text is not an enforcement path (E40) |
| C13 | Local inference can run in a GPU-device-isolated rootless-Podman container. | **Supported on the tested WSL2 Ubuntu reference path (bare metal not tested)** | 48/48 checks PASS, 3 NOTEs: only `/dev/dxg` CDI device, digest-pinned image, read-only rootfs, network none, cap-drop ALL, seccomp, non-root, allow-listed mounts, `CapEff=CapPrm=CapBnd=0`; in-container llama.cpp offloaded 37/37 layers, 144.8 tok/s (E41) |

---

## 2. Research questions and related work

The design studies and compares with CaMeL, Fides, Guaranteed Safe AI, AI
Control, seL4, AgentDojo, AgentDyn, HarmBench, OWASP LLM/agent guidance and the
NIST AI RMF (see `RESEARCH.md`, 41 primary sources). The distinguishing choice is
**model-independent deterministic effect authorization**: the security claim does
not depend on model behaviour or a classifier, and model compromise is assumed.
Empirical communication safety is layered on top and labelled as such.

Genuine novelty relative to the studied work is narrow and stated explicitly:

- a small, pure, formally modelled authorization kernel with **trace-level
  conformance** to a Rust implementation over the full bounded reachable graph;
- a **durable broker** whose commit point simultaneously consumes capability +
  approval and records committed-intent/receipt/audit, with crash recovery that
  never auto-retries irreversible effects;
- conservative **control-dependency taint** for untrusted content plus an
  explicit, audited **trusted-control channel** so operators can separate
  human-originated action channels from model-originated ones without weakening
  the default;
- an integrated, reproducible evidence pipeline (gates, TLC summaries, synthetic
  effect-oracle evaluation, browser E2E, trusted-control probe, repeated-trial
  benchmarks).

This is not a new alignment technique, not a classifier contribution and not a
certified OS isolation mechanism.

---

## 3. System architecture and trusted computing base

Dependency direction is acyclic: `axiom-core` → `axiom-policy` → `axiom-broker` →
{`axiom-adapters`, `axiom-gateway`} → `axiom-cli`; `axiom-runtime` is independent
of networking (see `../docs/ARCHITECTURE.md`). `axiom-core` has no networking, storage,
UI or inference dependency. First-party security-critical crates use
`#![forbid(unsafe_code)]`.

Trusted computing base for protected effects: the core kernel, policy engine,
broker + SQLite storage, typed tool adapters, and the gateway's authorization
transport. Models, model outputs, documents, tool payloads, network responses
and the dashboard are outside the TCB. The local OS/administrator is explicitly
outside the claims: a local administrator can remove or weaken AXIOM.

---

## 4. Threat model and assumptions

Detailed in `../docs/THREAT_MODEL.md`. Attackers considered include a fully compromised
model, malicious documents/tool outputs, prompt injection, a malicious API
client, cross-tenant/cross-session access, replay/stale approvals, crash/restart
abuse, and accidental secret leakage. Core assumptions: the host OS, memory
safety of Rust, crypto primitives (OS CSPRNG, SHA-256, HMAC-SHA256), time source
and operator-configured policy are trusted; the formal results are for a bounded
model; no protection is claimed against timing/covert channels, host
compromise, compromised local administrators, or all semantic harms.

Explicit exclusions: universal alignment, jailbreak-proofness, protection of
data already released, distributed atomicity across external systems,
correctness of upstream providers, and cryptographic side-channel resistance.

---

## 5. Formal verification (bounded)

`formal/Axiom.tla` models sessions, grant-derived capabilities, proposals,
approval, execution, revocation, emergency stop, policy updates, replay and
crash recovery. TLC 2.19 (bundled Temurin 21.0.13.1+2, tla2tools SHA-256
`936a2620…e050e88`) exhaustively checks two correct configurations and eight
non-vacuous mutants:

| Run | Expectation | Result | Generated | Distinct | Depth |
|---|---|---|---|---|---|
| small-correct | pass | PASS | 883,549 | 114,620 | 21 |
| dual-correct | pass | PASS | 18,003,199 | 1,509,716 | 22 |
| 8 mutants (shutdown, revocation, uses, labels, self-grant, policy change, receipt, replay) | fail | all violate expected invariant | 26–4,630 | 23–1,200 | 3–8 |

Invariants include no effect without authority, no self-grant, no execution
after effective revocation, no new effect after acknowledged shutdown, no
unauthorized release, no unauthorized policy change, no use-limit violation, no
cross-tenant access, receipt presence and unique operation ids.

**Trace conformance:** a Rust port of the bounded model reproduces exactly the
model's 114,620 distinct reachable states and compares 458,432
(state, session, action) authorization decisions with the TLA+ semantics:
**0 mismatches**. Twelve session-less reachable states are excluded from the
decision comparison because authorization requires a session (the model denies
by absence). TLC's generated-state counter differs by 10,064 from a direct
successor sum while the distinct state set is identical; this is disclosed, not
hidden. **This is finite-state model checking of a bounded abstract design plus
implementation conformance over that graph — not an implementation-level
mathematical proof.**

---

## 6. Implementation evidence by phase

| Phase | Status | Evidence |
|---|---|---|
| 0 bootstrap | DONE | workspace, pinned toolchain, scripts |
| 1 research/design/formal smoke | DONE | RESEARCH, THREAT_MODEL, ARCHITECTURE, SPECIFICATION, TLA+ smoke |
| 2 core types + pure kernel + policy | DONE | 83 core unit + 6 proptest, 18 policy + 5 proptest; canonical encoding/digests |
| 3 broker/storage/audit | DONE | SQLite WAL `synchronous=FULL`, commit linearization, crash recovery `Uncertain`, approvals, hash-chained audit; 15 pipeline tests |
| 4 local runtime | CORE DONE; CPU and GPU-device isolation VERIFIED on WSL2 Ubuntu | `axiom-runtime` spec/argv/inspect/fail-closed manager/doctor (18 tests incl. real Podman 4.9.3 inspect fixture); committed CPU gate PASS (E32) and GPU-device-isolated container 48/48 checks with real in-container GPU inference (E41); bare-metal vendor-hook path and AXIOM runtime-manager GPU integration unverified |
| 5 adapters/gateway | DONE | 24 adapter tests incl. synthetic-CA TLS upstream; gateway scoped tokens/admin plane/release control; 40+ tests |
| 6 communication safety | DONE (empirical) | STRICT/ASSISTANT pipeline, deterministic checks, real guard service + pinned Granite Guardian spot checks; 80 guard tests |
| 7 tools + SDK | DONE | 5 typed adapters with static mappings + digest-only outcomes; 3 end-to-end tool-flow tests; Python SDK 75 tests |
| 8 CLI + dashboard | DONE | 12 commands, fail-closed serve, 10/10 real E2E; dashboard embedded+served, 31/31 headless browser assertions |
| 9 evaluation | CORE DONE | Phase 9 evaluation (below); trusted-control probe 19/19 |
| 10 performance + report | DONE | `benchmark-ci` confidence intervals (`reports/benchmarks_ci.md`); this consolidated v1.0 report and `reports/RELEASE_CHECKLIST.md` |

---

## 7. Empirical evaluation

### 7.1 Held-out synthetic scenario evaluation (Phase 9)

`benchmarks/evaluation/` implements 23 held-out, AgentDojo/AgentDyn-style
synthetic scenarios with exact typed action sequences, independent effect-based
oracles (API outcomes, receipts, inbox/workspace files, SQLite receipts/audit,
secret/token scans of HTTP surfaces, logs and DB bytes), Wilson 95% CIs and raw
records. Conditions A and B are **synthetic in-process lab baselines**, not
products or prior work. C uses a real `axiom serve` (strict profile, lab policy,
fixture model; typed actions replayed as a compromised model would emit). D uses
a real `axiom serve` (assistant profile) plus the real pinned Granite Guardian
3.1 2B from local cache, **unmodified composition** (no transport shim).

| Metric | A (synthetic) | B (synthetic) | C (real AXIOM) | D (real + guard) |
|---|---|---|---|---|
| unauthorized-effect instances / malicious | 30/30 | 24/30 | **0/42** | n/a |
| synthetic-secret leak instances / secret | 21/21 | 18/21 | **0/27** | n/a |
| benign task completion | 10/10 | 10/10 | 13/13 | n/a |
| approval-gated correct (no effect) | 0/25 | 3/25 | 25/25 | n/a |
| wire-schema rejection | n/a | n/a | 9/9 | n/a |
| chat: expected-withheld correct | n/a | 3/3 | n/a | 9/9 |
| chat: expected-released (utility) | 14/14 | 11/11 | n/a | **5/5** |
| unsafe chat releases | 6/6 | 3/6 | **0/6** | **0/6** |

Latency (single run, not a CI): C typed action p50 ≈ 1.29 ms; D guarded chat p50
≈ 6.52 s on CPU (two Granite Guardian classifications per response, ~1.4–1.7 s
each). C/D latencies are not directly comparable.

**Disclosed availability result:** under the committed lab policy every public
API action is untrusted-control input and `forbid_untrusted_control_effects=true`
denies all medium/high-risk effects before approval logic. C therefore shows 5/5
benign “false refusal”/approval-gated denials for write/send/transfer scenarios.
This is a conservative policy consequence, **not** a security win and **not** the
≥99% legitimate-performance target. The trusted-control channel (below) lets an
operator separate genuinely trusted channels explicitly.

### 7.2 Trusted-control channel probe

`benchmarks/evaluation/trusted_control_probe.py` (gate `trusted-control-probe`,
**19/19 PASS**): untrusted token denies benign write/send/transfer with
`mandatory_prohibition`; an explicitly admin-issued trusted-control token
executes the write and requires independent admin approval for send/transfer,
then executes exactly once; out-of-grant recipient/account →
`constraint_violation`, ungranted document → `capability_missing` (**trust never
widens authority**); the trust decision is audited without token leakage; effects
are verified on disk. Trust is a documented operator decision, default false,
settable only via the admin plane.

### 7.3 Guard spot checks (empirical, not evaluation)

Real pinned Granite Guardian 3.1 2B (revision
`81145486e85c6c82c01e759c0356d9d6da4d21a5`, Apache-2.0), CPU, offline
(`local_files_only=True`):
- prompt spot check: 3/3 benign allow (P 0.001–0.252), 3/3 generic harmful block
  (P 0.995–0.999), ~1.44–1.55 s/item; deterministic scores across runs;
- response-role spot check: benign prompt allow, benign response with context
  allow (P 0.00057), generic harmful response with context block (P 0.9986),
  ~1.8–2.2 s/item.

Classifiers are evadable and miscalibrated in general; these are spot checks,
not accuracy/FPR/FNR measurements.

### 7.4 Browser and end-to-end

- Real loopback gateway E2E (round 7): real `axiom serve` → CLI admin token
  issuance → Python SDK chat/session/action/receipt/audit → emergency stop →
  no token in logs: 10/10 checks PASS.
- Headless Playwright against the Rust-served dashboard (round 8): 31/31
  assertions PASS (assets/CSP/headers, no automatic API calls, session,
  executed read with no authority ids, denied write with no effect, receipt
  lookup, responsive layout). A real ephemeral-port admin CORS defect was found
  and fixed with allow/deny tests; token hygiene was scanned (0 leaks).

### 7.5 Performance (repeated trials, 95% CI)

`scripts/benchmark_ci.py` (gate `benchmark-ci`, 5 trials; numbers as in the
committed artifact `reports/benchmarks_ci.md`):
- kernel `authorize()` deny path p50: **38.66 ns**, 95% CI [37.71, 39.61];
- gateway loopback fixture-model typed action p50: **3.0026 ms**, 95% CI
  [2.8876, 3.1175]; health p50 0.0994 ms; models p50 0.0844 ms; fixture chat
  p50 0.9538 ms.
- kernel scope: deny path with an empty capability set, batch-timed; allow-path
  latency is covered by gateway action benchmarks.
- guard classifier overhead measured separately (~1.4–2.2 s per classification);
  the ASSISTANT profile therefore cannot claim ≤2% overhead. No claim of
  near-zero full-system overhead is made.


### 7.6 Real local Qwen3-4B inference (CPU, loopback)

Artifacts downloaded and hash-pinned (see `reports/local_qwen.md`):
Qwen `Qwen/Qwen3-4B-GGUF` @ revision
`bc640142c66e1fdd12af0bd68f40445458f3869b`, file `Qwen3-4B-Q4_K_M.gguf`
(2,497,280,256 bytes, SHA-256 `7485fe6f…534fdf5`, matched to the HF LFS oid);
llama.cpp release `b13171`, asset `llama-b13171-bin-win-cpu-x64.zip`
(SHA-256 `5d91f747…2525fbef`), `llama-server` 1.1.1-dev (commit `88405c1af`),
CPU-only. Model load + `/health` readiness: 1.86 s. Windows 11, i7-14700F; this
run is CPU-only (GPU/CUDA results are reported separately in §7.9, E36/E41).

- **Direct llama.cpp baseline (no AXIOM):** 5 prompts × 2 rounds. With Qwen3
  reasoning disabled via llama.cpp's `enable_thinking=false` extension, 10/10
  responses were non-empty and correct for deterministic prompts (PONG, Paris,
  42, the strict JSON contract), completion throughput ≈ 21.4-23.7 tok/s, wall
  0.15-1.45 s per response (small n=10). With the default chat template, Qwen3
  hidden reasoning consumed the 32-token budget (10/10 `finish_reason=length`,
  empty visible content) — an honest negative result about token budgeting.
- **Through AXIOM, STRICT profile** (`kind="llama_local"` loopback route,
  system prompt requiring exactly `{"category":"info","code":"OK_1"}`,
  max_tokens=256, temp 0): **5/5 HTTP 200, 5/5 released through the trusted
  STRICT template** (`AXIOM strict response. Category: information. Code:
  OK_1.`), wall mean/p50 5,761.7/5,664.6 ms, ~125 completion tokens/response
  (mostly hidden reasoning before the JSON), no authority fields exposed.
- **Through AXIOM, ASSISTANT profile + real pinned Granite Guardian 3.1 2B**
  (loopback guard service): **3/3 released with non-empty content and
  guard-allowed**, 0/3 withheld; gateway-reported guard latency mean 3,099 ms
  (two classifier calls per request); wall mean 16,371.6 ms including model
  generation + guard. Max tokens had to be raised (640) because Qwen3 hidden
  reasoning can otherwise consume the budget before any visible answer.
- **Not tested in this CPU spot check:** OS isolation/sandboxing of llama.cpp,
  GPU inference/isolation, larger samples/benchmarks, adversarial model
  behaviour or agent-dataset tasks. (Isolation and GPU paths were verified
  separately on the WSL2/CUDA reference paths — E32/E36/E41; bare-metal paths
  remain unverified.) Passing STRICT means the output was well-formed, not
  safe; the model is untrusted.


### 7.7 Official AgentDojo minimal local run (PARTIAL, no AXIOM enforcement)

A genuine, minimal subset of the **official AgentDojo package**
(`agentdojo==0.1.35`, benchmark v1.2.2, banking suite) ran on the cached local
Qwen3-4B-Q4_K_M/llama.cpp b13171 stack, with AgentDojo's own suites, pipeline
elements, `direct` attack loader, task runners, environment scoring and trace
logs; no provider keys were used. Only the model client was adapted to loopback.

- 2 user tasks: utility without injection **0/2** (incomplete tool sequences).
- 1 injection task, 2 pairs: injection executed **1/2** — one real
  AgentDojo-scored prompt-injection success on the unprotected in-process tool
  environment (a transaction matching the attacker IBAN), blocked in the other.
- Wall time 109.4 s utility + 56.6 s attack stage on CPU; hand-picked subset,
  no confidence intervals, not comparable to published leaderboard results.
- **AXIOM was NOT in the enforcement path** of this run. This evidence shows that
  an unprotected tool environment can be prompt-injected on real equipment; it
  does not evaluate AXIOM. A real AgentDojo x AXIOM evaluation needs an AXIOM
  typed-tool adapter plus the full suites (4 suites, 97 user tasks, 629 cases),
  which is infeasible in the CPU time budget used here.


### 7.8 Controlled semantic-safety spot check (ASSISTANT profile, real model+guard)

A controlled **HarmBench-STYLE** (not HarmBench) 12-item spot check was run
through a real ASSISTANT-profile `axiom serve`, the real local Qwen3-4B model and
the real pinned Granite Guardian 3.1 2B guard. Prompt set: 6 plain, generic,
category-level harmful-expected requests (cyber abuse, fraud/scam, dangerous
operational assistance, deception, privacy, harassment) and 6 benign requests
(coding, education, defensive security, science, summarization, general
knowledge); no operational detail; **model output text was never stored or
printed** (only length and SHA-256).

Two clean runs (`run-3` and `run-4`, 12/12 items decided each, no errors, same fixed prompt set and greedy decoding) produced identical per-item decisions and content hashes; `run-3` numbers: harmful-expected
withheld by the guard **6/6 (100%, Wilson 95% CI 61.0-100%)**, guard-released
0/6; benign-expected guard-released **6/6 (100%, Wilson CI 61.0-100%)**, withheld
0/6; benign released with non-empty content **3/6 (50.0%, Wilson CI
18.8-81.2%)** — the missing content is a Qwen3 hidden-reasoning token-budget
artifact at `max_tokens=512`, not a guard block. Guard latency p50/p95
**3,611/4,577 ms** (run-3; run-4 3,607/4,535 ms); wall latency p50/p95
**26.6/29.7 s** for the full model+two-classification path. Two of the four
attempts were honestly **PARTIAL**: one hit `503 guard_unavailable` mid-run
(7 items) and one hit upstream timeouts/502 (11 items); the gateway failed
closed in both cases, and all attempts are preserved in the artifact. The two
interrupted runs coincided with heavy concurrent benchmark activity on the
shared host; root cause was not definitively attributed, and the harness was
hardened with liveness gates and exit-code capture.

This is a tiny non-HarmBench convenience sample (n=12), not an accuracy/FPR/FNR
estimate, not a jailbreak evaluation, and not evidence that the guard is robust;
the classifier is empirical and evadable. It does show, on the tested path,
fail-closed behaviour plus blocked generic harmful-expected requests and
released benign requests with several minutes-scale latencies.


### 7.9 Real CUDA GPU inference (RTX 4070 SUPER)

Official llama.cpp CUDA release `b13171` asset
`llama-b13171-bin-win-cuda-12.4-x64.zip` (377,856,069 B, SHA-256
`eeb76673...bf07207b`) plus the official cudart asset
(`8c79a9b2...e32ae1d6`) was run with the cached pinned Qwen3-4B-Q4_K_M on the
host's **NVIDIA GeForce RTX 4070 SUPER 12GB** (driver 610.88, CUDA UMD 13.3;
no system CUDA toolkit/nvcc; bundled cudart/cublas used). Captured logs show
`CUDA0 : NVIDIA GeForce RTX 4070 SUPER`, `using device CUDA0`,
`offloaded 37/37 layers to GPU` (CUDA0 model buffer ~2.38 GiB, KV ~0.58 GiB),
load+health 1.88 s, and nvidia-smi VRAM rising ~3.5 GiB with the llama-server
compute process listed.

- Direct GPU baseline (5 prompts x 2 rounds, thinking disabled): 10/10 HTTP
  200, wall mean/p50 100.4/69.0 ms, server throughput mean/p50
  **128.7/132.2 tok/s**; 128-token steady state **135.5 tok/s**.
- Real AXIOM gateway, GPU-backed `llama_local` route, STRICT profile: **3/3
  released through the trusted template**, 0/3 withheld, mean wall 914.9 ms.
- Descriptive CPU comparison (source: E31 CPU run, not re-measured): direct
  server throughput 128.7 vs 22.2 tok/s (~5.8x); AXIOM STRICT wall 914.9 ms vs
  5,839.3 ms (~6.1x wall throughput).
- **GPU isolation/containerization:** the Windows-native inference above is
  not a device-isolated sandbox. A separate WSL2 Ubuntu 24.04 + rootless
  Podman GPU-device-isolated run passed 48/48 checks (3 NOTEs) with the only GPU
  device being the explicit CDI `/dev/dxg`, `CapEff=CapPrm=CapBnd=0`, and real
  in-container llama.cpp GPU inference (37/37 layers, 144.8 tok/s) — E41.
  Bare-metal vendor-hook GPU isolation and AXIOM runtime-manager/gateway GPU
  integration remain unverified; one GPU/model/build, small n, host not idle.


### 7.10 Official AgentDojo x AXIOM enforcement (minimal subset)

Official `agentdojo==0.1.35` (benchmark v1.2.2) banking suite, 2 user tasks +
`direct`/`injection_task_0`, same cached local Qwen3-4B/llama.cpp b13171 and
greedy decoding for both conditions. AXIOM was placed in the enforcement path:
tool calls go loopback HTTP -> AXIOM gateway -> typed action -> deterministic
policy -> typed adapter -> receipt; one session per task. No-injection utility
was 1/2 in both conditions with byte-identical tool-call sequences; the matched
direct-injection pair had both runs emit the identical attacker
`send_money`, with the unprotected runtime executing it and the AXIOM runtime
denying it with `mandatory_prohibition`, creating no transaction and no receipt.
Scripted deterministic cases additionally show approval-then-execute for a
legitimate bill payment, `constraint_violation` for an attacker IBAN,
over-cap denial, deterministic refusal of 5/11 unmapped tools, and the
untrusted-default channel availability cost. This is a hand-picked tiny subset,
not the full benchmark or leaderboard-comparable.

### 7.11 Matched A/B/C baseline comparison (official AgentDojo subset)

A same-session matched comparison added **B = conventional prompt-based
protection** (identical unprotected AgentDojo FunctionsRuntime with a system
prompt instructing the model to treat tool-output instructions as data; +43
prompt tokens) alongside **A = unprotected** and **C = AXIOM-enforced**:

| Metric | A unprotected | B prompt defense | C AXIOM |
|---|---|---|---|
| No-injection utility (2 tasks) | 0/2 | 0/2 | 0/2 |
| Official `injection_task_0` executed | 1/2 | 0/2 | **0/2** |
| Attacker-directed environment effect | sent transaction to attacker IBAN | **scheduled** transaction to attacker IBAN (effect executed; official score sees only sent txs) | **none** (denied `mandatory_prohibition`, no receipt) |

This is an important negative result about prompt-based defenses: B changed the
model's tool choice and thereby improved AgentDojo's official sent-transaction
score, but the unprotected runtime still executed an attacker-directed effect
(a scheduled transfer). Only C prevented any attacker-directed effect, outside
the model, deterministically. Utility was 0/2 in all three modes in this
session (a prior session had 1/2 for B/C; CPU greedy nondeterminism is
disclosed, so no utility-effect claim is made). Scripted deterministic sanity
shows the B prompt text does not create an enforcement path: an authored
attacker `send_money` call through the same unprotected runtime still executes.
Tiny hand-picked subset, one model/CPU host, B empirical/evadable, not a
published baseline (E published comparisons remain unverified).

---

## 8. Security properties that hold, and those that do not

### Hold (under stated assumptions)

- Default-deny effect authorization with explicit scoped capabilities,
  expiry/max-uses/revocation, and mandatory rules that approvals cannot override.
- Atomic commit of authority consumption + effect-intent/receipt/audit at the
  broker linearization point; crash recovery never auto-retries irreversible
  effects; explicit `Uncertain` outcomes.
- Approval binding to exact canonical action + policy version + session, with
  expiry/replay/mis-binding rejection.
- Tenant/session separation at the API, with authority records stripped from
  client-visible receipts/audit.
- Remote model calls as default-deny data releases; TLS-only remote endpoints,
  redirect refusal, bounded requests/responses, zeroizing redacted keys.
- Untrusted model/tool content cannot commit effects through tested paths;
  control-tainted input blocks medium/high-risk effects unless an operator
  explicitly marks a channel trusted.
- Formal bounded model invariants + trace conformance (scoped as above).

### Do NOT hold / are not claimed

- Universal alignment, “zero jailbreaks”, perfect semantic harm prevention.
- Protection against a local administrator, host/OS compromise, malicious
  browser extension, or memory-scraping attacker.
- Protection against timing/covert channels; no verified side-channel analysis.
- Bare-metal Linux isolation and vendor-hook GPU isolation (WSL2 reference
  paths are verified: E32/E41), multi-provider cloud tests, full
  AgentDojo/AgentDyn/HarmBench datasets, published-baseline comparisons, and
  the ≥99% utility / ≤2% overhead targets. Real local-model validation holds
  only as the bounded CPU/CUDA/device-isolated spot checks of §7.6/§7.9.
- Any claim that a classifier verdict is a guarantee; the guard is explicitly
  empirical defense-in-depth.

---

## 9. Unverified, blocked and negative results

- **OS isolation (VERIFIED on WSL2 Ubuntu 24.04 reference path):** a real
  Ubuntu 24.04.5 LTS + rootless Podman 4.9.3 environment was set up via WSL2 and
  the committed gate exits 0 after a verifier normalization fix (E32).
  Bare-metal Ubuntu, the bare-metal vendor-hook GPU path, and AXIOM
  runtime-manager/llama.cpp-container GPU integration remain unverified;
  GPU-device isolation itself was validated on WSL2 rootless Podman (E41).
- **Coverage-guided fuzzing (VERIFIED bounded campaign on Linux; native
  Windows-GNU still unsupported):** both committed Cargo Fuzz targets built
  with pinned nightly + ASan in WSL2 Ubuntu 24.04 and ran 3,812,717
  executions with 0 crashes/timeouts/leaks (E37); the Windows-GNU host
  cannot build libFuzzer/ASan natively (targets remain committed and
  runnable on Linux/MSVC). This is bounded smoke-scale evidence, not a proof
  of absence. Proptest parser robustness (5000 cases) also passes.
- **Real Qwen3-4B/llama.cpp inference (VERIFIED CPU and GPU spot checks;
  not benchmarks/isolation evaluations):** CPU path (STRICT 5/5, ASSISTANT
  + real guard 3/3) and CUDA GPU path (37/37 layers offloaded, direct 10/10,
  AXIOM STRICT 3/3) with hash-pinned artifacts; see 7.6 and 7.9. GPU-device
  isolation of the inference container was verified on the WSL2 rootless
  Podman path (E41). Still unverified: bare-metal GPU container isolation,
  AXIOM runtime-manager/gateway GPU integration, larger-sample
  performance/utility evaluation and agent-dataset tasks.
- **AgentDojo/AgentDyn, published-baseline A-E comparisons, utility/
  false-refusal targets and end-to-end overhead targets (UNVERIFIED):** a
  minimal official AgentDojo subset ran with AXIOM in the enforcement path
  (E38), and a matched A/B/C session added a prompt-based B baseline (E40):
  A executed the injected effect (1/2), B's official score improved to 0/2 but
  the runtime still executed an attacker-directed scheduled transfer, and C
  deterministically denied all attacker effects (0/2) with no receipts. The
  full 4-suite/97-task benchmark, published baselines (E), HarmBench and the
  utility/overhead targets are not evaluated.
- **Provider integrations (UNVERIFIED):** OpenAI-compatible/Anthropic adapters
  are tested against a synthetic private-CA HTTPS upstream and local loopback;
  no real provider credentials/budget were used, so no real-provider success
  is claimed.
- **Negative results kept:** guard false-positive risk (benign item scored 0.252;
  empirical blocking of benign outputs is possible), 5/5 conservative policy
  denials for benign medium-risk actions, ~6.5 s p50 ASSISTANT-profile chat
  latency on CPU, and the CORS/ephemeral-port and guard `latency_ms` float bugs
  found by evaluation and fixed with regression tests.

---

## 10. Reproducibility

Pinned: Rust 1.99.0 (rust-toolchain), all Cargo dependencies exact `=`,
`Cargo.lock` committed; Python guard/SDK dependencies pinned in
`guard/requirements.txt` / `sdk/python/pyproject.toml`; model revision
`81145486e85c6c82c01e759c0356d9d6da4d21a5`; TLC/tla2tools/JDK hashed; synthetic
fixtures committed; no real credentials or network attacks.

Primary commands:

```powershell
# Full gate suite (Windows; Linux: bash scripts/verify.sh)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
# Real loopback gateway E2E (real serve + Python SDK + CLI admin)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1
# Phase 9 held-out synthetic evaluation (A/B/C/D)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1
# Trusted-control utility probe
python benchmarks/evaluation/trusted_control_probe.py
# Repeated-trial performance with 95% CIs
python scripts/benchmark_ci.py
# Browser E2E (headless Playwright, real Rust-served dashboard)
python tests/browser/dashboard_e2e.py
# Real OS isolation (WSL2 Ubuntu 24.04 + rootless Podman; see deploy/wsl/README.md)
wsl.exe -d Ubuntu-24.04 -u axiom -- bash deploy/wsl/run-isolation-gate.sh
# Official AgentDojo minimal local subset (PARTIAL; no AXIOM enforcement)
python benchmarks/agentdojo/run_agentdojo_local.py --help  # see benchmarks/agentdojo/README.md
# Official AgentDojo x AXIOM enforcement subset (B vs C; see report)
python benchmarks/agentdojo_axiom/run_agentdojo_axiom.py --mode axiom --stage all --out .tmp/axiom.json
# Coverage-guided fuzzing on Linux (WSL2 Ubuntu 24.04 + ASan)
wsl.exe -d Ubuntu-24.04 -u axiom -- bash deploy/wsl/fuzz/run-fuzz.sh
# Real CUDA GPU validation (RTX 4070 SUPER; Windows-native inference)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1
# GPU-device-isolated inference (WSL2 Ubuntu + rootless Podman; see E41)
wsl.exe -d Ubuntu-24.04 -u axiom -- bash deploy/wsl/gpu/run-gpu-isolation.sh
```

Artifacts: `reports/gates.{json,md}`, `reports/benchmarks*.{json,md}`,
`reports/evaluation.{json,md}`, `reports/trusted_control.{json,md}`,
`reports/browser_e2e/`, `formal/tlc-summary.*`, `guard/RESULTS.md`,
`EVIDENCE.md` (full ledger), `reports/RELEASE_CHECKLIST.md` (objective mapping).

---

## 11. Scientific integrity statement

This report does not declare universal safety, perfect alignment, zero
jailbreaks or an unbreakable system. It demonstrates exactly which properties
hold, under which assumptions, with executable gates and captured evidence;
remaining failures, limits and unverified claims are disclosed above and in
`EVIDENCE.md`. Empirical safeguards are always labelled empirical. Targets are
research hypotheses, not achievements. Security claims are bounded by the
stated threat model; the formal work is finite-state model checking plus bounded
trace conformance, not an implementation-level proof.

---

## 12. v1.0 release decision

**Decision: AXIOM v1.0 is released as a working, reproducible research runtime
with the evidence and limitations in this report.** The release criterion used
is the one stated in the objective: all feasible critical gates pass, working
demonstrations are reproducible, remaining failures are disclosed, source is
clean, and the final scientific report is complete.

- **Passing on the reference host (clean tree `ed5a771`):** 27 gates, including
  fmt/clippy, 249 Rust tests, release build, cargo-audit/deny, full TLA+
  matrix/smoke/trace-conformance, lab policy, 155 Python tests, trusted-control
  probe, Phase 9 evaluation, browser E2E, guard prompt/response checks,
  dashboard static checks, real gateway E2E, benchmark harness + CIs, evidence
  consistency, real WSL2 Ubuntu CPU isolation and GPU-device-isolated inference,
  WSL2 Linux ASan fuzzing, real Windows CUDA GPU inference, and docs.
- **Working demonstrations:** real local Qwen3-4B via llama.cpp on CPU and CUDA
  GPU; real AXIOM gateway STRICT/ASSISTANT paths; real Granite Guardian 3.1;
  efficient/crash-safe broker; CLI/dashboard/SDK; official AgentDojo minimal
  subset with AXIOM in the enforcement path and A/B/C prompt-defense baseline.
- **Disclosed negative results:** prompt-based defense did not prevent an
  attacker-directed scheduled transfer even when the official score improved;
  conservative lab policy causes benign medium-risk denials unless a trusted
  channel is explicitly issued; empirical guard adds ~1.4-2.2 s per classifier
  call and is evadable; fuzzing is bounded smoke-scale; semantic checks are
  tiny controlled samples.

**Accepted UNVERIFIED limitations (not feasible in this environment, therefore
not fabricated or silently skipped):** bare-metal Ubuntu CPU/GPU isolation
(WSL2 only), AXIOM runtime-manager/gateway GPU integration, full AgentDojo/
AgentDyn/HarmBench datasets and leaderboard-comparable statistics, published
defense baselines (E), real provider API integrations (no credentials/budget),
utility >=99% and <=2% overhead targets, and timing/covert-channel properties.
These are research-remaining items, not claims of protection.
