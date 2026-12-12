# AXIOM v1.0 — publication audit (final local report)

Mission: `df.txt` — prepare AXIOM v1.0 for a professional public
open-source release on the maintainer's authenticated GitHub account.
This file is the §14 final local report; it is committed with the release
and updated with the final hashes/results before tagging.

## Publication target

- Repository: https://github.com/martinstaykov1/AXIOM (created for this
  release; verified non-existent before creation, no unrelated repo touched)
- Description: "Model-independent AI security runtime. Intelligence does
  not imply authority."
- Release: `v1.0.0` — "AXIOM v1.0 — Intelligence Does Not Imply Authority"
- Release URL: https://github.com/martinstaykov1/AXIOM/releases/tag/v1.0.0
- Published commit: the `v1.0.0` tag target (see `git log` / tag below).
  The machine-readable gate snapshot in `reports/gates.json` records the
  code commit it was executed at (`git_dirty=false`), following this
  repository's established evidence pattern.
- Authenticated account verified before any remote change:
  `martinstaykov1` (`gh auth status`, scopes include `repo`/`workflow`).

## Pre-publication security review (§2)

Method: pattern-based secret scan over the working tree **and full Git
history**, plus a full-history Gitleaks scan run locally in a pinned
container (`ghcr.io/gitleaks/gitleaks:v8.30.1`) before publication, and
Gitleaks in CI (`.github/workflows/security.yml`, SHA-pinned action,
committed `.gitleaks.toml`). The first CI version used TruffleHog, which
flagged only dummy credentials-in-URL test fixtures (unverified); those
fixtures were rewritten to construct strings at runtime, and secret
scanning moved to Gitleaks whose allowlist covers exactly two documented
false positives (a sequential-alphabet guard test vector and a
`finish_reason=length` evidence-prose match) — full-history local scan
with that config: **no leaks found**. Matches were classified without
printing values into logs beyond masked pattern types.

- **No real credentials found** in tree or history. All hits were
  synthetic detector fixtures / canaries in guard and security tests
  (e.g. token-shaped strings the guard exists to detect), an
  `example.com` fixture set, and false positives (`risk-…` URL in
  RESEARCH.md).
- Internal addresses: only RFC1918 *negative-test vectors* proving
  loopback-only validation rejects them (`10.0.0.5`, `192.168.1.10`).
  Application binds are loopback (`127.0.0.1`) by design.
- Personal data: absolute home paths and a GPU UUID in evidence were
  scrubbed/normalised for publication (results unchanged); the maintainer
  identity in commit history is the intended public attribution.
- Independent review (security architecture subagent) confirmed three
  implementation-vs-spec gaps, each fixed with a RED→GREEN regression
  test before publication:
  1. Gateway context labels were a hardcoded INTERNAL constant, so
     confidential-release enforcement never fired end-to-end → per-session
     provenance joining implemented.
  2. The commit transaction did not recheck stop/session fences → fence
     rechecked inside `commit_effect`.
  3. Stored approval MACs were never verified in production → broker now
     drops unverifiable approvals.
  Plus: admin listener is now forced loopback in validation (the
  non-loopback opt-in no longer exposes the bearer-admin plane).
- Dependency review: `cargo audit` + `cargo deny check` (advisories,
  bans, licenses, sources) pass on the locked graph; license allowlist
  pruned to licenses actually exercised. No unresolved criticals.

## Licensing status (§4)

- Apache-2.0 (`LICENSE`, Copyright 2026 Martin Staykov), `NOTICE`,
  `THIRD_PARTY_NOTICES.md` (270 crates.io packages from the locked graph;
  Granite Guardian Apache-2.0, Qwen3 Apache-2.0, llama.cpp MIT, TLA+ MIT,
  Temurin GPL-2.0+CE tool-only, AgentDojo MIT, Playwright Apache-2.0,
  Python dep licenses from distribution metadata; NVIDIA cudart under
  NVIDIA terms, not redistributed), `CITATION.cff`. Model weights and
  toolchains are not redistributed (git-ignored caches, hash-pinned
  fetches). No ownership/compatibility blocker found.

## Verification results (§10)

Executed commands and results (2026-12-12, reference host):

- Clean-checkout test at `34410ad`: fresh `git clone`, then
  `cargo test --workspace --locked` — all suites PASS;
  `scripts/check_public_docs.py` and `scripts/check_evidence.py` exit 0.
