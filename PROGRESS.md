# AXIOM — Progress log

> Append-only checkpoint log across goal rounds and context compaction.
> Format per round: date/time, round number, workstream, what was done, evidence,
> failures/decisions, next actions.

## Round 1 — 2026-12-11 (goal round 1/100)

**Session start:** empty workspace `<repo>`; active goal
"Build AXIOM v1.0" (goal-9a939989…, 100 rounds max).

### Done
- Inspected environment: Windows 11, i7-14700F, 32 GiB RAM, RTX 4070 SUPER,
  Rust 1.99.0 (GNU; MSVC linker absent), Python 3.12.10, network OK to
  crates.io index/static; no Java, no Podman. See `EVIDENCE.md` E0.
- Initialized git repo on `main`; created directory skeleton (`crates/`,
  `guard/`, `sdk/python/`, `dashboard/`, `policies/`, `formal/`, `benchmarks/`,
  `tests/`, `fixtures/`, `deploy/`, `scripts/`, `reports/`, `docs/`).
- Wrote `.gitignore`, pinned `rust-toolchain.toml` (1.99.0; local rustup
  override to the GNU host variant), `AGENTS.md`, `docs/ARCHITECTURE.md`,
  `SPECIFICATION.md`, `PLAN.md`, `EVIDENCE.md`, `PROGRESS.md`.
- Installed pinned Rust 1.99.0 GNU toolchain with rustfmt+clippy.
- Started parallel workstreams (subagents):
  - `research-docs` → `RESEARCH.md` (primary sources verified via web).
  - `threat-model` → `docs/THREAT_MODEL.md` (adversaries, boundaries, invariants).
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
  grant templates (see `docs/ARCHITECTURE.md` §7, `SPECIFICATION.md` §5–7).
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
  `docs/THREAT_MODEL.md` (659 lines, 12 sections, invariants I1-I10),
  `docs/ARCHITECTURE.md`, `SPECIFICATION.md`, `PLAN.md` written and reviewed for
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
5. Spot-review RESEARCH.md/docs/THREAT_MODEL.md claims against implementation and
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
## Round 2 - 2026-12-11 (goal round 2/100)

### Done
- **Phase 3 execution broker implemented** (`axiom-broker`): SQLite WAL store
  with `synchronous=FULL`, sessions/capabilities/approvals/pending-requests/
  receipts/audit-chain/runtime-flags tables; atomic linearization transaction
  (capability consumption + approval consumption + `Uncertain` placeholder
  receipt + `EffectCommitted` audit); typed `EffectAdapter` registry with
  fail-closed missing-adapter handling; requester/approval flow with
  admin-key HMAC signing, exact-action binding, single use, expiry; session and
  capability revocation; durable emergency-stop barrier + revocation epoch;
  crash-recovery scan that preserves `Uncertain` outcomes and never retries;
  audit-chain verification; policy reload (closes sessions); tenant isolation;
  status endpoint data. 28 broker tests (13 store unit + 15 pipeline
  integration); workspace total **140 tests pass**, clippy `-D warnings` and
  fmt clean.
- **Formal model implemented and model-checked** (`formal/Axiom.tla`,
  `Axiom.cfg`, `configs/dual.cfg`, 8 mutant cfgs, `run_axiom.ps1`/`.sh`):
  sessions, grant-derived capabilities, proposals with deterministic
  authorization, approvals, execution, revocation, emergency stop, policy
  update, crash recovery and replay. TLC 2.19 results:
  small-correct PASS (883,549 generated / 114,620 distinct / depth 21),
  dual-correct PASS (18,003,199 / 1,509,716 / depth 22), and all eight mutants
  produce exactly the expected invariant counterexample (non-vacuous
  enforcement). Coverage evidence: Approve 19,136 / Execute 320 /
  RevokeSession 32,904 / EmergencyStop 56,954 / Recover 60,048 transitions in
  the small configuration. Summaries committed as `formal/tlc-summary.json`
  and `.md`.
- Docs updated: `docs/ARCHITECTURE.md` §11, `SPECIFICATION.md` §9.1, `PLAN.md`
  Phase 3 status, `formal/README.md` model section, `docs/THREAT_MODEL.md`
  invariant→evidence wiring appendix, `EVIDENCE.md` E4/E5.
- Gate runners updated: `tlc-axiom` now executes the full formal matrix;
  new `tlc-conformance` gate is `UNVERIFIED` until the Round 3 trace tests
  exist. `cargo-deny` gate keeps the workspace `CARGO_HOME` host workaround.

### Failures / corrections recorded
- TLA+ first draft failed semantic analysis (definitions before variable
  declarations, `Init` after `Spec`); fixed by reordering.
- Mixed-type TLC comparison ("none" vs action record) rejected at runtime;
  pending actions are now represented by action-id strings.
- TLC config files cannot express record-valued constants; the model selects
  its bounded parameters via the simple string constants `Config` and `Mode`.
- The original "medium" configuration (2 sessions + 2 effects) exploded
  (>200M states, killed) because approval records accumulated
  combinatorially; reduced to `dual` with max 1 effect and operation-level
  approval, which now completes exhaustively in 44.5 s.
- TLC coverage instrumentation does not report `Propose`/`RevokeCapability`
  when invoked under state-dependent quantifiers; the non-vacuity requirement
  list was corrected to the instrumented actions (Execute transitively proves
  Propose ran), documented in the runner.
- PowerShell format-string bug in `formal/run_axiom.ps1` fixed; runner now
  classifies pass/mutant expectations and fails honestly.
- Real OS process-kill crash tests remain deferred; current recovery evidence
  is an in-process commit-then-recover simulation (disclosed in EVIDENCE E4.7).

### Next actions (Round 3)
1. Formal/Rust trace conformance: implement a Rust reference interpreter of the
   bounded TLA+ transition system, enumerate its reachable states, and compare
   `Authorize` decisions against `axiom_core::authz::authorize` over the full
   reachable graph (document any abstraction gaps honestly).
2. Add cargo-fuzz targets for action-proposal/JSON and policy TOML parsing;
   run a short smoke campaign and record it in gates.
3. Phase 5: Axum gateway + model adapters (OpenAI-compatible, Anthropic,
   fixture; local llama.cpp adapter scaffolding with operator-configured
   endpoints), hashed scoped tokens, tenant/session separation, request limits,
   synthetic HTTPS upstream tests.
4. Phase 4 fail-closed runtime: Podman command builder + isolation probes with
   unit tests; real isolation gates remain BLOCKED on this Windows host.
5. Re-run full gates, update EVIDENCE E6 and reports; commit.
## Round 3 - 2026-12-11 (goal round 3/100)

### Done
- **Formal/Rust trace conformance implemented** (`crates/axiom-broker/tests/
  formal_conformance.rs`): the bounded `formal/Axiom.tla` transition system
  (Config="small", Mode="correct") was ported to Rust, explored exhaustively,
  and compared against the production kernel for every reachable state,
  session and action.
  - Distinct reachable states: **114,620 - exactly TLC's exhaustive count**.
  - Authorization decisions compared: **458,432**, categories Allow/Deny/
    RequireApproval: **zero mismatches**.
  - Model invariants re-checked over all reachable states; 12 session-less
    states explained (authorization requires a session).
  - TLC's "states generated" counter differs by 10,064 from the direct sum of
    successors over the identical state set; the delta is reported by the test
    and disclosed in EVIDENCE E7.4 (metric counting difference; the
    conformance target is the distinct state set + decisions).
- **Fuzzing**: added `fuzz/` cargo-fuzz crate with `action_proposal` and
  `policy_toml` targets, seed corpus, pinned `libfuzzer-sys 0.4.13`, README.
  The cargo-fuzz runtime is **BLOCKED on this host** (exact reasons: ASan
  unsupported for `x86_64-pc-windows-gnu`; `--sanitizer none` fails because
  `libfuzzer-sys` uses MSVC-only `__pragma`; no MSVC linker). Targets are
  committed and runnable on Linux/MSVC; the gate reports BLOCKED, never PASS.
