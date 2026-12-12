# AGENTS.md — working agreement for the AXIOM repository

AXIOM is a model-independent AI safety runtime. The model is untrusted; the
deterministic broker outside the model is the only authority for protected
effects. Read `PLAN.md`, `docs/ARCHITECTURE.md`, `SPECIFICATION.md`,
`docs/THREAT_MODEL.md`, `PROGRESS.md` and `EVIDENCE.md` before changing code.

## Ground rules

1. **Scientific integrity over impressive claims.** Never state that a gate
   passes without captured command output. Distinguish verified / unverified /
   blocked. Never weaken a test, invariant, or check to obtain a pass. Do not
   claim "secure", "jailbreak-proof", "zero risk" or "formally verified" beyond
   what the evidence in `EVIDENCE.md` supports.
2. **Untrusted by default.** Anything derived from model output, tool output,
   retrieved documents or network responses has `Integrity::Untrusted` until a
   trusted declassification rule says otherwise. Never trust labels supplied by
   the model or by content. The model never makes binding authorization
   decisions.
3. **No secret leakage.** Provider credentials, admin keys, capability IDs and
   API tokens never appear in model prompts, logs, audit events, errors, guard
   inputs, receipts or dashboards. `tracing` must not log sensitive payloads.
4. **Dependency direction is acyclic.** `axiom-core` has no networking, UI,
   inference-engine or storage dependency. Security decisions live in core /
   policy / broker, not in adapters, gateway, CLI or dashboard.
5. **Forbid unsafe.** First-party security-critical code uses
   `#![forbid(unsafe_code)]`. No shell-outs for effects, no `unwrap()` on
   untrusted input in security paths.
6. **Closed schemas.** Actions are typed Rust enums; reject unknown fields,
   unknown operations, oversized input, invalid IDs and ambiguous encodings.
   Deserialization of external JSON uses `deny_unknown_fields` and bounded
   lengths.
7. **TDD.** Every behavior change starts with a failing test (see
   global CLAUDE.md). Tests use real code paths; mocks only at process/network
   boundaries. Do not delete or weaken existing tests.
8. **Surgical edits.** Do not refactor unrelated code. Match existing style.
   Update the relevant doc when a decision changes.
9. **Reproducibility.** Pin dependency versions in `Cargo.toml` (exact `=`),
   commit `Cargo.lock`, pin model revisions and container digests. Scripts must
   be non-interactive and fail loudly. Missing hardware/credentials is
   `UNVERIFIED`/`BLOCKED`, never silently skipped.
10. **Checkpointing.** Update `PROGRESS.md` and `EVIDENCE.md` with commands,
    results and next actions before ending a work session. Failed experiments
    are recorded, not hidden.

## Build and verification

```powershell
# Fast loop
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked

# Full gate suite (writes reports/gates.json + reports/gates.md)
pwsh -File scripts/verify.ps1
# Linux/WSL2 equivalent
bash scripts/verify.sh
```

Rules for gates: `cargo fmt --check`, clippy `-D warnings`, all tests, release
build, `cargo audit`, `cargo deny check`, TLC, Python tests, integration tests,
isolation tests, benchmarks. Every gate row must carry its command, exit status
and measured output summary in `reports/gates.json`.

## Ownership / parallel work

- Shared workspace; multiple agents may work concurrently. Keep write scopes
  disjoint and announced. One writer per file at a time.
- Do not rewrite another agent's file in place; coordinate or report instead.
- `PROGRESS.md` and `EVIDENCE.md` may be appended by any agent; never delete
  another agent's entries.
- `Cargo.toml` / `Cargo.lock` changes: coordinate through the lead.

## Honest environment labels

This repository is developed on Windows 11 (hostname facts in
`docs/environment.md`). The portable reference deployment is Linux/WSL2 +
rootless Podman. Any property that cannot be executed on the current host is
reported as `UNVERIFIED` or `BLOCKED` in `reports/gates.md`; it is never
reported as passing.

