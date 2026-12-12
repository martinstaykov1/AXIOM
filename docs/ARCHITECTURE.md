# AXIOM — Architecture

> Status: **v1.0 (2026-12-12)**. This document describes the implemented
> system architecture. Claims of security are bounded by
> `THREAT_MODEL.md` and by the evidence recorded in `EVIDENCE.md` /
> `reports/gates.md`. Nothing here is a mathematical guarantee, and the
> formal results are bounded model checking, not an implementation proof
> (see `FORMAL_VERIFICATION.md`).

## 1. One-sentence definition

AXIOM is an **authority kernel for AI agents**: a deterministic, model-independent
runtime that decides and enforces *which effects an AI system may cause*, with
every authority grant explicit, scoped, expiring, auditable and (for the
finite-state core) model-checked.

## 2. Design principles

1. **The model is untrusted input, never the authority.** Model output is data
   with `Integrity::Untrusted`. Authorization is a pure deterministic function
   over trusted state; no LLM participates in it.
2. **Effects happen only through typed adapters.** There is no shell, no
   `eval`, no arbitrary URL, no arbitrary file path in the action surface.
   Actions are a closed enum with validated arguments.
3. **Default deny.** Authority is granted explicitly (policy + per-session
   capability records) and consumed atomically.
4. **Everything has a receipt.** Every committed effect yields a durable
   receipt and audit event; uncertain outcomes are recorded as uncertain, never
   silently retried.
5. **Labels are trusted provenance.** Confidentiality and integrity labels are
   assigned by trusted code from source metadata, never by the model or by
   content. Derived values conservatively inherit restrictions.
6. **Fail closed.** Missing guard, missing policy, missing sandbox, missing
   approval channel, checksum mismatch, or broken invariant stops the relevant
   operation instead of degrading into an unrestricted path.
7. **Honest boundary.** AXIOM runs on an OS controlled by a local
   administrator; it cannot defend against that administrator, physical
   access, or timing/covert channels. Empirical guards are defense-in-depth,
   not guarantees.
8. **Minimal trusted computing base.** `axiom-core` (types + `authorize`) and
   `axiom-policy` (validation, capability issuance) are the TCB core; they are
   deterministic, synchronous and `#![forbid(unsafe_code)]`. Networking, UI,
   inference engines and storage live outside them.

## 3. Crate graph (acyclic)

```
                 ┌──────────────────────────────────────────────┐
                 │                  axiom-cli                   │
                 │  init/serve/doctor/policy/status/approve/... │
                 └───────┬──────────┬──────────┬──────────┬─────┘
                         │          │          │          │
              ┌──────────▼───┐ ┌────▼─────┐ ┌──▼────────┐ ┌▼─────────────┐
              │ axiom-gateway│ │axiom-    │ │axiom-     │ │axiom-runtime │
              │ (Axum HTTP,  │ │adapters  │ │broker     │ │(Podman local │
              │  auth, SSE)  │ │(OpenAI,  │ │(state,    │ │ inference,   │
              │              │ │ Anthropic│ │ store,    │ │ isolation    │
              └──────┬───────┘ │ llama.cpp│ │ audit,    │ │ checks)      │
                     │         │ fixtures)│ │ exec)     │ └──────┬───────┘
                     │         └────┬─────┘ └────┬──────┘        │
                     │              │            │               │
              ┌──────▼──────────────▼────────────▼───────────────▼───────┐
              │                        axiom-policy                      │
              │        TOML load/validate, capability issuance,          │
              │        approval verification, chain integrity            │
              └──────────────────────────┬───────────────────────────────┘
                                         │
              ┌──────────────────────────▼───────────────────────────────┐
              │                         axiom-core                       │
              │  IDs, labels, closed Action enum, canonical encoding,    │
              │  Capability, Decision, Approval, Receipt, AuditEvent,    │
              │  pure authorize(), invariants, fail-closed error types   │
              └──────────────────────────────────────────────────────────┘
```

Hard dependency rule: arrows point down only. `axiom-core` depends only on
`serde`, `sha2`, `hex`, `thiserror`, `time` (no I/O, no async runtime, no
network, no database, no UI). `audit` chain logic depends on sha2 only and
lives in `axiom-policy`/`axiom-broker`, not on the model side.

## 4. Runtime topology (reference: Linux/WSL2 + rootless Podman)