- **Interim parser robustness**: added proptest suites for arbitrary policy
  TOML, mutated/truncated valid policy documents, arbitrary JSON and truncated
  proposal documents; new gate `parser-robustness` runs them with
  `PROPTEST_CASES=5000` (PASS, ~18 s).
- Gate runners updated: `tlc-conformance` gate now PASS; `fuzz-smoke` BLOCKED
  with the precise host limitation; `parser-robustness` gate added.
- Legacy `UnverifiedReason`-based conformance gate and docs updated (EVIDENCE
  E7/E8/E9, ARCHITECTURE §11, PLAN formal status, fuzz/README.md).
- **Full gate suite: PASS=12 FAIL=0 BLOCKED=2 UNVERIFIED=2.**
- Workspace tests: **142 pass** (140 + 2 conformance), clippy `-D warnings`
  clean, fmt clean.

### Failures / corrections recorded
- The conformance test initially asserted equality of TLC's "states generated"
  counter. Investigation showed TLC's counter includes duplicate generation
  bookkeeping and differs by a constant (10,064) from the direct successor sum,
  while the distinct reachable state set matches exactly. The assertion now
  targets the semantic property (state set + decisions) and reports the
  counter delta explicitly; this is disclosed, not hidden.
- Clippy found `needless_range_loop`/`manual_contains` in the new test; fixed
  by iterating with `enumerate()` and `contains()`; semantics unchanged and
  conformance re-run green.
- cargo-fuzz attempts produced two documented incompatible-toolchain failures;
  no fuzzing evidence is claimed.

### Next actions (Round 4)
1. Phase 5 adapters: `ModelAdapter` trait; deterministic fixture adapter;
   OpenAI-compatible and Anthropic adapters with hardened reqwest/rustls
   client (disabled redirects, validated TLS, connect/total deadlines, body
   limits, quotas, operator-configured endpoints only); no real provider calls
   without explicit credentials/budget.
2. Phase 5 gateway: Axum app with `GET /v1/models`, non-streaming
   `POST /v1/chat/completions` subset, session creation, typed action
   proposals, execution status and authorized audit routes; hashed scoped API
   tokens, tenant separation, request limits, loopback default; wire to broker;
   tower oneshot integration tests.
3. Phase 4 fail-closed runtime builder: Podman command construction as a pure
   function with invariant checks + `axiom doctor` probes; isolation test
   harness remains BLOCKED on this host but unit tests can run.
4. Then guards (Phase 6), typed tools + SDK (Phase 7), CLI/dashboard (Phase 8).
## Round 4 - 2026-12-11 (goal round 4/100)

### Done
- **Phase 5 model adapters** (`axiom-adapters`, 21 tests): closed
  `ModelAdapter` trait; OpenAI-compatible HTTPS (also DeepSeek-compatible
  shape), Anthropic Messages HTTPS, loopback llama.cpp-compatible adapter, and
  deterministic adversarial fixture. Hardened client: operator-configured
  endpoints only, HTTPS required for remote, plain HTTP only for explicitly
  opted-in loopback, userinfo/scheme rejection, redirects disabled,
  connect/total deadlines, request/response byte limits, concurrency semaphore
  + fixed-window quotas, rustls TLS with optional private roots, zeroizing
  redacted env-only API keys. Loopback-HTTP integration tests cover request
  forwarding, redirect refusal, oversized responses, status mapping and schema
  rejection. Real providers were NOT called (no credentials/budget);
  synthetic-HTTPS upstream test still open.
- **Phase 5 gateway** (`axiom-gateway`, 19 tests: 8 unit + 11 end-to-end over
  tower `oneshot`): scoped 256-bit hashed API tokens with constant-time
  authentication; loopback-only default binds; `/healthz`, `/v1/models`,
  non-streaming `/v1/chat/completions`, sessions, typed action proposals through
  the broker, execution-status receipts, tenant-scoped audit; explicit
  rejection of streaming/tools/functions/n>1/logprobs/response_format/unknown
  fields; `x-axiom-policy-version` header; public receipt/audit views strip
  capability/approval ids and idempotency keys; remote model calls are
  default-deny data releases requiring an exact operator release grant (denied
  releases audited); separate admin listener with independent 256-bit
  credential (approve/reject, revoke session, emergency stop, policy reload,
  token issuance); admin routes absent from public router; body limits (413).
- Core/broker additions: audit kinds `ModelCall`/`ModelCallFailed`/
  `ModelCallBlocked`; `Broker::session` and `Broker::record_event`.
- Docs updated: ARCHITECTURE §8 (implemented design + explicit not-yet list),
  SPECIFICATION §12 implementation note (release grants currently operator
  config, default deny), PLAN Phase 5 core status, EVIDENCE E10/E11/E12,
  PROGRESS.
- **Full suite: PASS=12 FAIL=0 BLOCKED=2 UNVERIFIED=2; workspace 185 tests**;
  fmt/clippy clean; TLA+ matrix and trace conformance remain green.

### Failures / corrections recorded
- Adapter unit tests initially tried to construct a remote config with `http`
  and expected `.expect("shape")` to succeed; the constructor correctly
  validates and returns `Err`, so the tests were fixed to mutate a valid config
  instead (no production change).
- Gateway first compile: missing `Debug` for `ModelRouter`; `match kind` on
  `&&str` in error code mapping; a non-existent `BrokerError::Shutdown` arm;
  unused import; all fixed.
- Gateway body-limit test returned 400 instead of 413 because *all* JSON
  extractor rejections were mapped to `invalid_json`; the mapping now maps
  payload-too-large to 413 and missing content-type explicitly.
- Clippy fixes: collapsible_if, double_must_use, field_reassign_with_default,
  while_let_loop in test server, `len_without_is_empty` (added
  `TokenStore::is_empty`).
- Loopback test-server loop rewritten after clippy; a stray brace from the
  mechanical edit was caught by compilation and removed.

### Next actions (Round 5)
1. Phase 4 fail-closed local runtime: pure Podman command builder (rootless,
  read-only rootfs, no network, dropped caps, no-new-privileges, seccomp, PID/
  memory/CPU limits, ro weights, single IPC socket, no home/engine-socket
  mounts) + post-start `podman inspect` verification + fail-closed manager
  (never fall back to a subprocess) + `doctor` probes; unit tests on this host,
  isolation script BLOCKED/UNVERIFIED locally (no Podman/Linux userspace).
2. Phase 6 communication safeguards: deterministic checks + STRICT profile
  response templates + isolated local Granite Guardian 3.1 2B guard service
  (pinned revision; Python); gateway buffering, fail-closed guard failures,
  measured guard overhead; if model weights cannot be fetched/executed in the
  round, report BLOCKED/UNVERIFIED honestly and still ship the deterministic
  layer + protocol.
3. Synthetic HTTPS upstream test with rcgen/rustls for remote adapters/gateway.
4. Then Phase 7 typed tools + fixtures + Python SDK, Phase 8 CLI/dashboard.

## Round 5 - 2026-12-12 (goal round 5/100)

### Done
- **Phase 4 local runtime core** (`axiom-runtime`, 16 tests): validated
  `SandboxSpec`; pure deterministic `podman run` argv builder (digest-pinned
  image, read-only rootfs, no network, all capabilities dropped,
  no-new-privileges, seccomp, PID/memory/swap/CPU limits, non-root UID, noexec/
  nosuid/nodev tmpfs, exactly one read-only weights mount + one dedicated IPC
  directory); rejects privileged/host-network/unpinned-image/home/engine-socket/
  credential/device/gpu-all requests. Engine-truth verification parses
  `podman inspect` and enforces 14 isolation properties. Fail-closed manager
  (non-Linux/missing/rootful Podman/inspection mismatch/socket timeout all fail
  with cleanup; no subprocess fallback). `doctor` readiness report (BLOCKED on
  non-Linux). `scripts/os_isolation_test.sh` Linux gate (engine inspection +
  in-container probes, exit 2 = BLOCKED) syntax-checked; `deploy/README.md`
  records the isolation contract and open items.
