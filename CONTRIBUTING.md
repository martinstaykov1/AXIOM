# Contributing to AXIOM

Thank you for considering a contribution. AXIOM is a security-sensitive
research codebase: changes are expected to preserve the invariants in
`docs/THREAT_MODEL.md` and the evidence discipline in `AGENTS.md`. When in
doubt, open an issue before writing code.

## Ground rules

- **Do not weaken a test, invariant, or check to obtain a pass.** If a change
  requires one, explain why in the pull request; reviewers will treat it as a
  security-relevant decision.
- **No secrets in the repository.** No tokens, keys, private endpoints, or
  real user data — in code, fixtures, tests, or logs. Fixtures must be
  synthetic.
- **Dependency direction is acyclic.** `axiom-core` must not gain networking,
  UI, inference-engine, or storage dependencies. Security decisions live in
  core/policy/broker, not in adapters, gateway, CLI, or dashboard.
- **`#![forbid(unsafe_code)]`** in first-party security-critical code; no
  shell-outs for effects; no `unwrap()` on untrusted input in security paths.
- **Closed schemas.** External JSON uses `deny_unknown_fields` and bounded
  lengths; reject unknown operations and oversized input.
- **Exact dependency pins** (`=x.y.z` in `Cargo.toml`, committed
  `Cargo.lock`). Python dependencies are pinned in
  `guard/requirements.txt` / `sdk/python/pyproject.toml`.
- **Match existing style** and keep changes surgical: one concern per pull
  request, no unrelated refactors.

## Development setup

See `docs/QUICKSTART.md` for the supported development hosts and commands.
In short:

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

Python (guard + SDK tests):

```powershell
$env:PYTHONPATH = 'sdk/python'
python -m pytest guard/tests sdk/python/tests -q
```

On this repository's Windows development host, C-compiling build scripts
need `TMP`/`TEMP`/`TMPDIR` redirected into the repo (`.tmp/`); the verify
scripts do this automatically. See `docs/environment.md`.

## Tests and verification

- Every behaviour change needs a test that exercises the real code path
  (mocks only at process/network boundaries).
- Run the full gate suite before requesting review when your change touches
  security paths: `scripts/verify.ps1` (Windows PowerShell 5.1) or
  `bash scripts/verify.sh` (Linux/WSL2). It writes `reports/gates.json` and
  `reports/gates.md`; include the resulting counts in your PR description.
- Never report a gate as passing without the executed output. `BLOCKED` and
  `UNVERIFIED` are honest states, not failures to hide.

## Documentation and evidence

- Update `EVIDENCE.md` (append an entry with command, result, and scope) and
  `PROGRESS.md` (append-only round entry) when your change adds evidence.
- Correct stale claims in the same PR that makes them stale. Distinguish
  implemented / experimentally verified / bounded-formal / unverified —
  see `docs/SECURITY_GUARANTEES.md` and `docs/LIMITATIONS.md`.
- Preserve negative and inconclusive results; do not cherry-pick.

## Pull requests

1. Branch from `main`; keep the diff focused.
2. Ensure `cargo fmt --check`, clippy `-D warnings`, Rust tests, and Python
   tests pass locally; run the relevant gate(s).
3. Describe what changed, what you ran, and what remains unverified.
4. Commits: small, with clear messages. Do not rewrite published history.

AXIOM is Apache-2.0 licensed; by contributing you agree your contribution is
licensed under the same terms. Security issues follow `SECURITY.md`, not
public pull requests or issues.