## Host-specific workarounds (2026-12-11, this machine)

These are development-host facts, not product requirements:

1. **Temp redirect for C builds.** `libsqlite3-sys` and `aws-lc-sys` build
   scripts fail under the host execution sandbox when writing to the user
   `%TEMP%` (GCC exits `0xC0000409`/temp permission denied). Run cargo with
   `TMP`/`TEMP`/`TMPDIR` pointing at `<repo>/.tmp`. `scripts/verify.ps1` and
   `scripts/verify.sh` do this automatically. Do not commit `.tmp/`.
2. **Windows GNU toolchain.** No MSVC linker is installed; the repo pins Rust
   1.99.0 and this checkout uses the local rustup override
   `1.99.0-x86_64-pc-windows-gnu`. A clean checkout on Linux should resolve the
   pinned toolchain normally; on another Windows machine install VS Build Tools
   or set the same override.
3. **Only Windows PowerShell 5.1 is installed.** Every `.ps1` must be
   PowerShell 5.1-compatible and **ASCII-only** (a BOM-less `.ps1` containing
   non-ASCII characters fails to parse under 5.1). Prefer invoking scripts with
   `powershell.exe -NoProfile -File`.
4. **`socket2 = 0.6.5` pin.** Version 0.6.6 fails to compile on
   `x86_64-pc-windows-gnu`; see the comment in the root `Cargo.toml`. Revisit
   when upstream fixes its cfg gating.
5. **Java/TLC temp.** The bundled JDK cannot write to system `%TEMP%` in this
   environment; formal launchers redirect `java.io.tmpdir` into `.tools/tmp`.
6. **OS isolation runs through WSL2 Ubuntu 24.04 + rootless Podman.** An
   Ubuntu 24.04.5 WSL2 distro with rootless Podman 4.9.3 is installed and set up
   by `deploy/wsl/setup-ubuntu2404.sh`; `scripts/verify.ps1` runs the committed
   gate through `wsl.exe` when present and reports BLOCKED with setup
   instructions otherwise. Docker is not accepted as a Podman substitute, and
   WSL2-vs-bare-metal/GPU claims are never made without execution. The WSL2
   kernel warning about "/" not being a shared mount appears on stderr but does
   not affect the gate (exit 0).
7. **Coverage-guided fuzzing runs on the WSL2 Linux toolchain.** Native
   Windows-GNU cannot build libFuzzer/ASan; `deploy/wsl/fuzz/run-fuzz.sh` uses a
   pinned nightly (`nightly-2026-12-12`) and cargo-fuzz 0.13.2 inside
   Ubuntu 24.04 WSL2, and `scripts/verify.ps1` runs it (bounded plan) when the
   toolchain is present. Keep fuzz build/corpus state outside the repo.
8. **CUDA GPU validation is Windows-native inference plus WSL2 GPU-device
   isolation.** The official llama.cpp CUDA b13171 build + bundled cudart runs
   on the RTX 4070 SUPER with the cached pinned GGUF
   (`benchmarks/gpu/run_gpu_validation.ps1`). GPU device isolation is tested on
   WSL2 Ubuntu 24.04 + rootless Podman + NVIDIA CDI
   (`deploy/wsl/gpu/run-gpu-isolation.sh`, 48/48 checks; E41); bare-metal
   vendor-hook isolation and AXIOM runtime-manager/gateway GPU integration are
   NOT verified and must not be claimed. Both a short CUDA gate and the WSL2
   gpu-isolation gate run in `scripts/verify.ps1` when prerequisites are present.
9. **cargo-deny needs a workspace CARGO_HOME.** The default user CARGO_HOME is
   read-only for cargo-deny's advisory database under the host execution
   sandbox; `scripts/verify.*` run this gate with `CARGO_HOME=<repo>/.cargo-home`
   (git-ignored, cached). Do not weaken the gate by skipping it.