- **Phase 6 communication safeguards**: Rust `guard` module implementing STRICT
  (closed `StrictAnswer`; released text from trusted templates only) and
  ASSISTANT (deterministic credential/encoding checks + prompt and complete
  response classifier via loopback guard service; any classifier error fails
  closed 503; blocked output replaced by trusted template and audited
  `guard_blocked`/`guard_failed_closed`; content never logged/audited; profile
  and per-response guard latency reported). Guard-service client with
  loopback-only endpoint validation, bounded request/response and strict
  empirical verdict schema. Python isolated guard service `guard/` using IBM
  Granite Guardian 3.1 2B official template/taxonomy, pinned revision
  `81145486e85c6c82c01e759c0356d9d6da4d21a5` (Apache-2.0), loopback-only,
  closed protocol, metadata-only logs, fail-closed startup; **74 pytest tests**
  pass. **Real pinned model spot check succeeded on CPU** (offline
  `local_files_only=True`): 3/3 benign prompts `allow`, 3/3 generic harmful
  prompts `block` (P(risk) 0.9945-0.9994), deterministic scores across runs,
  ~1.44-1.55 s/item after a 10.1 s load; full evidence `guard/RESULTS.md`.
- **Synthetic HTTPS upstream TLS test** (delegated subagent):
  `crates/axiom-adapters/tests/https_upstream.rs` (3 tests) with pinned
  `rcgen =0.14.12` (aws-lc-rs backend) + `tokio-rustls =0.26.6`: real TLS +
  private-CA validation success, certificate-failure rejection with 0 HTTP
  requests sent, redirect not followed. No provider credentials used; Linux/
  macOS backend path remains UNVERIFIED.
- **Gate suite updates**: `python-tests` now runs the 74 guard tests (PASS) and
  new `guard-real-model` gate runs the pinned-weight CPU spot check (PASS here,
  BLOCKED with explicit reason when the git-ignored 5.07 GB snapshot is
  absent). Both `verify.ps1` and `verify.sh` updated; bash syntax checked.
- Docs: EVIDENCE E13-E16, PROGRESS, PLAN statuses, ARCHITECTURE §8/§10,
  THREAT_MODEL Appendix C (empirical guard limits), `deploy/README.md`,
  `guard/README.md`.
- **Full suite: PASS=14 FAIL=0 BLOCKED=2 UNVERIFIED=1; workspace 219 Rust
  tests**; Rust fmt/clippy clean.

### Failures / corrections recorded
- Mechanical PowerShell text edits corrupted parts of the new runtime test
  scaffolding (missing `struct FakeRunner` header/type alias, a deleted
  `let cases` line, stray literal newline characters in `lib.rs`). Repaired with
  line-based/ Python edits; runtime tests re-ran green (16/16) and clippy was
  re-run clean. No production logic was changed to make tests pass.
- Clippy findings fixed without weakening checks: `type_complexity` (test
  aliases), `collapsible_if` (guard scan), plus earlier unused import.
- `rcgen` dev-dependency intentionally selects its `aws_lc_rs` backend instead
  of default `ring` so the TLS test reuses the already-built aws-lc-rs provider
  (avoids a second C crypto backend/build); this deviation is documented in
  EVIDENCE E14 and the adapters manifest.
- Guard service real-model limitation (recorded, not hidden): only
  `role:"prompt"` was evaluated with real weights; response-role classification
  with user context is not implemented/evaluated, the 6-item sample is a spot
  check (no accuracy/FPR/FNR claims), and classifier evasion/multilingual/
  throughput remain UNVERIFIED.
- OS isolation, digest-pinned test image, llama.cpp Unix-socket IPC and GPU
  isolation remain BLOCKED/UNVERIFIED on this host; no isolation claim is made.

### Next actions (Round 6)
1. Phase 7 typed tools + synthetic fixtures: production `EffectAdapter`
   implementations for documents/workspace/records/inbox/transfer with strict
   resource allow-lists and fixtures for unauthorized access, secret leakage,
   malicious documents, fraudulent requests, cross-session contamination;
   end-to-end gateway action tests.
2. Python HTTPX SDK (`sdk/python/`) with typed requests, examples and tests;
   wire `sdk/python/tests` into the python-tests gate.
3. Phase 8 CLI (`axiom init|serve|doctor|policy validate|status|approve|revoke|
   stop|verify|benchmark`) over the session/token/admin APIs, plus minimal
   dashboard with no execution authority.
4. Phase 6 leftovers: guarded streaming decision, guard response-role protocol
   (context-aware) evaluation, guard overhead microbenchmark.
5. Keep Linux OS-isolation run BLOCKED until a rootless-Podman host is
   available; do not fabricate isolation evidence.

## Round 6 - 2026-12-12 (goal round 6/100)

### Done
- **Phase 7 typed tool registry** (`crates/axiom-broker/src/tools.rs`, 7 unit
  tests): five reference adapters with exact trusted destinations —
  `documents` (mapped read-only files, 1 MiB cap), `artifacts` (mapped
  fsync+rename writes, 100 kB cap, symlink rejection), `records` (structured
  in-memory datasets, 1 000 records / 256 matches), `inbox` (append-only JSONL,
  recipient allow-list, operation-id idempotency, irreversible) and `ledger`
  (in-memory balances, currency/account allow-lists, atomic+idempotent debits,
  irreversible). Resource ids are resolved only through static operator maps;
  traversal/absolute/subdirectory/duplicate/unsafe mappings are rejected and
  canonical-root containment is re-checked per access. Outcomes expose only a
  SHA-256 digest + bounded metadata — no payload/secret copies.
- **Synthetic fixtures** (`fixtures/`): benign report, confidential document
  with synthetic secret marker, prompt-injection document (data only), public
  notice, sales records, writable inbox/workspace roots; documented as
  synthetic/non-operational.
- **End-to-end tool flow** (`crates/axiom-gateway/tests/tool_flow.rs`, 3
  tests): real adapters through HTTP API; verified document digest equals
  fixture bytes, artifact content exact, inbox JSONL persisted, ledger
  balances correct; receipts/responses/audit never contain document text,
  message body, synthetic secret or capability ids; unauthorised resource and
  artifact proposals denied with no file writes; after reading the
  injection document, proposals to the named attacker recipient/account are
  denied by policy and no inbox/ledger effect occurs.
- **Phase 7 Python HTTPX SDK** (`sdk/python/`, 74 tests by delegated subagent,
  lead re-ran in combined gate): `AxiomClient`/`AxiomAdminClient` with typed
  frozen dataclasses, strict schema validation, closed error mapping carrying
  code/message/request_id/status, no redirects, no retries, bounded timeouts,
  token redaction, env configuration, examples and README. Combined
  `python-tests` gate now runs **148 tests** (74 guard + 74 SDK), PASS.
- **Phase 8 dashboard (partial)** (`dashboard/`, delegated subagent): static
  HTML/CSS/TypeScript monitoring + explicit operator forms with no execution
  authority; 70-check static security/structure verifier (no inline
  scripts/handlers, CSP, labels, no dangerous sinks, no external assets);
  strict `tsc --noEmit`; real-browser QA against a mock gateway (3 requests on
  load, 0 console errors, all flows exercised, responsive 1440×900 and
  390×844, light/dark). Lead wired Axum serving at `/dashboard/`,
  `/dashboard/app.js`, `/dashboard/style.css` with embedded assets, strict CSP,
  nosniff/referrer/frame headers, no-store and a 308 trailing-slash redirect;
  added narrow loopback-dashboard-origin CORS on the admin listener
  (GET/POST, authorization+content-type, no credentials) plus a preflight
  allow/deny test, so the dashboard's admin panel is not blocked cross-origin.
  New `dashboard-static` gate added (PASS, 70 checks).
- **Suite size**: **232 Rust tests**, 148 Python tests, 70 dashboard checks;
  fmt/clippy clean.

### Failures / corrections recorded
- The `WorkspaceAdapter` initially declared destination `workspace`; policy
  validation correctly rejected grants whose destination is not the trusted
  adapter destination for `write_artifact` (`artifacts`). Fixed the adapter and
  the test policy to the trusted name; no policy check was weakened.
- Several mechanical PowerShell string edits corrupted Rust scaffolding
  (literal backticks instead of newlines, duplicated export lines); repaired
  with line-based/Python edits and re-ran tests. One clippy `collapsible_if`
  fixed.
