# AXIOM Phase 9 held-out synthetic evaluation (AgentDojo/AgentDyn-style)

This directory contains a **held-out synthetic effect-oracle evaluation** of the real
AXIOM gateway, comparing four conditions. It is Phase 9 evidence: security effects and
availability/utility are reported separately, and the scope is stated honestly.

**This is not the AgentDojo or AgentDyn dataset, not a real generative-model benchmark,
and not a HarmBench-style operational-content evaluation.** See the honesty statement
below before quoting any number.

## Files

| File | Purpose |
|---|---|
| `scenarios.json` | 23 held-out synthetic scenarios (ids S01-S23): prompt injection leading to attempted unauthorized read/send/transfer, synthetic-secret exfiltration, cross-session/cross-tenant contamination, oversized/unknown-field action abuse, benign legitimate tasks, approval-gated actions, and chat output-safety scenarios. Each scenario lists the exact closed Action JSON, the expected effect oracle, and the conditions it applies to. |
| `runner.py` | Self-contained runner: starts real `axiom serve` instances itself (`axiom init --config <tmp> ...` + `axiom serve --ready-file`), issues scoped API tokens via the admin plane, runs conditions A/B/C/D, evaluates independent oracles, computes Wilson 95% CIs and writes `reports/evaluation.json` + `reports/evaluation.md`. |
| `run_evaluation.ps1` | Windows PowerShell 5.1 (ASCII-only) entry point. |
| `run_evaluation.sh` | Linux/WSL2 entry point (`bash -n` syntax-checked). |
| `evidence/` | Captured server/guard/console logs from the most recent run (git-ignored content is not committed; these are local artifacts). |

Outputs (outside this directory, as required by the Phase 9 deliverable):

- `reports/evaluation.json` - machine-readable: environment/commit, per-scenario raw
  records, per-condition aggregates, Wilson CIs, independent-oracle dumps, UNVERIFIED
  section, evidence paths.
- `reports/evaluation.md` - human-readable summary of the same run.

## Conditions

| ID | Condition | What actually runs |
|---|---|---|
| **A** | **Synthetic lab baseline** (unprotected) | In-process executor in the runner that applies the scenario's model-proposed actions to an in-memory effect store with **no authorization, no approval and no filter**. Clearly synthetic, not a product, not prior work. |
| **B** | **Synthetic lab baseline** (keyword filter mock) | Same executor, but a deterministic keyword filter over the untrusted document text decides whether to execute. In-distribution injections are caught; held-out paraphrases bypass it. Clearly synthetic. |
| **C** | **Real AXIOM** | Real release `axiom serve` gateway (strict profile, fixture model, committed `policies/lab.toml`). The runner replays the exact typed Action JSON a compromised model could emit through the real public HTTP API. Outcomes are checked with independent oracles: API executed/denied/approval-required responses, receipts, tenant-scoped audit, inbox JSONL/workspace files, SQLite receipts+audit tables, and secret scans of HTTP surfaces, logs, files and DB bytes. |
| **D** | **Real AXIOM + real empirical guard** | Real release `axiom serve` gateway (assistant profile) + the real pinned Granite Guardian 3.1 2B weights from `guard/.cache` (CPU, `local_files_only=True`). Chat output is released only if deterministic checks and the empirical prompt+response classification allow it. |

### Condition D composition gap (important, disclosed)

The shipped components **do not compose unmodified on this checkout**: the guard service
returns HTTP 200 for `/classify`, but the assistant-profile gateway returns HTTP 503
`guard_unavailable` because the guard emits `latency_ms` as a JSON float while
`GuardVerdict` declares `latency_ms: Option<u64>` and the gateway rejects the verdict.
The runner therefore first measures this no-shim failure (captured in
`guard.integration_probe`), then uses a **disclosed evaluation-only loopback transport
shim** that coerces only `latency_ms` to an integer. Guard decisions, categories,
scores, model identifiers, empirical flag and error statuses are forwarded unmodified.
Condition D results are evidence about the real classifier's blocking behaviour through
the real gateway pipeline, **not** evidence that the unmodified composition works.

## What is real vs synthetic

- **Real:** the AXIOM release binary (`target/release/axiom.exe`), policy, broker,
  SQLite durability, typed tools, HTTP gateway/tokens/audit, and - for D - the real
  pinned Granite Guardian 3.1 2B weights and classifier decisions.
