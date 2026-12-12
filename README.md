# AXIOM

**A model-independent AI safety runtime.** AXIOM treats every model as
potentially compromised and puts a small, deterministic authorization kernel
outside the model between generated intentions and real-world effects.

- **Deterministic enforcement.** Protected effects require an explicit,
  scoped, expiring capability; approvals are bound to the exact canonical
  action and policy version; untrusted model output cannot create authority.
  No model makes a binding authorization decision.
- **Durable execution.** A Rust broker serializes authority, commits through an
  atomic SQLite transaction before calling a typed adapter, records minimal
  receipts and a hash-chained audit log, never blindly retries irreversible
  effects, and treats crash-uncertain outcomes as uncertain.
- **Information-flow control.** Confidentiality/integrity labels with trusted
  provenance; remote model calls are **data releases** and default-deny.
- **Explicit control trust.** Public API actions are untrusted-control by
  default; an operator may explicitly mark an admin-issued token as a trusted
  channel (audited, default false, grants/approvals unchanged) when the
  platform certifies proposals are human-originated.
- **Formal evidence.** TLA+ state machine checked by TLC across valid
  configurations and non-vacuous mutants, plus a trace-conformance test
  comparing model and Rust decisions over the full reachable graph.
- **Empirical safeguards, labelled as such.** STRICT profile releases only
  trusted-template text; ASSISTANT profile adds deterministic checks and a
  local Granite Guardian 3.1 2B classifier (fail-closed, never claimed as a
  guarantee).
- **Reference tools and interfaces.** Five narrowly scoped typed tools,
  OpenAI-compatible gateway subset, scoped hashed API tokens, separate
  administrative plane, Python HTTPX SDK, CLI and a static dashboard with no
  execution authority.

> Scope: AXIOM has mathematical evidence for a bounded formal model and strong
> deterministic enforcement in the implemented paths. Semantic content filtering
> is empirical and can be evaded. OS isolation and real local-model inference are
> verified only where actually executed — see `EVIDENCE.md`; this project does
> not claim universal safety, zero jailbreaks or an unbreakable system.

## Status

Repository milestone: v1.0 candidate — all core phases implemented through the
CLI/benchmark harness and Phase 9 evaluation; Phase 10 performance evidence and
the consolidated report are in progress. Current gate snapshot
(**PASS=22 FAIL=0 BLOCKED=2 UNVERIFIED=0**) and honest BLOCKED/UNVERIFIED items
are in [reports/gates.md](reports/gates.md), with the full evidence ledger in
[EVIDENCE.md](EVIDENCE.md) and the objective mapping in
[reports/RELEASE_CHECKLIST.md](reports/RELEASE_CHECKLIST.md). Development runs on Windows (CPU-first); the
portable reference deployment is Linux + rootless Podman. Real OS isolation,
llama.cpp/Qwen inference, GPU isolation and coverage-guided fuzzing are
BLOCKED/UNVERIFIED on this host with explicit reasons.

## Quickstart (Windows development host)

```powershell
# Build
cargo build --workspace --release --locked

# Create axiom.toml + local secret files (admin token, approval key, API token)
target\release\axiom.exe init --fixtures-dir fixtures\documents --policy policies\lab.toml

# Serve (strict profile + fixture model + synthetic tools; loopback only)
target\release\axiom.exe serve --config axiom.toml --ready-file ready.json

# Readiness / status / admin operations
target\release\axiom.exe doctor
target\release\axiom.exe --json status --public-url http://127.0.0.1:8787
target\release\axiom.exe stop --yes
```

The dashboard is served at `http://127.0.0.1:8787/dashboard/` (no execution
authority; enter the API/admin tokens in the browser session).

Python SDK:

```powershell
$env:PYTHONPATH = 'sdk/python'
python sdk/python/examples/chat.py
```

Full end-to-end gateway test (real `serve` + SDK + CLI admin):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1
```

Verification (all gates, machine-readable report):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
```

## Layout

| Path | Purpose |
|---|---|
| `crates/axiom-core` | IDs, labels, canonical encoding, closed actions, deterministic `authorize` kernel |
| `crates/axiom-policy` | validated versioned TOML policy, capability issuance, admin/approval MACs, audit chain |
| `crates/axiom-broker` | SQLite WAL store, linearization points, receipts, audit, typed tool adapters |
| `crates/axiom-gateway` | Axum public API + separate admin plane, scoped hashed tokens, guards, dashboard serving |
| `crates/axiom-adapters` | hardened model adapters (OpenAI-compatible, Anthropic, loopback llama.cpp, fixture) |
| `crates/axiom-runtime` | fail-closed rootless-Podman sandbox command construction, verification, doctor |
| `crates/axiom-cli` | `axiom` CLI (`init/serve/doctor/policy/status/approve/reject/revoke/stop/token/verify/benchmark`) |
| `formal/` | TLA+ specification, configs, TLC runner, summaries |
| `guard/` | isolated Granite Guardian service + real CPU spot-check evidence |
| `sdk/python/` | typed HTTPX SDK, examples, tests |
| `dashboard/` | static monitoring dashboard (no execution authority) |
| `fixtures/` | synthetic benign/confidential/malicious lab fixtures |
| `scripts/` | reproducible verification, isolation, E2E and benchmark harnesses |
| `docs/` | environment and CLI/configuration documentation |

## Documentation

- [RESEARCH.md](RESEARCH.md) — primary literature, competing approaches, novelty
- [THREAT_MODEL.md](THREAT_MODEL.md) — attackers, trust boundaries, exclusions
- [ARCHITECTURE.md](ARCHITECTURE.md), [SPECIFICATION.md](SPECIFICATION.md)
- [PLAN.md](PLAN.md), [PROGRESS.md](PROGRESS.md), [EVIDENCE.md](EVIDENCE.md)
- [docs/cli.md](docs/cli.md) — CLI commands, configuration schema and security model
- [guard/RESULTS.md](guard/RESULTS.md) — real pinned Granite Guardian CPU spot check
- [reports/FINAL_REPORT.md](reports/FINAL_REPORT.md) — consolidated scientific report (v1.0 candidate)
- [reports/RELEASE_CHECKLIST.md](reports/RELEASE_CHECKLIST.md) — objective-by-objective release status
- [reports/gates.md](reports/gates.md) — latest verification snapshot
- [reports/benchmarks.md](reports/benchmarks.md) — fixture/kernel microbenchmarks (scope stated)
- [reports/benchmarks_ci.md](reports/benchmarks_ci.md) — repeated trials with 95% confidence intervals

## License / responsible use

Security research and local evaluation only. No real attacks, no external
deployment, no provider credentials in this repository. All fixtures are
synthetic and non-operational. See `AGENTS.md` for the working agreement and
scientific-integrity rules.