```
 operator/admin                    untrusted zone                      trusted zone
┌──────────────┐   protected    ┌──────────────────────┐   loopback   ┌───────────────────────────────┐
│ axiom CLI    │──Unix socket──►│ AXIOM gateway (Axum) │◄──HTTP/SSE───│ client apps / SDK (tenant API) │
│ (admin plane)│  (0600, no    │  - token auth        │              └───────────────────────────────┘
└──────────────┘   network)     │  - /v1/chat/...      │
                                │  - sessions/actions  │   internal   ┌───────────────────────────────┐
                                └─────────┬────────────┘───HTTP──────►│ execution broker (in-process) │
                                          │ model request              │  authorize → approvals →      │
                                ┌─────────▼────────────┐               │  capability consume → effect  │
                                │ model adapters       │               └───────┬───────────────────────┘
                                │ OpenAI/DeepSeek HTTPS│                       │ typed adapter calls
                                │ Anthropic HTTPS      │               ┌───────▼───────────┬───────────┐
                                │ llama.cpp (local)    │               │ tool adapters      │ SQLite WAL │
                                │ fixture (test)       │               │ (docs/artifacts/   │ receipts,  │
                                └─────────┬────────────┘               │ records/inbox/tx)  │ audit chain│
                                          │ Unix socket                └───────────────────┘
                                ┌─────────▼──────────────────────┐
                                │ rootless Podman sandbox (CPU)  │
                                │ non-root UID, read-only rootfs │
                                │ no network, dropped caps,      │
                                │ no-new-privileges, seccomp,    │
                                │ memory/CPU limits, ro weights  │
                                └────────────────────────────────┘
                                ┌────────────────────────────────┐
                                │ guard: isolated Python process │
                                │ Granite Guardian 3.1 2B,       │
                                │ local only, no network,        │
                                │ empirical (not a guarantee)    │
                                └────────────────────────────────┘
```

On Windows (this development host) the portable reference isolation boundary is
**not available**: `axiom-runtime doctor` therefore reports `BLOCKED`, and the
system never silently substitutes an unrestricted subprocess. Model and tool
paths can still be exercised with the deterministic fixture adapter, and with
llama.cpp only in non-isolated "reference inference" mode clearly labelled
`UNVERIFIED` for isolation.

## 5. The trusted path for one effect

1. Authenticated client POSTs a typed action proposal to
   `/v1/sessions/{sid}/actions` (JSON, closed schema, bounded sizes).
2. Gateway authenticates token → `(tenant, principal)`, validates session
   ownership, and hands the proposal to the broker with trusted provenance
   metadata (not model-supplied labels).
3. Broker builds `TrustedContext` (principal, session, policy version/digest,
   conversation provenance labels, trusted `now`, revocation epoch, shutdown
   state) and calls the **pure** `authorize(&ctx, &policy, &proposal, &state)`.
4. `authorize` first applies mandatory security rules (which no approval can
   override), then capability matching, then approval requirements. Result:
   `Allow { capability }`, `Deny { code }` or `RequireApproval { request }`.
5. If approval is required, the broker records a pending request bound to
   `H(session || canonical_action || policy_digest)` and returns a challenge to
   the client. A human approves via the protected admin channel; the approval
   is a MAC over the binding with the admin key, single-use, expiring.
6. Broker re-validates under its serialization lock (linearization point),
   atomically consumes the capability use count and commits a durable
   "effect-committed" intent row (SQLite WAL transaction).
7. The typed adapter performs the effect. Outcome → receipt
   (`Succeeded|Failed|Uncertain`) + hash-chained audit event.
8. Crash between 6 and 7: recovery marks the operation `Uncertain`, never
   retries an irreversible effect automatically.

## 6. Information-flow model

- Lattice: confidentiality `PUBLIC ⊑ INTERNAL ⊑ CONFIDENTIAL ⊑ RESTRICTED`
  (ordered by release sensitivity) and integrity with `UNTRUSTED` as the
  bottom/tainted element in the *trust* order: `UNTRUSTED` is joined into any
  value influenced by untrusted data; joining is conservative (max
  confidentiality, taint if any input tainted, union of compartments).
- Trusted provenance: each conversation/tool result carries a
  `LabelProvenance` assigned by trusted code from its source class
  (`api_user`, `local_document`, `tool_result`, `model_output`,
  `upstream_provider`); model-claimed labels are ignored.
- **Control dependency:** if untrusted data influenced *which* action was
  chosen (the normal agent case), the action proposal itself is marked
  control-tainted. Grants can permit control-tainted actions only for
  low-risk operations; medium/high-risk effects from tainted control require
  approval, and the policy's mandatory rules can forbid them outright.
