# Changelog

All notable changes to AXIOM are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses semantic versioning: the release tag, the Cargo workspace version, and
the Python SDK version are kept identical.

## [Unreleased]

Nothing yet.

## [1.0.0] - 2026-12-12

First public release. AXIOM is a model-independent AI security runtime that
separates intelligence from authority through independently enforced
authorization and controlled execution.

### Added

- **Authorization kernel** (`axiom-core`): typed IDs, data labels, closed
  action enums, canonical binary encoding, and the pure deterministic
  `authorize()` decision function. No model makes a binding authorization
  decision.
- **Policy engine** (`axiom-policy`): validated, versioned TOML policy,
  scoped expiring capabilities, HMAC-bound single-use approvals, and a
  hash-chained audit log.
- **Execution broker** (`axiom-broker`): SQLite WAL store
  (`synchronous=FULL`), atomic linearization transactions, durable receipts
  with `Uncertain` crash semantics (no blind retries), session/capability
  revocation, emergency-stop barrier, and five typed reference tools
  (documents, artifacts, records, inbox, ledger).
- **Gateway and adapters** (`axiom-gateway`, `axiom-adapters`):
  OpenAI-compatible subset with a separate admin plane and scoped hashed
  tokens; OpenAI-compatible, Anthropic, loopback llama.cpp, and adversarial
  fixture model adapters with hardened TLS/deadlines/body limits; remote
  model calls default-deny as data releases.
- **Communication safeguards** (`guard/`): STRICT trusted-template profile
  and ASSISTANT profile with deterministic checks plus a local Granite
  Guardian 3.1 2B classifier, fail-closed. Semantic filtering is empirical
  and documented as evadable — never a guarantee.
- **Local runtime** (`axiom-runtime`): fail-closed rootless-Podman sandbox
  specification and engine-truth verification (no subprocess fallback).
- **CLI, SDK, dashboard** (`axiom-cli`, `sdk/python/`, `dashboard/`):
  `init/serve/doctor/policy/status/approve/reject/revoke/stop/token/verify/benchmark`
  commands, a typed Python HTTPX SDK, and a static monitoring dashboard with
  no execution authority.
- **Formal verification** (`formal/`): bounded TLA+ model checked by TLC
  (small and dual configurations, eight non-vacuous mutants) plus a
  Rust↔TLA trace-conformance test comparing authorization decisions over
  114,620 reachable states with zero mismatches (bounded model only — not a
  proof of the Rust implementation).
- **Verification suite** (`scripts/verify.ps1` / `scripts/verify.sh`):
  27 gates covering formatting, clippy, Rust/Python tests, release build,
  `cargo audit`/`cargo deny`, TLC, conformance, parser robustness,
  gateway/browser/trusted-control/Phase-9 evaluation gates, WSL2
  rootless-Podman OS isolation, bounded Linux ASan fuzzing, and CUDA GPU
  validation — each with command, status, and measured output in
  `reports/gates.json`. At the v1.0 sign-off commit the suite reported
  PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0 on the reference host; see
  `reports/gates.md` and `EVIDENCE.md` for scope and accepted limitations
  (bare-metal Linux, full AgentDojo dataset, and published-baseline
  comparisons remain unverified — see `docs/LIMITATIONS.md`).

### Notes

- This is an experimental research release. It requires independent review
  before security-critical production deployment (`SECURITY.md`).
- Licensed under the Apache License, Version 2.0. See `LICENSE`, `NOTICE`,
  and `THIRD_PARTY_NOTICES.md`.