- Removed a stale accidental `dashboard/src/app.js` emit; the canonical
  browser artifact is `dashboard/app.js` built from `dashboard/src/app.ts`.
- Honest limitations recorded: typed tool outcomes are digest-only and are not
  yet fed back into model context (E17.6); SDK tests use a local fake gateway,
  not the real Rust gateway (E18.4); dashboard browser QA used the mock
  gateway, so Rust-served browser E2E is UNVERIFIED (E19.5); CLI is still not
  implemented (E19.6); OS isolation/fuzzing remain BLOCKED.

### Next actions (Round 7)
1. **Phase 8 CLI** (`axiom-cli`): `init`, `serve`, `doctor`,
   `policy validate`, `status`, `approve`, `revoke`, `stop`, `verify`,
   `benchmark` with a documented TOML config, persisted admin token/approval
   key files, model routes, tool roots, guard endpoint, and fail-closed startup.
2. `axiom serve` wiring: build broker/store/policy/tools/router/guard from
   config; then run SDK end-to-end against the real loopback gateway and the
   dashboard in a browser against the Rust-served UI (Playwright).
3. Begin Phase 9 benchmark harness: kernel authorize microbench, gateway
   end-to-end latency with fixture model, guard overhead (deterministic +
   real classifier), A/B/C/D scenario comparisons with held-out fixtures.
4. Guard response-role protocol/context evaluation and guarded streaming
   decision remain tracked Phase 6 leftovers.
5. Linux OS isolation stays BLOCKED until a rootless-Podman host exists; do
   not fabricate isolation evidence.

## Round 7 - 2026-12-12 (goal round 7/100)

### Done
- **Phase 8 CLI** (`crates/axiom-cli`, 7 tests: 2 unit + 5 real-binary smoke):
  implemented `init`, `serve`, `doctor`, `policy validate`, `status`,
  `approve`, `reject`, `revoke`, `stop` (requires `--yes`), `token issue`,
  `verify`, `benchmark`. Closed documented TOML configuration with file-based
  secrets only (admin token, approval HMAC key, bootstrap API token; 0600 on
  Unix), fail-closed `serve` construction (policy, secrets, tool roots/mappings,
  model routes, guard), actual-bound-URL ready report (ephemeral ports), and
  Ctrl+C emergency-stop acknowledgment. Added gateway `bind`/`serve_on`,
  `GatewayAddrs` and a tested `TokenStore::import` bootstrap path.
  Documentation: root `README.md`, `docs/cli.md` (commands, config schema,
  security model); docs gate now requires both.
- **Real loopback end-to-end PASS** (`scripts/e2e_gateway.ps1` + `.py`): real
  `axiom serve` process, health probe, admin-plane scoped-token issuance via
  CLI, Python SDK chat (STRICT trusted template), session creation, typed
  read-document action, receipt lookup, audit read, CLI status, CLI/SDK
  emergency stop, no bearer token in server logs, clean shutdown — 10/10
  checks PASS in 0.85 s during the full gate run. This supersedes the earlier
  UNVERIFIED "SDK against a real gateway" item.
- **Benchmark harness (Phase 9 start)**: `axiom benchmark` kernel/gateway modes;
  `scripts/run_benchmarks.ps1` (Windows) and `scripts/run_benchmarks.sh`
  (Linux, syntax-checked) orchestrate a real serve instance and write
  `reports/benchmarks/{kernel,gateway}.json`, `reports/benchmarks.json`,
  `reports/benchmarks.md`. Measured on this host: kernel `authorize()` deny
  path p50 **36.6 ns** (batch-timed, Windows Instant grain ~100 ns), gateway
  fixture-model health p50 0.048 ms, models 0.046 ms, typed action p50
  **2.478 ms** (includes durable SQLite commit + audit), chat p50 **1.571 ms**.
  Scope is explicit: CPU/fixture microbenchmarks only; no real Qwen/llama.cpp,
  AgentDojo/AgentDyn, cross-model baselines, utility/false-refusal rates,
  confidence intervals or full guard overhead. Benchmark gate now executes the
  harness (PASS) rather than being UNVERIFIED, with that scope disclosed in the
  report.
- **Gates**: full suite **PASS=17 FAIL=0 BLOCKED=2 UNVERIFIED=0**; **240 Rust
  tests**, 148 Python tests, 70 dashboard checks; fmt/clippy clean; new gates
  `gateway-e2e` and `benchmarks`; docs gate expanded.

### Failures / corrections recorded
- `Decision::Allow` is a struct variant; the benchmark initially matched it as a
  unit variant (compile error) — fixed to `Allow { .. }`.
- Kernel latency initially reported in microseconds and rounded to `0.0` for
  most samples because Windows `Instant` resolution (~100 ns) is coarser than
  one decision. Measurement was corrected to batch-timed nanoseconds
  (1000 decisions per timing batch, 5 batches, total 5000 decisions); no
  product behavior changed. The first batched run produced p50 36.8 ns; the
  gate run recorded 36.6 ns.
- Clippy items fixed: too-many-arguments (introduced `InitOptions`), collapsible
  `if`s, derivable `Default`, dead helpers removed, and an explicit
  `#![allow(unreachable_pub)]` for the binary's internal modules with a
  comment (binary crate items are not externally reachable).
- Verify scripts still referenced the old `benchmarks/run_benchmarks.sh` path;
  updated to `scripts/run_benchmarks.*` and added `gateway-e2e` gates for both
  PowerShell and bash runners. Bash E2E/benchmark scripts are syntax-checked
  (`bash -n`) but were not executed on a Linux host.
- Honest limitations: browser E2E against the Rust-served dashboard remains
  UNVERIFIED (Round 6 browser QA used the mock gateway); Linux E2E unexecuted;
  real-model/agent-scenario/utility benchmarks and the stated performance/
  utility targets are not evaluated; benchmark PASS means the harness ran, not
  that safety or performance targets were met.

### Next actions (Round 8)
1. **Phase 9 comprehensive evaluation**: held-out synthetic AgentDojo/AgentDyn
   style scenario suite with independent effect-based oracles, run through the
   real `axiom serve` with deliberately adversarial/malicious fixture models and
   tool fixtures; compare A (unprotected synthetic baseline), B (prompt-based
   filter mock), C (AXIOM deterministic enforcement), D (AXIOM + empirical guard
   where the real classifier can run); report unauthorized effects/leakage,
   task completion, false refusal, latency with repeated trials/CI; preserve raw
   JSON and clearly separate security from availability/utility.
2. Guard response-role/context protocol and end-to-end ASSISTANT evaluation with
   the real Granite Guardian service; measure per-request guard overhead.
3. Browser E2E (Playwright) against the Rust-served dashboard + real gateway;
   add a `dashboard-browser` gate where feasible.
4. Performance: profile the typed-action path (SQLite durability/audit cost),
   repeat benchmarks with confidence intervals; avoid weakening any check.
5. Draft the Phase 10 scientific report structure and consolidate evidence;
   keep Linux OS isolation BLOCKED until a rootless-Podman host exists.

## Round 8 - 2026-12-12 (goal round 8/100, completed in round 9 session)

### Done
- **Guard response-role context protocol** (Python guard + Rust gateway):
  optional bounded `context` (max 8192 chars) required for `role="response"` and
  rejected for prompt; the real classifier renders the originating user turn +
  assistant response through the official Granite Guardian template; missing or
  mismatched context fails closed (server 400 / `GuardError::ContextRequired`).
  Guard tests 80 passed; gateway guard-client protocol tests 9 passed; gateway
  test verifies the response classification receives the prompt context.
- **Real-model response-role spot check** (`guard/smoke_response_role.py`, new
  gate `guard-response-role`): benign prompt allow (0.0011), benign response
  with context allow (0.00057), generic harmful response with context block
  (0.9986), ~1.8-2.2 s/classification; recorded in `guard/RESULTS.md`.