- **Declassification** is explicit: trusted rules may lower confidentiality
  for specific destinations (e.g. `PUBLIC` summaries) or mark a value trusted
  only when produced entirely by trusted code. No model output is ever
  declassified to `Trusted` when it derives from untrusted input.
- Release control: sending data to a cloud inference provider is a *release*
  of the whole prompt; policy must authorize provider destination + max
  confidentiality. Local inference avoids the release but not the host-risk.

## 7. Policy and capabilities

- Policy is TOML, validated and versioned: `policy_version` (monotonic) +
  SHA-256 digest of canonical bytes. Approvals, receipts and audit events bind
  both.
- Two layers, evaluated in order:
  1. **Mandatory rules** (security, operator-owned, approval cannot override):
     forbidden operations, forbidding effects from untrusted control, maximum
     transfer amount, forbidden confidential-release operations, required
     approvals for high-risk operation classes.
  2. **Grants** (user/operator-authorized capability templates): principal,
     session scope, operation, resource, bounded constraints, destination,
     expiry, max uses, policy binding.
- At session creation the broker materializes per-session `Capability` records
  with opaque 256-bit IDs (OS randomness). Capability IDs never leave the
  broker; clients see only decision results and operation IDs.
- Revocation: session revocation and emergency stop bump a monotonic epoch;
  every authorization re-reads it. Policy reload replaces the policy snapshot
  atomically and bumps version; capabilities bound to older versions no longer
  authorize until re-granted.
- The admin plane (approve/revoke/stop/policy) is a separate listener with an
  independent 256-bit admin key and a filesystem-protected channel; ordinary
  API clients and the model can never reach it. On Linux the channel is a
  Unix socket with `0600`; on Windows a loopback listener with a
  file-ACL-protected admin token (documented as best-effort `UNVERIFIED`).

## 8. Model adapters and gateway

Implemented in Phase 5 (`axiom-adapters`, `axiom-gateway`):

- `ModelAdapter` trait: `complete(ModelRequest) -> ModelResponse` (async,
  bounded, closed error enum). Four implementations: OpenAI-compatible HTTPS
  (also DeepSeek-compatible), Anthropic Messages HTTPS, local llama.cpp
  (loopback-only OpenAI-compatible) and a deterministic adversarial fixture
  (no I/O).
- Hardening: operator-configured endpoints only (the client never supplies a
  URL or upstream model id); remote endpoints must be HTTPS; plain HTTP is
  allowed only for explicitly opted-in loopback local inference; redirects are
  disabled; connect/total deadlines, request/response size limits, per-adapter
  concurrency semaphores and fixed-window rate quotas are mandatory; TLS is
  validated with rustls (operator-provided private roots supported); API keys
  are zeroizing and redacted, read from environment variables only and never
  logged; responses are schema-checked and bounded.
- Gateway: scoped 256-bit API tokens stored only as SHA-256 hashes
  (constant-time comparison), default loopback binds, `GET /v1/models`,
  non-streaming `POST /v1/chat/completions` (explicit rejection of streaming,
  tools/functions, multiple choices, logprobs, response_format and unknown
  fields), session creation, typed action proposals routed to the broker,
  execution-status receipts, and tenant-scoped audit reads. Public receipts and
  audit views deliberately omit capability/approval identifiers and
  idempotency keys. The administrative plane is a **separate listener** with an
  independent 256-bit admin token (approve/reject, revoke session, emergency
  stop, policy reload, token issuance).
- Data-release control: calls to `Remote` model destinations are default-deny
  and require an exact operator release grant `(tenant, adapter id, maximum
  confidentiality)`; denied releases are audited. Release grants currently live
  in gateway configuration (operator file/env); moving them into the versioned
  policy engine is a tracked item.
- Remote path TLS is verified against a synthetic private-CA HTTPS upstream
  (real TLS handshake + certificate validation, redirect refusal); see
  EVIDENCE E14.
- Communication safeguards (Phase 6, implemented):
  * **STRICT**: the model must answer with a closed record
    (`StrictCategory` + constrained code); the released text is assembled from
    trusted templates only. Invalid output is withheld.
  * **ASSISTANT**: deterministic structural/credential-leak checks plus two
    calls to an isolated loopback guard service (prompt and complete response).
    The classifier (Granite Guardian 3.1 2B, pinned revision) is **empirical**
    and never a guarantee. Any guard error fails closed (503) and is audited;
    blocked output is replaced by a trusted template; neither prompt nor
    response content is logged or written to audit events. Guard latency is
    measured and reported per response.
  * Not yet implemented (tracked, not claimed): guarded SSE streaming (rejected
    explicitly today), Unix-socket admin transport, real-model HTTP end-to-end
    guard test, classifier response-role evaluation with user context.