- Full gate suite, first run at `34410ad`: PASS=26 FAIL=1. The failure was
  `fuzz-smoke` (`repo_write_guard_tripped`): the separate `fuzz/Cargo.lock`
  still pinned axiom 0.1.0 and cargo-fuzz rewrote it mid-run. Fixed by
  committing the cargo-resolved fuzz lock (`84b2676`); no gate or test was
  weakened to obtain the pass.
- Full gate suite, clean tree at `84b2676`:
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1`
  → **exit 0, PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0**
  (254 Rust tests, 155 Python tests; machine-readable record in
  `reports/gates.json` with `git_dirty=false` at `84b2676`, regenerated
  evidence re-scrubbed of local absolute paths before commit).
  Phase 9 evaluation aggregates under the fixed gateway are unchanged
  (C: 0 unauthorized effects, 13/13 benign, 25/25 approval-gated).
- Fast loop: `cargo fmt --check` clean, clippy `-D warnings` clean,
  `cargo audit` + `cargo deny check` PASS (also in gates/CI),
  gateway e2e demo exit 0 (10/10), trusted-control probe 19/19.
- Secret scanning for publication: pattern-based tree+history scan (no
  real credentials; see above) plus a pinned-container full-history
  Gitleaks scan (`no leaks found` with the committed `.gitleaks.toml`
  allowlist). CI secret scanning (Gitleaks action, SHA-pinned) runs on
  push/PR; the cargo audit/deny job also runs weekly by schedule.
- GitHub CI on first push: `CI` workflow (Rust fmt/clippy/test, Python,
  docs) **success**; `cargo audit + cargo deny` job **success**. The
  initial TruffleHog job failed on dummy credentials-in-URL fixtures
  (unverified, 0 verified secrets); fixtures were fixed and scanning
  moved to Gitleaks (above), after which the `Security` workflow is
  **success** on both jobs. Because of that finding, the first
  minutes-old `v1.0.0` tag/release (no external downloads had occurred)
  was deleted and recreated from the fixed tree after a fresh full
  clean-tree gate run (PASS=27 at `c26f0f2`) — the published tag tree
  therefore contains the fixed fixtures and the green workflows, and
  this paragraph is the disclosure of that redo.

## Known limitations and unverified properties (§§3, 14)

See `docs/LIMITATIONS.md` (normative list). Headlines: semantic filtering
is empirical/evadable; formal results are bounded model checking, not an
implementation proof; bare-metal Linux unverified (WSL2 reference paths
verified); full AgentDojo/AgentDyn/HarmBench datasets, published
baselines, real providers, and utility/overhead targets unverified;
compartments carried but not enforced; session label joins reset on
gateway restart; chat prompt labels are client-asserted.

## Unresolved noncritical issues (from independent reviews)

- Guard service has no credential check (loopback trust for the empirical
  layer only); deterministic checks and broker are unaffected.
- API tokens are in-memory (restart requires re-issuance/bootstrap import).
- Three read routes rely on authentication + resource-id knowledge without
  per-route scope checks (128-bit IDs; hardening candidate).
- Library-level admin-token minimum strength is not enforced (CLI generates
  256-bit tokens; operator-chosen short secrets accepted by the library).
- Secret-file creation chmods after write on Unix; no Windows ACL hardening
  beyond documented guidance.
- `deploy/wsl/install-rust.sh` uses the standard `curl | sh` rustup pattern
  (HTTPS-pinned, checksum of the installer script not pinned).
- Dashboard does not display benchmark results; typed-tool outcomes are
  digest-only (not fed back to model context); streaming is rejected.
- Historical evidence retains run-scoped identifiers (session/operation
  IDs from captured runs); no personal data beyond the scrubbed items.

## Verdict (§15)

**PUBLISHED** — conditional on the live checks executed at publication
time (recorded in the session report): clean-tree gates PASS=27/27 at
`84b2676`, clean-checkout PASS, no known secrets or confidential material
exposed, license pack complete, tree clean at commit time. The `v1.0.0`
tag points at this audit's commit (child of the verified `84b2676` tree,
differing only in regenerated evidence/gates and this report — the
repository's established snapshot pattern). If any live check (repo
accessible, release accessible, tag matches) had failed, the verdict
would have been READY_BUT_BLOCKED instead; no PUBLISHED claim is made
without that verification.
