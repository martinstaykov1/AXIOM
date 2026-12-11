# AXIOM — Progress log

> Append-only checkpoint log across goal rounds and context compaction.
> Format per round: date/time, round number, workstream, what was done, evidence,
> failures/decisions, next actions.

## Round 1 — 2026-12-11 (goal round 1/100)

**Session start:** empty workspace `C:\Users\marti\Downloads\dfg`; active goal
"Build AXIOM v1.0" (goal-9a939989…, 100 rounds max).

### Done
- Inspected environment: Windows 11, i7-14700F, 32 GiB RAM, RTX 4070 SUPER,
  Rust 1.99.0 (GNU; MSVC linker absent), Python 3.12.10, network OK to
  crates.io index/static; no Java, no Podman. See `EVIDENCE.md` E0.
- Initialized git repo on `main`; created directory skeleton (`crates/`,
  `guard/`, `sdk/python/`, `dashboard/`, `policies/`, `formal/`, `benchmarks/`,
  `tests/`, `fixtures/`, `deploy/`, `scripts/`, `reports/`, `docs/`).
- Wrote `.gitignore`, pinned `rust-toolchain.toml` (1.99.0; local rustup
  override to the GNU host variant), `AGENTS.md`, `ARCHITECTURE.md`,
  `SPECIFICATION.md`, `PLAN.md`, `EVIDENCE.md`, `PROGRESS.md`.
- Installed pinned Rust 1.99.0 GNU toolchain with rustfmt+clippy.
- Started parallel workstreams (subagents):
  - `research-docs` → `RESEARCH.md` (primary sources verified via web).
  - `threat-model` → `THREAT_MODEL.md` (adversaries, boundaries, invariants).
  - `formal-tooling` → pinned Temurin JDK + tla2tools.jar under `.tools/`,
    setup scripts, TLC smoke spec/run.
  - `runtime-env-probe` → `docs/environment.md` (isolation capability matrix).

### In progress
- Phase 2: Cargo workspace + `axiom-core` types/canonical encoding/authorize.
- Awaiting subagent deliverables; review and integrate before first commit.

### Decisions
- Use GNU Rust toolchain locally (MSVC linker missing); repo pins 1.99.0
  cross-platform and local override documented in `docs/environment.md`.
- Keep `axiom-core` dependency-minimal (`serde`, `sha2`, `hex`, `thiserror`,
  `time`) and synchronous/pure; crypto in `axiom-policy`/`axiom-broker`.
- Architecture encodes capability records issued per session from policy
  grant templates (see `ARCHITECTURE.md` §7, `SPECIFICATION.md` §5–7).
- No system-wide installs for model weights/tools; weights/tools pinned under
  `.tools/`/`models/` (gitignored) with checksums.

### Next actions (Round 2)
1. Review/integrate subagent docs; fix inconsistencies.
2. Finish Phase 2: workspace manifests, core types with validation, canonical
   encoding + digest, data-label lattice, pure `authorize`, policy TOML
   compile/validate, capability issuance, approval MAC, audit chain.
3. Add proptest property suites; `cargo fmt/clippy/test` green; commit.
4. Add `scripts/verify.ps1|sh` skeleton and `reports/gates.json` generation.

## Round 1 completion addendum (2026-12-11, later in the same round)

### Delivered and verified
- **Phase 1 documents**: `RESEARCH.md` (788 lines, 41 verified sources),
  `THREAT_MODEL.md` (659 lines, 12 sections, invariants I1-I10),
  `ARCHITECTURE.md`, `SPECIFICATION.md`, `PLAN.md` written and reviewed for
  structure/consistency; `EVIDENCE.md` populated with executed evidence.
- **Pinned formal toolchain**: Temurin JDK 21.0.13.1+2 + `tla2tools.jar`
  v1.7.4 (TLC 2.19) installed under `.tools/` (git-ignored) with SHA-256
  verification and reproducible setup scripts; TLC smoke model check executed:
  6 states generated, 4 distinct, no error (8.72 s wall; startup dominated by
  host SecureRandom seeding). See `formal/README.md`.
- **Phase 2 trusted core implemented** (`axiom-core`, `axiom-policy`):
  - Strict IDs, bounded NFC text, data-label lattice, closed `Action` enum,
    canonical binary encoding + digests.
  - Pure deterministic `authorize()` implementing SPEC order: shutdown,
    policy/session binding, mandatory prohibitions, capability matching with
    precise deny codes, approval binding/single-use/expiry.
  - TOML policy schema v1 (mandatory rules + tenant-scoped grants), semantic
    policy digest, capability issuance with 256-bit OS-random IDs.
  - HMAC-SHA256 admin approval key (zeroizing, redacted Debug), sign/verify.
  - Hash-chained audit events + chain verifier.
  - 112 tests passing (83 core unit, 5 core property, 18 policy unit, 3 policy
    property, 3 lab-policy integration); clippy `-D warnings` clean; fmt clean.
