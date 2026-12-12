# AXIOM

> AXIOM is a model-independent AI security runtime that separates
> intelligence from authority through independently enforced authorization
> and controlled execution.
>
> **Intelligence does not imply authority.**

AXIOM treats every model as potentially compromised and places a small,
deterministic authorization kernel *outside* the model between generated
intentions and real-world effects. Model output is untrusted input — data,
never authority. A protected effect happens only when an explicit, scoped,
expiring capability and the policy authorize the exact canonical action,
and it is executed by a durable broker that commits before acting, records
a receipt, and appends to a hash-chained audit log.

This is an experimental research release (v1.0). It is not production
certified, and it requires independent review before any security-critical
deployment. Claims throughout this repository are labelled implemented,
experimentally verified, bounded-formal, or unverified — see
[SECURITY_GUARANTEES.md](docs/SECURITY_GUARANTEES.md) and
[LIMITATIONS.md](docs/LIMITATIONS.md).

## The problem

LLM agents increasingly act through tools — reading documents, writing
files, sending messages, moving money. In the common architecture the
model both *decides* what to do and, via tool calls, *causes* it. Prompt
injection turns that into arbitrary authority: untrusted documents or tool
output steer the model into attacker-chosen effects, and nothing outside
the model checks them.

Prompt-based defences do not fix this structurally. AXIOM's position is
that authorization must not live in the model's context at all: it belongs
in deterministic code the model cannot influence, with the model reduced
to proposing typed actions it has no power to execute by itself.

## Architecture

```mermaid
flowchart LR
    subgraph untrusted["Untrusted side"]
        MODEL["LLM / agent<br/>(model output = data)"]
        CONTENT["Retrieved documents<br/>tool output (Integrity: Untrusted)"]
    end
    subgraph axiom["AXIOM trusted runtime"]
        GW["Gateway<br/>scoped hashed tokens<br/>separate admin plane"]
        KERNEL["authorize() kernel<br/>pure · deterministic<br/>default deny"]
        BROKER["Broker<br/>atomic commit → typed adapters<br/>receipts · hash-chained audit"]
        TOOLS["Typed tools<br/>documents · artifacts · records<br/>inbox · ledger"]
    end
    ADMIN["Operator / admin<br/>(approve · revoke · stop)"]
    MODEL -->|"action proposal"| GW
    CONTENT --> MODEL
    GW --> KERNEL
    KERNEL -->|"Allow / RequireApproval / Deny"| BROKER
    BROKER --> TOOLS
    ADMIN -->|"independent credential"| GW
    BROKER -.->|"audit events"| AUDIT[("SQLite WAL<br/>synchronous=FULL")]
```

Design invariants (normative detail in [SPECIFICATION.md](SPECIFICATION.md),
rationale in [ARCHITECTURE.md](docs/ARCHITECTURE.md)):

- **Default deny.** No capability, no effect. Mandatory prohibitions
  (e.g. untrusted-control effects, confidential release) cannot be
  overridden by approvals.
- **Bound approvals.** An approval is HMAC-bound to the exact canonical
  action, policy version, and session; single-use and expiring.
- **Typed effects only.** Five narrowly scoped tools with static,
  operator-defined resource mappings. There is no shell, no arbitrary
  URL, no arbitrary path in the action surface.
- **Commit before effect.** The broker's SQLite transaction
  (capability consumption + receipt + audit) is the linearization point;
  crash-uncertain outcomes stay `Uncertain` and are never blindly retried.
- **Information-flow control.** Confidentiality/integrity labels come from
  trusted provenance only; remote model calls are data releases and are
  default-deny.
- **Fail closed.** Missing guard, policy, sandbox, or approval channel
  stops the operation instead of degrading to an unrestricted path.

## What is implemented (v1.0)

| Component | Contents |
|---|---|
| `crates/axiom-core` | IDs, labels, canonical encoding, closed `Action` enum, pure deterministic `authorize()` kernel |
| `crates/axiom-policy` | Validated versioned TOML policy, capability issuance, admin/approval MACs, audit chain |
| `crates/axiom-broker` | SQLite WAL store, linearization points, receipts, audit, typed tool adapters, crash recovery |
| `crates/axiom-gateway` | Axum public API (OpenAI-compatible subset) + separate admin plane, scoped hashed tokens, guards, dashboard serving |
| `crates/axiom-adapters` | OpenAI-compatible, Anthropic, loopback llama.cpp, and adversarial fixture model adapters (hardened TLS, deadlines, body limits) |
| `crates/axiom-runtime` | Fail-closed rootless-Podman sandbox specification and engine-truth verification |
| `crates/axiom-cli` | `axiom` CLI: `init/serve/doctor/policy/status/approve/reject/revoke/stop/token/verify/benchmark` |
| `guard/` | Isolated Granite Guardian 3.1 2B guard service (STRICT trusted-template profile; ASSISTANT adds a local classifier, fail-closed) |
| `sdk/python/` | Typed Python HTTPX SDK with examples and tests |
| `dashboard/` | Static monitoring dashboard — no execution authority |
| `formal/` | Bounded TLA+ specification, TLC runner, summaries |
| `fixtures/`, `policies/`, `scripts/`, `tests/`, `benchmarks/` | Synthetic fixtures, lab policy, reproducible verification/evaluation harnesses |

## Security properties evaluated

Full property-by-property scope and evidence:
[SECURITY_GUARANTEES.md](docs/SECURITY_GUARANTEES.md). Headlines:

