# Reproducibility

Every headline result in `EVIDENCE.md` / `reports/FINAL_REPORT.md` is tied
to a committed command and artifact. This page collects the pins and the
commands; it does not add new claims.

## Pins

| Component | Pin |
|---|---|
| Rust toolchain | `1.99.0` (`rust-toolchain.toml`) |
| Rust dependencies | exact `=x.y.z` in workspace `Cargo.toml`; `Cargo.lock` committed |
| Python guard deps | exact pins in `guard/requirements.txt` |
| Python SDK deps | exact pins in `sdk/python/pyproject.toml` (`httpx==0.28.1`, `pytest==9.1.1`) |
| TLA+ tools | Temurin JDK `21.0.13.1+2` + `tla2tools.jar` v1.7.4 SHA-256 `936a2620…50e88` (scripts under `.tools/`, not committed) |
| Guard model | Granite Guardian 3.1 2B revision `81145486e85c6c82c01e759c0356d9d6da4d21a5` (weights git-ignored, fetched per `guard/README.md`) |
| Local inference | Qwen3-4B-GGUF Q4_K_M revision `bc640142c66e1fdd12af0bd68f40445458f3869b`, SHA-256 `7485fe6f…534fdf5`; llama.cpp `b13171` (caches git-ignored) |
| Fuzzing | pinned nightly `nightly-2026-12-12` + cargo-fuzz 0.13.2 on WSL2 Ubuntu (state outside the repo) |

## Commands

```powershell
# Windows (PowerShell 5.1-compatible; ASCII-only scripts)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1

# Linux / WSL2
bash scripts/verify.sh
```

`verify.ps1`/`verify.sh` run all gates (fmt, clippy, Rust tests, release
build, `cargo audit`, `cargo deny`, TLC matrix, trace conformance,
parser robustness, Python tests, dashboard/browser gates, Phase 9
evaluation, trusted-control probe, benchmark CIs, evidence consistency,
docs, plus host-gated WSL2 isolation/fuzz/GPU gates when prerequisites are
present) and write `reports/gates.json` (machine-readable: command, exit
status, duration, environment, commit) and `reports/gates.md`.

Host notes that affect reproduction (temp redirection for C builds,
workspace `CARGO_HOME` for cargo-deny, Java temp redirection, `socket2`
0.6.5 pin) are documented in `AGENTS.md` §"Host-specific workarounds" and
`docs/environment.md` — they are development-host facts, not product
requirements.

## Clean-checkout check

```powershell
git clone <this-repository> clean-checkout
cd clean-checkout
cargo test --workspace --locked
```

A clean checkout must not need network access beyond the crates.io index
for the pinned dependencies, and must not require any committed secrets
(there are none). Model weights and toolchains are optional, fetched
deep-hash-verified by the documented setup scripts; gates needing them
report `BLOCKED` with the exact reason when absent.

## Evidence layout

- `reports/gates.json` / `reports/gates.md` — gate snapshot per run.
- `reports/FINAL_REPORT.md` — consolidated scientific report (claim table).
- `reports/RELEASE_CHECKLIST.md` — objective-by-objective mapping.
- `EVIDENCE.md` — append-only evidence ledger (E0…); `PROGRESS.md` —
  append-only session log. Historical entries are preserved as written;
  current-facing corrections are made in the reports above and disclosed
  in `PUBLICATION_AUDIT` (release preparation). Local absolute paths in
  historical evidence artifacts were normalised for publication
  (e.g. `<repo>/…`); measured results are unchanged.