- **Gate runner**: `scripts/verify.ps1` (PS 5.1-compatible) and
  `scripts/verify.sh`; first `-Quick` run: PASS=7 FAIL=0 BLOCKED=3 UNVERIFIED=4
  with explicit reasons; machine report `reports/gates.json` + `gates.md`.
- **Repository**: `.gitignore`, `rust-toolchain.toml` (1.99.0), pinned deps
  (`=` versions + `Cargo.lock`), `AGENTS.md`, `policies/lab.toml`, `docs/environment.md`.

### Environment workarounds discovered (documented, not product requirements)
- C-compiling build scripts (libsqlite3-sys, aws-lc-sys) fail under the host
  sandbox when using user `%TEMP%`; redirecting `TMP`/`TEMP`/`TMPDIR` to
  `<repo>/.tmp` fixes it. Verify scripts do this automatically.
- `socket2` 0.6.6 has a windows-gnu cfg bug (IUCV gated on `target_env=gnu`
  without `target_os=linux`); pinned `=0.6.5` with a tracked comment.
- Host has only Windows PowerShell 5.1; all `.ps1` files must be 5.1-compatible
  and ASCII-only (non-ASCII in BOM-less `.ps1` breaks parsing under 5.1).
- `cargo-deny`/`cargo-fuzz` installation started in the background; results
  will be recorded in Round 2.

### Decisions taken
- Capability grants are tenant-scoped (prevents cross-tenant authority when
  principal ids collide); grants may target `session = "any" | "*"` or an exact
  session id. Policy digest covers semantics only (metadata excluded).
- Approval MAC verification is the broker's job (keys never enter the pure
  kernel); the kernel validates binding, expiry, single-use and session.
- `authorize` assumes `TrustedContext` labels/`control_tainted` come from
  trusted provenance; model-supplied labels are never parsed.
- Mandatory rules default to `forbid_untrusted_control_effects=true` and
  `forbid_confidential_release=true`; operators may relax explicitly.

### Failures / corrections recorded
- Initial time tests had wrong expected epoch seconds (fixed to 1,796,947,200).
- `Digest::sha256_parts` initially concatenated parts without length framing,
  making `["one","two"]` and `["onetwo"]` collide; fixed with per-part length
  prefixes (property/case tests now cover it).
- Clippy lint-group priority conflict and duplicated match arm fixed.
- TLC/Java cannot write system `%TEMP%` in this environment; launchers redirect
  `java.io.tmpdir` into `.tools/tmp` (harmless elsewhere).

### Next actions (Round 2)
1. Broker (Phase 3): SQLite WAL store (`synchronous=FULL`), linearization
   points, capability consumption + intent + uncertain receipt transaction,
   typed effect-adapter registry, session revocation, emergency-stop barrier,
   crash recovery scanner, pending-approval store, audit append path.
2. Integration tests: allow/deny/approval/revocation/stop/replay/concurrency +
   crash between commit and execution (no auto-retry of irreversible effects).
3. TLA+ `formal/Axiom.tla` + cfg files for invariants I1-I8 with reachability
   witnesses and intentional invariant-breaking mutations; trace conformance.
4. Install `cargo-deny`; add `cargo-deny` config; finish full gate suite
   (release build).
5. Spot-review RESEARCH.md/THREAT_MODEL.md claims against implementation and
   update SPECIFICATION.md where implementation clarified semantics.

### Round 1 final state (checkpoint before commit)

- Installed pinned tooling: `cargo-deny` 0.22.3 and `cargo-fuzz` 0.13.2
  (`cargo install --locked`), `deny.toml` added and passing
  (advisories/bans/licenses/sources all ok).
- Added versions to all intra-workspace path dependencies (cargo-deny
  wildcard ban; also correct for future publishing).
- Fixed a flaky property test (`any_binding_change_rejected` could sample a
  zero XOR = no mutation). The property ("any change must be rejected") is
  unchanged; the strategy now guarantees a mutation. Disclosed in
  `EVIDENCE.md` E3.5.
- **Full gate suite** (`scripts/verify.ps1`, not `-Quick`):
  PASS=9, FAIL=0, BLOCKED=2 (Podman isolation, fuzz targets not yet written),
  UNVERIFIED=3 (Axiom.tla, Python tests, benchmarks) - all with explicit
  reasons in `reports/gates.md` and `reports/gates.json`.
- Host workarounds documented in `AGENTS.md` (TMP redirect, PowerShell 5.1
  ASCII, socket2 pin, Java temp, cargo-deny CARGO_HOME).

### Round 1 acceptance summary
Phase 1 documents + pinned formal toolchain + TLC smoke: DONE.
Phase 2 core/policy kernel: DONE (112 tests, clippy/fmt clean).
Phase 3 (broker) not started - next round.