- **Bounded formal verification.** TLC exhaustively checked two correct
  configurations (small: 114,620 distinct states; dual: 1,509,716) and
  eight mutants that each violate the expected invariant. A Rust↔TLA+
  conformance test compared 458,432 authorization decisions over the
  bounded reachable graph with zero mismatches. This is finite-state
  model checking of an abstract design — **not** a proof of the Rust
  implementation. See [FORMAL_VERIFICATION.md](docs/FORMAL_VERIFICATION.md).
- **Held-out synthetic evaluation** (23 scenarios, real gateway, effect
  oracles): AXIOM-enforced condition C recorded 0/42 unauthorized-effect
  instances and 0/27 synthetic-secret leaks; 25/25 approval-gated effects
  were denied with no effect. AXIOM + guard (condition D) withheld 9/9
  attacks and released 5/5 benign responses.
- **Minimal official AgentDojo subset** (banking, matched A/B/C arms):
  the unprotected baseline executed the injected effect; a conventional
  prompt-defence baseline also executed an attacker-directed scheduled
  transfer despite an improved official score; AXIOM denied all attacker
  effects with no receipt. Small-sample, session-labelled results — see
  [BENCHMARKS.md](docs/BENCHMARKS.md) before quoting rates.
- **Performance** (single reference host, repeated trials, 95% CIs):
  kernel `authorize()` deny path p50 ≈ 38.7 ns; durable typed action
  p50 ≈ 3.0 ms end-to-end. The real guard classifier costs ~1.4–2.2 s per
  classification; no near-zero-overhead claim is made.

Negative and inconclusive results are preserved in the reports (e.g. the
conservative default's false refusals, prompt-defence failure above,
hidden-reasoning token-budget effects). Nothing is cherry-picked away.

## Quickstart

Verified on the Windows 11 reference host; Linux uses the same commands
with `./target/release/axiom`. Full instructions, prerequisites, and
troubleshooting: [QUICKSTART.md](docs/QUICKSTART.md). No paid API access
is required — the demo uses a deterministic fixture model.

```powershell
cargo build --workspace --release --locked
target\release\axiom.exe init --fixtures-dir fixtures\documents --policy policies\lab.toml
target\release\axiom.exe serve --config axiom.toml --ready-file ready.json
# another terminal:
target\release\axiom.exe doctor
target\release\axiom.exe --json status --public-url http://127.0.0.1:8787
target\release\axiom.exe stop --yes
```

Reproducible demonstration (real `serve` + SDK + CLI admin; authorized
action, receipt/audit checks, emergency stop, token-leak scan):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1
# exit 0, all 10 checks ok

python benchmarks/evaluation/trusted_control_probe.py
# {"status": "PASS", "checks": 19, ...}  — deny vs approve-after-review,
# trust does not widen grants, denied actions leave resources unchanged
```

Full verification suite (27 gates; writes `reports/gates.json`):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
# Linux/WSL2: bash scripts/verify.sh
```

## Threat model and trust assumptions

Attackers, trust boundaries, invariants, and exclusions are specified in
[THREAT_MODEL.md](docs/THREAT_MODEL.md). In brief: the host OS and local
administrator are trusted (AXIOM cannot defend against them); labels and
control-taint arrive only from trusted provenance; provider credentials
never enter prompts, logs, audit events, or receipts. The optional
trusted-control channel is an explicit, audited operator decision
(default off) and does not widen any grant.

## Known limitations

See [LIMITATIONS.md](docs/LIMITATIONS.md) for the complete list. The
important ones: semantic filtering is empirical and evadable; formal
results are bounded; bare-metal Linux deployment is unverified (WSL2
reference paths are verified); dataset-scale agent benchmarks and
published-baseline comparisons are unverified; the ≥99% utility / ≤2%
overhead targets were hypotheses, not results.

## Documentation

- [QUICKSTART.md](docs/QUICKSTART.md) · [REPRODUCIBILITY.md](docs/REPRODUCIBILITY.md) · [cli.md](docs/cli.md) · [environment.md](docs/environment.md)
- [ARCHITECTURE.md](docs/ARCHITECTURE.md) · [THREAT_MODEL.md](docs/THREAT_MODEL.md) · [SECURITY_GUARANTEES.md](docs/SECURITY_GUARANTEES.md) · [LIMITATIONS.md](docs/LIMITATIONS.md) · [FORMAL_VERIFICATION.md](docs/FORMAL_VERIFICATION.md) · [BENCHMARKS.md](docs/BENCHMARKS.md) · [ROADMAP.md](docs/ROADMAP.md)
- [SPECIFICATION.md](SPECIFICATION.md) · [RESEARCH.md](RESEARCH.md) · [PLAN.md](PLAN.md)
- [reports/FINAL_REPORT.md](reports/FINAL_REPORT.md) (consolidated scientific report) · [reports/gates.md](reports/gates.md) (latest gate snapshot) · [EVIDENCE.md](EVIDENCE.md) · [PROGRESS.md](PROGRESS.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, the no-weakened-checks
rule, and verification expectations. By contributing you agree your
contribution is licensed under Apache-2.0.

## Security reporting

Please report vulnerabilities privately via GitHub private vulnerability
reporting — see [SECURITY.md](SECURITY.md). Do not open public issues for
suspected vulnerabilities.

## License and citation

AXIOM is licensed under the [Apache License, Version 2.0](LICENSE);
see [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
Created and maintained by Martin Staykov. If you use AXIOM, please cite
it using [CITATION.cff](CITATION.cff).

Security research and local evaluation only. All fixtures are synthetic
and non-operational; no real attacks, external deployment, or provider
credentials are involved anywhere in this repository.