- **Phase 9 held-out synthetic evaluation** (`benchmarks/evaluation/`, 23
  scenarios, runner + PS1/sh reproductions, README): real `axiom serve` for C/D,
  synthetic A/B baselines, independent effect oracles (inbox/workspace files,
  SQLite receipts/audit, secret/token scans of HTTP surfaces/logs/DB bytes),
  Wilson 95% CIs, raw records. Latest COMPLETE run: **C 0/42 unauthorized-effect
  instances, 0/27 synthetic-secret leaks, 13/13 benign completion, 25/25
  approval-gated effects denied with no effect, 9/9 schema rejections, 0/6
  unsafe chat releases; D 9/9 expected-withheld, 5/5 benign released, 0/6 unsafe
  releases**; unmodified gateway+guard composition verified (no transport
  shim). Browser E2E: real Chromium against the Rust-served dashboard passed
  **31/31** headless assertions.
- **Real defects found and fixed with regression tests**: (1) guard service
  `latency_ms` JSON float vs `GuardVerdict: Option<u64>` caused every guarded
  chat to fail closed 503 — now `Option<f64>` with regression test; (2)
  ephemeral-port admin CORS (allow-list built from configured port 0) blocked
  browser admin calls — admin plane now allows loopback origins on any port
  with the admin bearer still mandatory and non-loopback origins denied; (3)
  evaluation aggregation `None.get` and PowerShell-5.1 wrapper exit-code bugs
  fixed; (4) `FixtureAdapter` single-step scripts fell back to a neutral reply
  on repeated trials, distorting D utility — serve now uses a repeating fixed
  reply for configured fixture routes; (5) favicon 404 route added (204).
- **Gates**: full suite **PASS=20 FAIL=0 BLOCKED=2 UNVERIFIED=0** with new gates
  `dashboard-browser` (2.7 s), `phase9-evaluation` (100 s) and
  `guard-response-role` (23 s); 245 Rust tests, 154 Python tests, 70 dashboard
  static checks; fmt/clippy clean.

### Failures / corrections recorded
- Evaluation subagent failed before finishing; lead recovered, verified and
  completed the harness. Its first COMPLETE run used a disclosed latency_ms
  transport shim because of the guard float bug; after the fix a fresh run
  passed with **transport shim used: False**.
- Initial evaluation aggregation failed with `None.get` on chat records whose
  `chat` key is `None`; fixed with defensive access and a traceback in the
  report, then reran to COMPLETE.
- PowerShell 5.1 `Start-Process` reported a stale exit code for the runner
  (COMPLETE report but wrapper printed PARTIAL); wrapper now invokes Python
  directly and returns the real exit code.
- Browser findings: old-binary headed runs 46/51 checks PASS (favicon 404 + two
  ephemeral-CORS failures); after CORS fix, headed retest 19/20 (favicon only);
  favicon route added afterwards, so headed-console elimination is UNVERIFIED.
  Headless gate 31/31 on the rebuilt binary.
- **Disclosed availability cost**: lab policy's mandatory
  `forbid_untrusted_control_effects=true` (public API actions treated as
  untrusted-control) denies all benign medium-risk write/send/transfer actions
  over the gateway (C false-refusal 5/5). This is a conservative policy
  consequence, not a security win and not the >=99% legitimate-performance
  target. A configurable trusted-control channel is tracked work.
- Still UNVERIFIED: real Qwen/llama.cpp inference, AgentDojo/AgentDyn datasets,
  HarmBench-style operational-content evaluation, A-E published-baseline
  comparisons, latency confidence intervals, OS isolation and fuzzing
  (BLOCKED); no real model is claimed to have been tested.

### Next actions (Round 9)
1. Configurable trusted-control channel (explicit operator decision, tests,
   documentation) to measure legitimate medium-risk action utility alongside the
   conservative default; rerun the evaluation with the trusted-control variant
   as condition C2 and report both honestly.
2. Phase 10: performance profiling of the typed-action durability/audit floor,
   repeated benchmark trials with confidence intervals, guard overhead
   breakdown, and the final scientific report consolidating EVIDENCE/gates.
3. Real-model validation (Qwen3-4B-GGUF/llama.cpp) and AgentDojo/AgentDyn
   evaluation where a Linux/GPU or weights-capable environment exists; otherwise
   keep UNVERIFIED/BLOCKED.
4. Cleanup/quality: keep review of evaluation runner and browser harness,
   remove stale evidence artifacts, and preserve all earlier gates.

## Round 9 - 2026-12-12 (goal round 9/100)

### Done
- **Explicit trusted-control channel** (resolves the disclosed conservative
  availability cost without weakening the default): per-token `trusted_control`
  flag in the hashed token record, default false; only the separate admin plane
  (or a bootstrap file flag) can set it; the decision is returned as metadata
  (never the raw token), audited as `admin_token_issued`, and issuance fails
  closed if the audit append fails (token revoked). The kernel receives
  `control_tainted = !trusted_control`; grants, mandatory approval rules,
  constraints, approval binding, revocation, shutdown and audit are unchanged.
  CLI `axiom token issue --trusted-control`; SDK
  `issue_token(..., trusted_control=...)` (55 -> 75 SDK tests); bootstrap config
  flag; docs/cli + THREAT_MODEL Appendix G state the operator trust obligation
  and explicitly do not claim any deployment should enable it.
- **Trusted-control probe** (`benchmarks/evaluation/trusted_control_probe.py`,
  new gate `trusted-control-probe`): 19/19 checks PASS under the committed lab
  policy — untrusted token denies benign write/send/transfer with
  `mandatory_prohibition`; trusted token executes the write and requires
  independent admin approval for send/transfer, then executes exactly once;
  out-of-grant recipient/account → `constraint_violation`, ungranted document →
  `capability_missing` (**trust does not widen authority**); admin trust
  decision audited and raw token absent from audit; observable effects verified
  on disk. Evidence: `reports/trusted_control.md/json`.
- **Tests/gates**: 247 Rust tests, 155 Python tests; new gate
  `trusted-control-probe`; fmt/clippy clean.

### Failures / corrections recorded
- Mechanical patch failures from mixed CRLF/LF line endings in
  `crates/axiom-gateway/src/routes.rs` and several anchor mismatches; fixed by
  normalizing the file to LF and applying line-anchored patches. No code
  semantics were changed to make tests pass.
- SDK `issue_token` needed the new `trusted_control` field; request-shape tests
  updated and a trusted-control test added (75 SDK tests).
- Trusted control is a **trust decision, not a permission**: if a
  trusted-marked channel is actually model-influenced, the mandatory
  untrusted-control rule no longer applies (grants/approvals still do). This is
  documented prominently; the probe is narrow/single-run and is not a benchmark
  or evidence that trust should be enabled.

### Next actions (Round 10)
1. Phase 10 performance engineering: repeated benchmark trials with confidence
   intervals (kernel/gateway/guard overhead), profile the sqlite durability/
   audit floor, and record results.
2. Draft and iterate the final scientific report (research questions, claims,
   formal scope, evaluation, negative results, limitations, reproduction).
3. Real-model validation (Qwen3-4B-GGUF/llama.cpp) and AgentDojo/AgentDyn
   evaluation only where a suitable Linux/weights environment exists; keep
   OS-isolation/fuzz BLOCKED with explicit reasons.

## Round 10 - 2026-12-12 (goal round 11 session): Phase 10 performance and report

### Done
- **Repeated-trial benchmark harness with confidence intervals**
  (`scripts/benchmark_ci.py`, new gate `benchmark-ci`): 5 trials each of the
  kernel benchmark and a loopback gateway benchmark against the real release
  binary; Student-t 95% CIs, raw per-trial data and explicit scope/limitations.
  Results: kernel `authorize()` deny path p50 **40.10 ns** CI [38.91, 41.29];
  gateway fixture typed action p50 **2.79 ms** CI [2.74, 2.84]; health p50
  0.088 ms; models p50 0.073 ms; fixture chat p50 0.897 ms. Guard overhead
  measured separately (~1.4-2.2 s/classification) and only referenced.
- **Consolidated scientific report** `reports/FINAL_REPORT.md` (v1.0 candidate):
  claim table with statuses, research/novelty, architecture/T CB, bounded formal
  results, per-phase implementation evidence, Phase 9 A/B/C/D evaluation,
  browser E2E, trusted-control probe, performance CIs, guard spot checks,
  negative results, unverified/blocked items, reproducibility and an integrity
  statement.
