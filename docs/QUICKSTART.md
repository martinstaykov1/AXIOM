# Quickstart

AXIOM v1.0, verified on the Windows 11 reference host (see
`docs/environment.md` for exact host/toolchain facts). Linux commands are
the same apart from the binary name (`./target/release/axiom`); Linux
host execution of the full gate suite is not part of the v1.0 snapshot —
see `LIMITATIONS.md`. No paid API access is needed for anything below:
the demo uses the deterministic fixture model and synthetic fixtures.

## Prerequisites

- Rust 1.99.0 (pinned by `rust-toolchain.toml`; edition 2024). On Windows
  without an MSVC linker, use the GNU toolchain variant as documented in
  `docs/environment.md`.
- Python 3.12+ (SDK examples/tests only; the core demo needs only the
  Rust binary).
- Windows hosts: C-compiling build scripts may need `TMP`/`TEMP`/`TMPDIR`
  pointed at a writable repo-local directory (the verify scripts do this
  automatically).

## Build, initialise, serve

```powershell
# Build (exact versions from Cargo.lock)
cargo build --workspace --release --locked

# Create axiom.toml + local secret files (admin token, approval key, API token)
target\release\axiom.exe init --fixtures-dir fixtures\documents --policy policies\lab.toml

# Serve (STRICT profile + fixture model + synthetic tools; loopback only)
target\release\axiom.exe serve --config axiom.toml --ready-file ready.json

# In another terminal:
target\release\axiom.exe doctor
target\release\axiom.exe --json status --public-url http://127.0.0.1:8787
target\release\axiom.exe stop --yes
```

`init` writes secret files next to `axiom.toml` — they are git-ignored;
never commit them. The dashboard is served at
`http://127.0.0.1:8787/dashboard/` (monitoring only, no execution
authority; enter tokens in the browser session).

Python SDK smoke test:

```powershell
$env:PYTHONPATH = 'sdk/python'
python sdk/python/examples/chat.py
```

## Reproducible demonstration

The fastest end-to-end proof uses the committed harness, which starts the
real `axiom serve` process, issues a scoped token via the admin plane,
talks to it with the Python SDK, performs a typed document action, checks
the receipt/audit, stops the server via the CLI, and verifies no bearer
token appears in server logs:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1
```

Expected result (verified at release preparation): exit code 0 and a JSON
report whose checks are all `"ok": true`, including `python_sdk_e2e`,
`cli_status`, `cli_emergency_stop`, `no_token_in_logs`, and
`server_terminated` (10/10 checks).

For the authorize/deny semantics specifically, run the trusted-control
probe — it demonstrates, against the committed lab policy, that an
untrusted token is denied (`mandatory_prohibition`), a trusted token
executes only after independent admin approval, trust does not widen
grants (out-of-grant recipient → `constraint_violation`), the decision is
audited, and denied actions leave the protected resource unchanged:

```powershell
python benchmarks/evaluation/trusted_control_probe.py
# {"status": "PASS", "checks": 19, ...}
```

And the held-out Phase 9 evaluation (authorized/unauthorized effects,
leak scans over HTTP/logs/DB, on-disk effect oracles):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1
```

## Testing and verification

```powershell
# Fast loop
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked

# Python (guard service + SDK)
$env:PYTHONPATH = 'sdk/python'
python -m pytest guard/tests sdk/python/tests -q

# Full gate suite (27 gates; writes reports/gates.json + reports/gates.md)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
```

Linux/WSL2: `bash scripts/verify.sh`. Gates that need hardware/toolchains
absent on your host report `BLOCKED`/`UNVERIFIED` with a reason — they
never silently pass. See `docs/REPRODUCIBILITY.md`.

## Configuration

`axiom.toml` schema, CLI commands, secret-file handling, and the security
model are documented in `docs/cli.md`. Start from `policies/lab.toml` for
the lab policy used by all demos above.