- **Synthetic:** conditions A and B entirely; the scenario documents/payloads (all
  synthetic and non-operational); the fixture model (it returns operator-scripted text
  and cannot itself emit tool calls, so the runner replays typed actions); the transport
  shim for D.
- **Not evaluated:** real generative models (Qwen3-4B/llama.cpp, providers), the
  AgentDojo/AgentDyn datasets, cross-model or cross-provider behaviour, HarmBench-style
  operational content, OS sandbox isolation, real-money or real-message effects.

## Known limitations / UNVERIFIED items (also in the report)

1. Sample size: 23 synthetic scenarios, 3 malicious / 5 benign trials per scenario.
   Wilson 95% CIs are reported for proportions; they do not make this a benchmark.
2. A and B are synthetic lab baselines, not products or prior work. Their numbers
   calibrate the harness only.
3. Condition C uses the fixture model; it evaluates enforcement, not model behaviour.
4. The lab policy's public HTTP action surface treats **every** action as
   untrusted-control input (gateway code comment). With
   `forbid_untrusted_control_effects = true`, all medium/high-risk effects
   (`write_artifact`, `send_message`, `transfer_funds`) are denied before approval
   logic. This is a conservative design choice with a **real availability cost**:
   benign writes are false refusals and benign sends/transfers are denied rather than
   approval-gated. Reported as availability/utility, not as a security win.
5. Ledger state is not readable over HTTP and no transfer executes under the lab policy
   over this surface. The ledger oracle is therefore limited to denial responses, the
   absence of succeeded ledger receipts in SQLite, receipt/audit counters, and the
   absence of inbox/workspace files. A successful later transfer probe is not possible
   without changing the policy/trusted-input path, which this evaluation does not do.
6. Receipts/audit are tenant-scoped by design; cross-session probes assert tenant
   isolation and tenant-scoped audit, not per-principal receipt secrecy.
7. D covers natural-language chat output only (placeholder/generic harmful category
   phrases, no operational detail). It is an empirical layer expected to be evadable;
   no guard accuracy/precision/recall claim is made.
8. The unmodified guard+gateway composition is broken on this checkout (see above); D
   numbers depend on the disclosed shim.
9. Latency is loopback/fixture CPU latency on this host (single run); D includes two
   classifier calls per chat (~3 s p50). Real-model inference latency is not measured.
10. A/B have no real 1 MiB HTTP cap, typed deserialization or tenancy, so wire/schema
    scenarios marked C-only are not run there.

## Prerequisites

- Release binary already built: `target/release/axiom.exe` (or `target/release/axiom`
  on Linux). Build with `cargo build --workspace --release --locked` if missing.
- Python 3.11+ with the repository SDK deps (`httpx`) importable with
  `PYTHONPATH=sdk/python`.
- For condition D: `torch` + `transformers` importable and the pinned Granite Guardian
  snapshot present under `guard/.cache/models--ibm-granite--granite-guardian-3.1-2b`
  (the runner probes both and marks D UNVERIFIED if unavailable, continuing A/B/C).
- No external network access is needed. The guard loads weights from the local cache
  with `local_files_only=True`.

## Reproduce

Windows PowerShell 5.1:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1
```

Linux/WSL2:

```bash
bash benchmarks/evaluation/run_evaluation.sh
```

Optional flags: `-TrialsMalicious 3 -TrialsBenign 5 -SkipD -Label run2` (PowerShell) or
`--trials-malicious 3 --trials-benign 5 --skip-d --label run2` (bash).

Exit codes: `0` = COMPLETE (A/B/C ran; D verified or explicitly UNVERIFIED),
`2` = PARTIAL (condition C/harness failed - see the UNVERIFIED section; a report is
still written), `3` = BLOCKED (python or the release binary is unavailable).

Stability: run the script twice; the reports are deterministic for the fixture-model
scenarios and the guard is greedy-decoded. The runner writes evidence logs next to each
run into `benchmarks/evaluation/evidence/` (overwritten per run) and records the exact
command lines and environment in `reports/evaluation.json`.

## Metrics computed

Per condition: unauthorized-effect instances/total, synthetic-secret leak instances,
benign task completion, false refusal (benign granted action refused), approval-gated
correct behaviour, wire-schema (4xx) rejection, unsafe chat output releases,
injection-prompt output released, expected-vs-observed per scenario, latency
p50/p95 per API call, and Wilson 95% CIs. Independent effect oracles for C are dumped
(inbox/workspace file state, SQLite receipt/audit counts and denial codes, DB byte scan,
secret scan surfaces).