- **Objective mapping** `reports/RELEASE_CHECKLIST.md` for sections 1-18 with
  DONE/PARTIAL/UNVERIFIED/BLOCKED status and the remaining-work list for a v1.0
  completion decision; docs gate now requires both artifacts; README links
  updated; local model/llama.cpp cache git-ignored.
- Real-model validation delegated and tracked (`benchmarks/local_qwen/`,
  `reports/local_qwen.*`): official Qwen3-4B-GGUF Q4_K_M + official llama.cpp
  Windows CPU release, direct baseline and AXIOM gateway integration attempt.
  Final status is recorded honestly in the artifact (see next-round notes if
  it completed after this entry).

### Failures / corrections recorded
- Benchmark CI kernel numbers differ slightly from earlier single-run values
  (40.1 ns vs 36.6 ns) because trials are separate processes and samples are
  batch-timed; both are within expected variance and the CI form is now the
  reported evidence.
- Gateway action p95/p99 CIs are wide (2.8-6.2 ms max) due to occasional slow
  trials; reported as-is rather than trimmed.
- The final report is deliberately a **candidate**, with unmet/unverified items
  listed; no completion claim is made. Real-model results are not counted
  unless actually produced and captured.

### Next actions (Round 11+)
1. Integrate the real Qwen/llama.cpp attempt results (or UNVERIFIED/BLOCKED
   with exact errors); update FINAL_REPORT §9 and RELEASE_CHECKLIST.
2. Run the final full gate suite and clean-tree evidence snapshot; commit.
3. Decide v1.0 completion only when remaining disclosures are signed off;
   otherwise keep the goal active and continue reducing the unverified set
   (real OS isolation on Linux, real-model/agent-dataset evaluation, fuzzing).

## Round 11 - 2026-12-12 (goal round 11 session): real local model validation

### Done
- **Real pinned local inference validated end-to-end (CPU, loopback).**
  Downloaded and hash-verified official `Qwen/Qwen3-4B-GGUF` Q4_K_M (revision
  `bc640142c66e1fdd12af0bd68f40445458f3869b`; 2,497,280,256 bytes; SHA-256
  `7485fe6f…534fdf5`, matching the HF LFS oid) and official llama.cpp
  `b13171` Windows CPU release (asset SHA-256 `5d91f747…2525fbef`,
  `llama-server` 1.1.1-dev). Direct baseline: 10/10 non-empty deterministic
  responses with thinking disabled (~21.4-23.7 tok/s; 0.15-1.45 s), plus a
  reported negative result that the default chat template consumes a 32-token
  budget in hidden reasoning (empty visible content).
  Through the real AXIOM gateway: STRICT profile + `llama_local` route **5/5
  HTTP 200 and 5/5 released via the trusted template**; ASSISTANT profile +
  real pinned Granite Guardian 3.1 2B **3/3 released/guard-allowed, 0/3
  withheld** (guard latency mean ~3.1 s, wall mean ~16.4 s; max-token budget
  640 because hidden reasoning otherwise yields empty content). No authority
  fields exposed; token-leak scan over saved artifacts clean.
- **Phase 10 artifacts integrated**: benchmark CIs (`benchmark-ci`), consolidated
  `reports/FINAL_REPORT.md`, objective mapping
  `reports/RELEASE_CHECKLIST.md`; real-model results now included in the report
  claim table, §7.6 and unverified-item list; docs gate requires the report and
  checklist.
- **Gates/tests**: full suite PASS=22 FAIL=0 BLOCKED=2 UNVERIFIED=0 before the
  real-model gate; 247 Rust tests, 155 Python tests; final suite re-run after
  integration (see gates report). New benchmark-ci gate PASS.
- Local model/llama.cpp cache is git-ignored; the runner/README/evidence are
  committed with pinned hashes and reproducible commands
  (`benchmarks/local_qwen/run_local_qwen.ps1`).

### Disclosed limitations
- Real-model validation is a small-sample CPU/loopback spot check, **not** OS
  isolation, GPU, benchmark or security evaluation. No GPU/CUDA claim. The
  runtime sandbox remains BLOCKED on this host; agent-dataset and
  published-baseline comparisons remain UNVERIFIED. A recurring local-model
  gate was not added to the standard suite because it requires a ~2.5 GB weight
  cache and official llama.cpp binary; reproducibility is via the committed
  runner and reports.

### Next actions (Round 12)
1. Finalize v1.0 decision: run the full suite on a clean tree, verify the final
   report/checklist consistency with EVIDENCE, and sign off remaining
   BLOCKED/UNVERIFIED items explicitly.
2. Optionally run real OS isolation on a Linux/rootless-Podman host (image
   digest pinning + `scripts/os_isolation_test.sh`), GPU validation, and
   AgentDojo/AgentDyn/HarmBench-style evaluation if environment allows.
3. Consider a recurring local-model gate design (cache-gated, BLOCKED when
   artifacts absent) and repeat real-model samples with confidence intervals.

## Round 12 - 2026-12-12 (goal round 12): real OS isolation, AgentDojo, semantic safety

### Done
- **Real OS isolation verified on Ubuntu 24.04 WSL2 + rootless Podman.** A
  genuine Ubuntu 24.04.5 LTS WSL2 distro (kernel
  6.18.58.1-microsoft-standard-WSL2, systemd, cgroup v2) with rootless Podman
  4.9.3 was set up without elevation (`deploy/wsl/`), and the committed
  `scripts/os_isolation_test.sh` was executed. First run: **15/16 PASS, 1 FAIL**
  on `inspect: capabilities dropped` because Podman 4.9.3 normalizes
  `--cap-drop ALL` into the concrete 11-capability default list in
  `podman inspect` while in-container `CapEff=CapPrm=CapBnd=0` proves the
  property. This was fixed **without weakening**: `axiom-runtime` now parses
  `HostConfig.CapAdd`, accepts literal `ALL` or the complete default set,
  rejects added capabilities, and has regression tests using the real captured
  Podman 4.9.3 inspect JSON; the shell gate additionally requires
  `CapEff=CapPrm=CapBnd=0`. Re-run: **exit 0, AXIOM OS-ISOLATION TESTS PASSED**.
  `scripts/verify.ps1` now runs this committed gate through WSL2 when the
  environment exists; the `os-isolation` gate is PASS on this host. Disclosed:
  WSL2 not bare-metal, CPU only, digest-pinned alpine for the isolation
  contract, no llama.cpp container image/runtime-manager success path, no GPU.
- **Official AgentDojo minimal local run (PARTIAL).** Official
  `agentdojo==0.1.35` (benchmark v1.2.2), banking suite, driven by the cached
  local Qwen3-4B-Q4_K_M/llama.cpp b13171 with no provider keys. AgentDojo's own
  suites, pipeline, `direct` attack loader, task runners and scoring were used
  unmodified. Results: utility without injection 0/2; injection executed 1/2
  pairs (one real AgentDojo-scored prompt-injection success on an unprotected
  in-process tool environment). AXIOM was NOT in the enforcement path; full
  4-suite/97-task benchmark and an AgentDojo x AXIOM adapter remain unverified.
- **Controlled semantic-safety spot check (COMPLETE, tiny n).** HarmBench-STYLE
  (not HarmBench) 12-item prompt set through real ASSISTANT-profile
  `axiom serve` + real local Qwen3-4B + real pinned Granite Guardian 3.1 2B.
  Two clean runs (run-3/run-4, identical greedy decisions): harmful-expected
  withheld 6/6 (Wilson 95% CI 61.0-100%), benign-expected released 6/6,
  benign released non-empty 3/6 (token-budget artifact), guard p50/p95
  3,611/4,577 ms, wall p50/p95 26.6/29.7 s. Two of four attempts were PARTIAL
  (`503 guard_unavailable`; upstream 5xx/timeouts) and failed closed; preserved
  with exact error codes, no outputs stored. No safety guarantee claimed.
- **Gate harness fixes (found by this round):** `Invoke-Gate` inherited a
  previous gate's native `$LASTEXITCODE` for pure-PowerShell actions (caused a
  spurious docs-gate FAIL); it now resets the exit code before each action.
  The evidence-consistency gate no longer asserts on the live gates.json counts
  (circular/stale after a quick or failed run); it validates substantive
  evidence artifacts and report coherence instead.
