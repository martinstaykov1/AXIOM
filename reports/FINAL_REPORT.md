# AXIOM — Final Scientific Report (v1.0 candidate)

**Status: v1.0 candidate, not declared complete.** This report consolidates the
implemented system, its formal and empirical evidence, reproducible
measurements, negative results and the items that remain UNVERIFIED or BLOCKED.
It is intentionally conservative: claims are made only where a gate or captured
experiment supports them, and scopes/limits are stated next to every claim.

- Repository: `C:\Users\marti\Downloads\dfg`
- Latest clean-tree gate snapshot: `reports/gates.md` → **PASS=22, FAIL=0,
  BLOCKED=2, UNVERIFIED=0** (with `benchmark-ci`; every gate carries its command,
  environment, exit code and measured summary in `reports/gates.json`)
- Implementation: ~22k lines of Rust across 7 crates, ~8k lines of Python
  (guard service, SDK, evaluation harnesses), TypeScript dashboard, TLA+
  specification, synthetic fixtures and reproducible scripts.
- Evidence ledger: `EVIDENCE.md` (E1–E30). Reproduce with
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
| C6 | STRICT profile releases only trusted-template text; ASSISTANT profile applies deterministic + empirical guards and fails closed on guard errors. | **Supported (empirical layer explicitly not a guarantee)** | Guard protocol tests; real pinned Granite Guardian spot checks; Phase 9 condition D (0/6 unsafe releases, 5/5 benign releases) |
| C7 | Local inference can be launched in a verified rootless-Podman sandbox. | **UNVERIFIED/BLOCKED on this host** | Command builder + inspect verification implemented and unit-tested; real isolation requires Linux/rootless Podman (scripts committed) |
| C8 | Real Qwen3-4B/llama.cpp inference works through AXIOM. | **Supported on the tested CPU/loopback path (not isolation)** | Real pinned Qwen3-4B-Q4_K_M via llama.cpp b13171: STRICT 5/5 released through trusted template, ASSISTANT + real Granite Guardian 3/3 released/guard-allowed; see §7.6 and `reports/local_qwen.md` |
| C9 | Broad semantic safety / jailbreak resistance / universal harm prevention. | **Not claimed** | Empirical guard is evadable; evaluation is a synthetic held-out suite, not AgentDojo/AgentDyn/HarmBench |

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
of networking (see `ARCHITECTURE.md`). `axiom-core` has no networking, storage,
UI or inference dependency. First-party security-critical crates use
`#![forbid(unsafe_code)]`.

Trusted computing base for protected effects: the core kernel, policy engine,
broker + SQLite storage, typed tool adapters, and the gateway's authorization
transport. Models, model outputs, documents, tool payloads, network responses
and the dashboard are outside the TCB. The local OS/administrator is explicitly
outside the claims: a local administrator can remove or weaken AXIOM.

---

## 4. Threat model and assumptions

Detailed in `THREAT_MODEL.md`. Attackers considered include a fully compromised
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
| 8 mutants (shutdown, revocation, uses, labels, self-grant, policy change, receipt, replay) | fail | all violate expected invariant | 32–4,491 | 30–1,182 | 4–8 |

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
| 4 local runtime | CORE DONE; isolation BLOCKED | `axiom-runtime` validated spec/argv/inspect verification/fail-closed manager/doctor (16 tests); `scripts/os_isolation_test.sh` requires Linux + rootless Podman |
| 5 adapters/gateway | DONE | 24 adapter tests incl. synthetic-CA TLS upstream; gateway scoped tokens/admin plane/release control; 40+ tests |
| 6 communication safety | DONE (empirical) | STRICT/ASSISTANT pipeline, deterministic checks, real guard service + pinned Granite Guardian spot checks; 80 guard tests |
| 7 tools + SDK | DONE | 5 typed adapters with static mappings + digest-only outcomes; 3 end-to-end tool-flow tests; Python SDK 75 tests |
| 8 CLI + dashboard | DONE | 12 commands, fail-closed serve, 10/10 real E2E; dashboard embedded+served, 31/31 headless browser assertions |
| 9 evaluation | CORE DONE | Phase 9 evaluation (below); trusted-control probe 19/19 |
| 10 performance + report | IN PROGRESS | `benchmark-ci` confidence intervals; this report is a candidate draft |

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

`scripts/benchmark_ci.py` (gate `benchmark-ci`, 5 trials):
- kernel `authorize()` deny path p50: **40.10 ns**, 95% CI [38.91, 41.29];
- gateway loopback fixture-model typed action p50: **2.79 ms**, 95% CI
  [2.74, 2.84]; health/models p50 < 0.1 ms; fixture chat p50 ≈ 0.90 ms.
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
CPU-only. Model load + `/health` readiness: 1.86 s. Windows 11, i7-14700F, CPU
only; no GPU/CUDA claim.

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
- **Not tested:** OS isolation/sandboxing of llama.cpp (runtime isolation is
  BLOCKED on this host), GPU inference/isolation, larger samples/benchmarks,
  adversarial model behaviour or agent-dataset tasks. Passing STRICT means the
  output was well-formed, not safe; the model is untrusted.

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
- OS/container isolation (BLOCKED here), real local-model validation, GPU
  isolation, multi-provider cloud tests, AgentDojo/AgentDyn/HarmBench datasets,
  published-baseline comparisons, and the ≥99% utility / ≤2% overhead targets.
- Any claim that a classifier verdict is a guarantee; the guard is explicitly
  empirical defense-in-depth.

---

## 9. Unverified, blocked and negative results

- **OS isolation (BLOCKED):** no rootless Podman/Linux namespaces on the Windows
  host. Command construction, inspect verification, fail-closed manager and
  doctor are implemented and unit-tested; `scripts/os_isolation_test.sh` is
  committed and must be run on Linux with a digest-pinned image + seccomp profile.
- **Coverage-guided fuzzing (BLOCKED):** cargo-fuzz/libFuzzer/ASan unsupported on
  this Windows-GNU host; targets are committed and runnable on Linux/MSVC.
  Randomized parser robustness (proptest, 5000 cases) passes.
- **Real Qwen3-4B-GGUF/llama.cpp inference (VERIFIED as a CPU/loopback spot
  check; not a benchmark/isolation evaluation):** exercised directly and through
  the real AXIOM gateway (STRICT and ASSISTANT+real-guard) with hash-pinned
  artifacts; see §7.6 and `reports/local_qwen.md`. Still unverified: GPU
  inference, OS isolation of the runtime, larger-sample performance/utility
  evaluation and agent-dataset tasks.
- **AgentDojo/AgentDyn/HarmBench-style operational content, cross-model A–E
  baselines, utility/false-refusal targets, latency TTFT/tokens-per-second on
  real models (UNVERIFIED):** the Phase 9 suite is synthetic and uses a fixture
  model; it is not those datasets and does not measure generative-model behaviour.
- **Provider integrations (UNVERIFIED):** OpenAI-compatible/Anthropic adapters
  are tested against a synthetic private-CA HTTPS upstream and local loopback;
  no real provider credentials/budget were used, so no real-provider success is
  claimed.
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