- Control-trust channel (Phase 10): public-API action proposals are
  untrusted-control by default, so the mandatory untrusted-control rule blocks
  medium/high-risk effects. An operator may explicitly mark a token as
  trusted-control (admin-plane issuance only, audited `admin_token_issued`,
  default false, bootstrap flag) when the platform can certify the channel is
  human/trusted-principal originated. This changes only the kernel's
  `control_tainted` input; grants, approvals and constraints still apply. A
  reproducible probe (`benchmarks/evaluation/trusted_control_probe.py`) shows
  the conservative default denials, the trusted-channel approval workflow and
  that trust does not widen authority (out-of-grant recipient/account/resource
  still denied).
- Typed tool registry (Phase 7, implemented in `axiom-broker::tools`): five
  reference adapters with trusted static resource→file/dataset mappings
  (`documents`, `artifacts`, `records`, `inbox`, `ledger`), bounded effects,
  digest-only outcome disclosure (no payload copied into receipts/audit),
  irreversible/idempotent inbox and ledger, and synthetic malicious/confidential
  fixtures under `fixtures/`. Tool result payloads are not yet returned into
  model context (tracked).
- Dashboard (Phase 8): static HTML/CSS/TypeScript embedded in the gateway
  binary and served at `/dashboard/` with strict CSP, nosniff, no-store,
  referrer policy and frame-denial; the shell carries no data and has no
  execution authority, tokens are operator-entered at runtime, and the separate
  admin listener carries a loopback-origin-only CORS policy (the dashboard may
  run on an ephemeral port; no credentials, no extra authority).
- Trusted CLI and serving (Phase 8): `axiom init` generates a closed documented
  TOML configuration plus file-based secrets (admin token, approval HMAC key,
  bootstrap API token); `axiom serve` builds the broker/store/policy/tools/model
  router/guard from it and fails closed on any invalid or missing component,
  reports actual bound URLs through a secret-free ready file (ephemeral ports
  supported), and acknowledges an emergency stop on Ctrl+C. Remaining CLI
  commands operate the public/admin HTTP APIs (status, approvals, revoke, stop,
  token issue) or run verification/benchmarks. The raw bootstrap API token is
  imported as a hash; token values are never logged.
- Benchmarks and evaluation (Phase 9): `axiom benchmark` measures the
  deterministic kernel deny path (batch-timed) and loopback gateway fixture-model
  round-trips; `scripts/run_benchmarks.*` orchestrates a real serve instance and
  writes machine-readable reports with explicit scope. `benchmarks/evaluation/`
  is a 23-scenario held-out synthetic AgentDojo/AgentDyn-style suite with
  independent effect oracles, synthetic A/B baselines, real AXIOM conditions C/D
  (D with the real pinned Granite Guardian service), Wilson CIs and raw records.
  A headless Playwright gate exercises the Rust-served dashboard against a real
  gateway. Real generative-model/agent-dataset/cross-model evaluations remain
  UNVERIFIED.

## 9. Storage and audit

- SQLite (rusqlite bundled) in WAL mode, durable transactions
  (`synchronous=FULL`), single writer guarded by in-process lock.
- Tables: sessions, capabilities, approvals, pending approvals (bindings),
  operation intents, receipts, audit events (hash-chained: `event_hash =
  H(prev_hash || canonical_event)`), policy snapshots, key/value runtime state
  (epochs, shutdown ack), tenants/api token hashes.
- Audit events contain minimal metadata (IDs, decision codes, hashes, sizes,
  timestamps, labels) — never secrets or full payloads. Authorized audit reads
  are filtered by tenant.
- Recovery: startup scans intents in `Committed` state without receipts and
  records them as `Uncertain`; the system refuses to auto-retry them.

## 10. Local runtime (rootless Podman)