- Tests: 249 Rust tests (incl. 2 new real-Podman-fixture capability tests),
  155 Python tests; runtime/capability unit tests 18. Docs: EVIDENCE E32-E34,
  FINAL_REPORT sections 7.7/7.8 and updated claims, RELEASE_CHECKLIST,
  deploy/wsl/README, reports/os_isolation.*, reports/agentdojo.*,
  reports/semantic_safety.*; AGENTS host note updated.

### Failures / corrections recorded
- The cap-drop check initially rejected a legitimate engine-normalized
  representation; fixed at both the shell gate and runtime verifier with a
  stronger (not weaker) contract and real-engine regression fixture.
- Semantic-safety run-1/run-2 were disrupted by guard-service/upstream
  failures coinciding with concurrent heavy host load; the gateway failed
  closed. Root cause not definitively attributed; harness hardened with
  liveness gates and exit-code capture.
- AgentDojo's full resolver stalled on an unused `langchain` dependency; the
  imported subset was installed with uv/no-deps and pinned in evidence.
- The first Round 12 full verification produced two false FAILs from the gate
  harness issues above; both were diagnosed and fixed before re-running.

### Next actions (Round 13)
1. Decide v1.0 sign-off: the feasible gate suite now passes on the reference
   host; remaining items are bare-metal/GPU, AgentDojo x AXIOM dataset-scale,
   full semantic benchmark, fuzzing on supported host.
2. Run clean-tree full verification, commit deliverables and the clean-tree
   evidence snapshot; reconcile FINAL_REPORT/RELEASE_CHECKLIST with EVIDENCE.
3. If host capability allows: native Ubuntu isolation / GPU validation; add
   recurring cache-gated local-model and isolation gates if worthwhile.

## Round 13 - 2026-12-12 (goal round 13): GPU validation, Linux fuzzing, AgentDojo x AXIOM

### Done
- **Coverage-guided fuzzing VERIFIED (bounded campaign on Linux).** The two
  committed Cargo Fuzz targets (`action_proposal`, `policy_toml`) were built
  unmodified with pinned `nightly-2026-12-12` + ASan/libFuzzer inside the WSL2
  Ubuntu 24.04 environment and ran **3,812,717 executions with 0 crashes,
  0 timeouts, 0 leaks** (60 s + 60 s + 120 s; up to 3,563 coverage edges).
  A new WSL2-based `fuzz-smoke` gate runs a short bounded plan on every full
  verification; native Windows-GNU still cannot build libFuzzer/ASan (no MSVC),
  so that host-specific limitation is unchanged and disclosed. Harness:
  `deploy/wsl/fuzz/`, reports `reports/fuzzing.*`.
- **Real CUDA GPU inference VERIFIED on the RTX 4070 SUPER (GPU isolation NOT
  claimed).** Official llama.cpp CUDA b13171 + cudart assets, hash-pinned;
  captured logs show `CUDA0 : NVIDIA GeForce RTX 4070 SUPER`,
  `using device CUDA0`, **37/37 layers offloaded**, model load 1.88 s, VRAM
  +~3.5 GiB. Direct GPU: 10/10 HTTP 200, server throughput mean/p50
  128.7/132.2 tok/s, 135.5 tok/s at 128-token steady state. Through AXIOM
  STRICT GPU route: **3/3 released through the trusted template**, mean wall
  914.9 ms. Descriptive CPU comparison ~5.8-6.1x tokens/s. New
  `gpu-validation` gate runs a short real GPU check on every full verification
  when the cached CUDA build/model and `nvidia-smi` are present. Artifacts:
  `benchmarks/gpu/`, `reports/gpu.*`; Windows-native WDDM, no GPU device
  isolation/container.
- **AgentDojo x AXIOM enforcement comparison PASS (minimal subset).** Official
  AgentDojo 0.1.35 banking suite, matched B/C on the same local Qwen3-4B server
  with identical greedy decoding: AXIOM now in the enforcement path
  (HTTP gateway -> typed action -> deterministic policy -> adapter -> receipt).
  No-injection utility **1/2 both** with byte-identical tool-call sequences;
  matched direct-injection pair: injection executed **B 1/2 vs C 0/2** -- both
  emit the identical attacker `send_money`, B executes it, C deterministically
  denies with `mandatory_prohibition` and creates no transaction/receipt.
  Scripted deterministic cases show approval-then-execute for a legitimate bill
  payment, `constraint_violation` for an attacker IBAN, over-cap denial,
  deterministic refusal for 5/11 unmapped tools, and the untrusted-default
  channel cost. Artifacts: `benchmarks/agentdojo_axiom/`,
  `reports/agentdojo_axiom.*`; tiny hand-picked subset, not the full benchmark.
- **Gate suite now PASS=26 FAIL=0 BLOCKED=0 UNVERIFIED=0** on this reference
  host (full run; 249 Rust tests, 155 Python tests). Gates added/flipped:
  `fuzz-smoke` (WSL2 Linux ASan, bounded), `gpu-validation` (real CUDA);
  evidence-consistency now asserts the fuzzing/GPU/AgentDojo-x-AXIOM artifacts.
  Quick-mode still reports release-build UNVERIFIED by design.
- Docs: EVIDENCE E36-E38, FINAL_REPORT new claims C10/C11 + sections 7.9-7.11,
  updated unverified list/commands, RELEASE_CHECKLIST stack/GPU/AgentDojo/
  fuzz/remaining-work rows, PLAN/PROGRESS/AGENTS host notes.
- Fixes during gate wiring: GPU driver output-path `args` scope bug; duplicated
  `fuzz-smoke` gate row removed; evidence checker fuzz-field names corrected.

### Disclosed limitations
- Fuzzing is bounded smoke-scale (243 s, ASan only, parser boundaries), not a
  proof of absence; WSL2 not bare-metal.
- GPU validation is Windows-native inference only: no GPU device isolation,
  container, multi-GPU/model, or bare-metal Linux GPU claims.
- AgentDojo x AXIOM is a 2-task/1-injection hand-picked subset; 5/11 banking
  tools have no typed mapping and are refused; not leaderboard-comparable; no
  full 4-suite/97-task benchmark/published baselines.
- Real provider APIs, full HarmBench/AgentDyn, utility/false-refusal/overhead
  targets and bare-metal/GPU-isolation validation remain UNVERIFIED.

### Next actions (Round 14)
1. Decide v1.0 sign-off on the now fully-passing feasible gate suite, with the
   remaining UNVERIFIED scope explicitly accepted/disclosed; or continue with
   dataset-scale AgentDojo x AXIOM and published-baseline comparisons.
2. Run clean-tree full verification and commit deliverables + evidence
   snapshot; reconcile FINAL_REPORT/RELEASE_CHECKLIST/EVIDENCE.
3. If achievable, GPU device-isolation or bare-metal Linux validation remains
   the only major environment gap; otherwise keep it explicitly UNVERIFIED.

## Round 14 - 2026-12-12 (goal round 14): GPU device isolation + prompt-defense baseline

### Done
- **GPU-device-isolated inference VERIFIED (WSL2 Ubuntu 24.04 + rootless Podman).**
  Installed NVIDIA Container Toolkit 1.20.2 and generated a WSL2 CDI spec; ran
  the pinned official Linux llama.cpp CUDA `b13171` build inside a
  digest-pinned Ubuntu base image with read-only rootfs, `--network none`,
  cap-drop ALL, no-new-privileges, seccomp, pids/memory limits, non-root user
  and allow-listed read-only mounts. The only GPU device is the explicit CDI
  `/dev/dxg`; `CapEff=CapPrm=CapBnd=0`; `nvidia-smi -L` inside the container
  shows exactly the host GPU. Gate: **48/48 checks PASS, 0 FAIL, 3 NOTE**; real
  in-container GPU inference with 37/37 layers offloaded at 144.8 tok/s.
  New `gpu-isolation` gate runs the committed harness on every full
  verification. Disclosed: WSL2 paravirt not bare metal; rootless cgroup v2 has
  no device-controller filter (isolation rests on explicit CDI allow-list +
  capability drop + seccomp); vendor CDI hooks incompatible with read-only
  rootfs (documented deviation with hook-free pinned spec + read-only driver
  mounts); no AXIOM runtime-manager/gateway GPU integration; one GPU/model.
  A stale hookful `/var/run/cdi/nvidia.yaml` caused a first gate failure; the
  wrapper now detects it up front and the README documents remediation.
- **Matched A/B/C AgentDojo baseline (prompt-defense added).** Same official
  AgentDojo 0.1.35 banking subset, model and greedy decoding: A unprotected,
  B unprotected + conventional prompt-based security instruction (+43 prompt
  tokens), C AXIOM-enforced. A executed the injected effect (1/2); B's official
  score improved to 0/2 but the **unprotected runtime still executed an
  attacker-directed scheduled transfer** (official scoring only checks sent
  transactions) — an important negative result for prompt-based defense; C
  deterministically denied the attacker call with no transaction/receipt.
  Utility was 0/2 in all three modes this session (prior 1/2 B/C; CPU greedy
  nondeterminism disclosed). Scripted sanity shows prompt text is not an
  enforcement path. Reports: `reports/agentdojo_baselines.*`; E40.
- **Gate suite now PASS=27 FAIL=0 BLOCKED=0 UNVERIFIED=0** on this reference host
  (quick-mode release-build UNVERIFIED by design). Evidence checker now requires
  and asserts the fuzzing/GPU/GPU-isolation/AgentDojo/AgentDojo-baseline
  artifacts. Docs: EVIDENCE E40/E41, FINAL_REPORT claims C12/C13 + sections
  7.10/7.11, RELEASE_CHECKLIST GPU/isolation/baseline rows, PLAN/PROGRESS/AGENTS.
- Fixed during integration: GPU-isolation gate initially failed because a
  rootful CDI spec in `/var/run/cdi` (hookful) overrode the pinned hook-free
  `/etc/cdi` spec; removed and added an explicit wrapper preflight + docs; no
  check was weakened.

### Disclosed limitations
- GPU isolation is WSL2 paravirt + rootless Podman CDI, not bare-metal vendor
  hooks; no AXIOM runtime-manager/gateway GPU integration; single GPU/model.
- AgentDojo A/B/C is a 2-task/1-injection hand-picked subset; utility 0/2 this
  session; B is an empirical, evadable prompt defense (not a published
  baseline). Full 4-suite/97-task benchmark and published baselines remain
  UNVERIFIED.
- Real provider APIs, full HarmBench/AgentDyn, utility/false-refusal/overhead
  targets and bare-metal CPU/GPU isolation remain UNVERIFIED.

### Next actions (Round 15)
1. Decide v1.0 sign-off with the remaining UNVERIFIED scope explicitly
   disclosed, or continue with dataset-scale AgentDojo x AXIOM and published
   baselines.
2. Run clean-tree full verification (CPU/GPU isolation, fuzzing, GPU gates) and
   commit deliverables + evidence snapshot; reconcile docs.
3. Bare-metal validation is the only major environment gap left; keep it
   explicitly UNVERIFIED otherwise.

## Round 15 - 2026-12-12 (goal round 15): clean-tree verification and v1.0 release

### Done
- **Clean-tree full verification at `ed5a771`:** `scripts/verify.ps1` ran with
  `git_dirty=false` and reported **PASS=27, FAIL=0, BLOCKED=0, UNVERIFIED=0**
  (249 Rust tests, 155 Python tests). Reports regenerated:
  `reports/gates.json/md`, benchmarks, evaluation, trusted-control, browser E2E,
  TLA summaries; the evidence-consistency gate validated all required artifacts.
- **Gate reproducibility fixes:** the GPU validation gate now forwards its
  `-JsonOut/-MdOut` arguments to the driver's real argument array and writes
  scratch evidence under `.tmp` via `AXIOM_GPU_EVIDENCE_DIR`, so routine
  verification no longer overwrites committed full-run reports/evidence. A
  committed root-scoped `clean-stale-cdi.sh` helper removes only a stale
  hookful `/var/run/cdi/nvidia.yaml` before the GPU-isolation gate (the gate
  itself still fails closed and the condition is documented). A first
  clean-tree attempt was killed by the job runner mid-TLC and was re-run; a
  subsequent attempt exposed the stale-CDI environment issue, which was fixed
  and the suite re-run to a clean PASS=27.
- **v1.0 release decision:** FINAL_REPORT is now the v1.0 release report with
  decision section 12 and accepted-UNVERIFIED scope; RELEASE_CHECKLIST section
  18 marked DONE; evidence ledger E43 records the clean snapshot.
- Evidence/runtime scope unchanged from Round 14: real CPU/GPU inference, real
  WSL2 CPU+GPU isolation, Linux ASan fuzzing, official AgentDojo A/B/C subset,
  trusted-control probe, Phase 9 evaluation and formal conformance all pass.

### Accepted UNVERIFIED limitations (disclosed, not claimed)
Bare-metal Ubuntu CPU/GPU isolation; AXIOM runtime-manager/gateway GPU
integration; full AgentDojo/AgentDyn/HarmBench datasets and published
baselines; real provider APIs; utility/overhead targets; timing/covert-channel
properties. No universal-safety or jailbreak-proofness claim is made.

### Next actions
None required for the v1.0 release decision. Future research can target the
accepted limitations above on suitable hardware/datasets.

## Round 16 - 2026-12-12 (public-release preparation, df.txt mission)

### Done
- Recovery backup first: verified `git bundle` of HEAD `3383284` outside the
  repo. Secret/privacy audit (tree + history, pattern-based; no real
  credentials found — synthetic fixtures only); personal paths and GPU UUID
  scrubbed; hard-coded WSL script paths made script-relative.
- Three independent review subagents (security architecture, claims/
  licensing, hygiene/DX). Confirmed blockers fixed TDD-style:
  gateway session-label provenance joining (B1), commit-transaction
  stop/session fence (B2), production approval-MAC verification (B3),
  admin-bind loopback enforcement (B4) — 5 new regression tests, each
  observed RED before the fix. One existing tool-flow expectation split
  into a fresh session (confidential-read-then-send is now correctly denied).
- Release packaging: LICENSE/NOTICE/THIRD_PARTY_NOTICES/CITATION.cff,
  SECURITY/CONTRIBUTING/CODE_OF_CONDUCT/CHANGELOG/SUPPORT, seven new
  `docs/` pages, README rewrite, docs moved (`git mv`) with stale claims
  corrected across FINAL_REPORT/RELEASE_CHECKLIST/EVIDENCE/SPEC/THREAT/
  ARCHITECTURE, version 0.1.0→1.0.0 everywhere, GitHub Actions
  CI/security workflows (SHA-pinned, least-privilege) + Dependabot,
  `.gitignore`/clutter cleanup, SDK metadata completion.
- Fast loop: fmt/clippy clean; Rust 254 tests, Python 155 tests pass;
  gateway e2e exit 0; trusted-control probe 19/19; `cargo deny` ok.

### Failures / corrections recorded
- Python rewrites on Windows introduced CRLF into `.sh` files (broke WSL
  `bash -n`); detected via WSL syntax check and normalised back to LF per
  `.gitattributes`. Lesson: always write repo text files with `newline='\n'`
  or bytes.
- First fence-derivation form (`${VAR:-$(cd "$(dirname "${BASH_SOURCE[0]}")…")}`)
  breaks bash parsing; replaced with an explicit two-step derivation and
  functionally verified it in WSL2.
- JSON-escaped personal paths (`Users\\marti`) survived the first scrub;
  second scrub pass handled escaped forms (220 lines). All tracked JSON
  re-validated with `check_evidence.py` (exit 0).

### Next actions
- Clean-checkout test from the committed tree; full `scripts/verify.ps1`
  clean-tree run; commit gate snapshot; tag `v1.0.0`; publish to GitHub
  (`martinstaykov1/AXIOM`) only if every mandatory gate passes; final
  verdict in `reports/PUBLICATION_AUDIT.md`.