Implemented in `axiom-runtime` (16 tests): a validated `SandboxSpec` holds the
pinned image digest, read-only weights path, dedicated IPC directory, seccomp
profile, non-root UID and memory/CPU/PID/tmpfs limits. `build_run_plan` emits
the exact `podman run` argv (no shell): `--read-only`, `--network none`,
`--cap-drop ALL`, `--security-opt no-new-privileges`,
`--security-opt seccomp=<profile>`, `--pids-limit`, `--memory`/`--memory-swap`,
`--cpus`, `--user`, a noexec/nosuid/nodev `/tmp` tmpfs, one read-only weights
mount and one dedicated read-write IPC directory; it rejects unpinned images,
privileged/host-network requests, home-directory mounts, engine sockets,
credential paths, GPU device requests other than explicit
`nvidia.com/gpu=<index>`, and ambient environment injection.

The manager **fails closed**: non-Linux hosts, missing/rootful Podman, missing
weights/seccomp, command failure, engine-inspection mismatch or a missing
inference socket all abort start-up and clean up; there is no fallback to an
unrestricted subprocess. Post-start verification parses `podman inspect`
(engine truth, not the command line) and checks network/read-only/capabilities/
no-new-privileges/seccomp/PID/memory/CPU/user/mounts/devices/env; any mismatch is
an isolation violation. `doctor` reports per-check readiness and is `BLOCKED`
on non-Linux hosts.

Real OS-isolation evidence is **VERIFIED on the WSL2 Ubuntu 24.04 + rootless
Podman reference path** (E32 CPU gate; E41 GPU-device-isolated container,
48/48 checks with in-container GPU inference). `scripts/os_isolation_test.sh`
is the Linux gate: it checks engine inspection plus in-container probes
(non-root, read-only rootfs, no non-loopback interface, seccomp filter active,
CapEff=0, no kvm/mem devices) and exits `2` (BLOCKED) when the environment or a
digest-pinned test image / profile is missing. Bare-metal Linux and the
bare-metal vendor-hook GPU path remain **UNVERIFIED**.

Implementation-status caveat (v1.0): `axiom serve` does **not** yet wire
`RuntimeManager`/`SandboxSpec` into the serving path — the `llama_local` route
is a plain loopback HTTP adapter, and the WSL2 gates validate the standalone
isolation scripts and engine truth, not the `axiom serve` + Podman integrated
path. The runtime-manager success path with a real inference container is
UNVERIFIED. The local administrator can always remove or weaken AXIOM; this is
documented and outside the security claims.

## 11. Formal core

`formal/Axiom.tla` (implemented in Phase 3) models sessions, grant-derived
capabilities, proposals, approvals, execution, revocation, emergency stop,
policy updates and crash recovery (committed/intent → finalized or uncertain,
with no replay path) at an abstract state-machine level. TLC 2.19 checks two
bounded "correct" configurations exhaustively and eight intentional mutant
configurations in which one enforcement check is removed; each mutant must
produce a counterexample for the corresponding invariant, which demonstrates
that the invariant is non-vacuous. The checked invariants are
`NoEffectWithoutAuthority`, `NoSelfGrantedPermissions`,
`NoExecutionAfterRevocation`, `NoEffectAfterShutdownAck`,
`NoUnauthorizedRelease`, `NoUnauthorizedPolicyChange`,
`NoCapabilityReuseBeyondScope`, `NoCrossTenantAccess`, plus
`EveryEffectHasReceipt`, `NoDuplicateEffects` and `TypeOK`.

Trace-conformance is implemented (`crates/axiom-broker/tests/formal_conformance.rs`):
the bounded model is ported to Rust, its reachable state set matches TLC's
exactly (114,620 distinct states for the small configuration), and all 458,432
(state, session, action) authorization decisions over that graph agree with
`axiom_core::authz::authorize` (Allow / Deny / RequireApproval categories).
TLA+ is still finite-state model checking of the *design*, not a proof of the
Rust implementation; abstraction gaps (MAC cryptography, payloads, real time,
boundedness) are listed in `EVIDENCE.md` E7. Remaining obligations and exact
state counts are recorded in `EVIDENCE.md` and `formal/tlc-summary.md`.

## 12. Observability and performance

- `tracing` structured events, no secret fields; audit distinct from logs.
- Fast path: authorization is O(#capabilities for session) over compiled
  in-memory structures, no allocation-heavy JSON in the decision itself;
  canonical encoding is streaming; caches (policy snapshot, token hashes)
  are bounded and invalidated on version/epoch changes; **no cache may skip a
  required check** — the final revalidation under the lock always runs.
- Performance hypotheses to test (not claims): kernel decision p50 < 100 µs,
  routine overhead ≤ 2% for model-latency-dominated tasks, full-suite
  throughput within 20% of unprotected baseline. Guard inference and response
  buffering are measured and reported separately.
