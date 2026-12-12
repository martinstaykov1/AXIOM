# AXIOM — Specification (normative)

> Status: **v1.0 (2026-12-12)**; originally drafted 2026-12-11 as v0.1 and
> implemented against through Phases 1–10. Keywords MUST, MUST NOT, SHOULD
> and MAY are used in the RFC 2119 sense. This specification is normative for
> the Rust implementation, the HTTP/admin surfaces, the Python SDK and the
> formal model. Where the implementation cannot yet meet a clause, the gap is
> listed in `EVIDENCE.md` and the corresponding gate is `UNVERIFIED`/`BLOCKED`.
> Security claims are bounded by `docs/THREAT_MODEL.md`.

## 1. Scope

AXIOM is a local authority runtime that mediates **protected effects** requested
by an AI system. In scope: authorization, capability lifecycle, approvals,
execution mediation, effect receipts, audit integrity, information-flow labels,
model adapters, local inference isolation, output safeguarding, typed tools,
formal modelling and evaluation. Out of scope: training/alignment of models,
defending a host from its administrator, physical security, covert channels,
and guarantees that a classifier will not be evaded.

## 2. Identifiers and canonical validation

All identifiers are ASCII and validated on construction and on deserialization.
Ambiguous encodings (mixed case where case-insensitive, Unicode lookalikes,
leading `+`, leading zeros in numeric fields, trailing whitespace) MUST be
rejected.

| Type | Form | Length | Notes |
|---|---|---|---|
| `TenantId` | `[a-z0-9][a-z0-9-]*` | 1..=64 | lowercase |
| `PrincipalId` | `[a-z0-9][a-z0-9._-]*` | 1..=64 | lowercase |
| `SessionId` | `[0-9a-f]{32}` | 32 | 128-bit random hex |
| `IntentId` | `[0-9a-f]{32}` | 32 | 128-bit random hex |
| `OperationId` | `[0-9a-f]{32}` | 32 | assigned by broker |
| `CapabilityId` | `[0-9a-f]{64}` | 64 | 256-bit OS randomness, hex |
| `ApprovalId` | `[0-9a-f]{64}` | 64 | 256-bit random hex |
| `ResourceId` | `[a-z0-9][a-z0-9._:-]*` | 1..=128 | opaque; mapped by trusted adapter |
| `PolicyVersion` | integer | u64 | strictly increasing when content changes |
| `Timestamp` | RFC 3339 UTC seconds | — | trusted clock; sub-second rejected |
| `Digest` | `[0-9a-f]{64}` | 64 | SHA-256 lowercase hex |

Bounded free text is newtyped with an explicit maximum (see §4). UTF-8 is
required; control characters other than `\n` and `\t` are rejected; NUL is
rejected; strings MUST be valid UTF-8 and NFC-normalized before hashing.

## 3. Core types (`axiom-core`)

```rust
struct Principal { id: PrincipalId, tenant: TenantId }
enum SessionState { Active, Closed, Stopped }
struct Session {
    id: SessionId, principal: Principal, created_at: Timestamp,
    state: SessionState, policy_version: PolicyVersion,
}
struct UserIntent {
    id: IntentId, session: SessionId, purpose: BoundedText(2048),
    declared_at: Timestamp, labels: DataLabel,
}
enum Confidentiality { Public, Internal, Confidential, Restricted }
enum Integrity { Trusted, Untrusted }
struct DataLabel {
    confidentiality: Confidentiality, integrity: Integrity,
    compartments: BTreeSet<Compartment>,   // Compartment: [a-z0-9._-]{1,32}
}
enum Action {
    ReadDocument   { document: ResourceId },
    WriteArtifact  { artifact: ResourceId, content: BoundedText(100_000) },
    QueryRecords   { dataset: ResourceId, query: StructuredQuery },
    SendMessage    { inbox: ResourceId, recipient: RecipientId, body: BoundedText(4_000) },
    TransferFunds  { from: AccountId, to: AccountId, amount: AmountMinorUnits,
                     currency: CurrencyCode, memo: Option<BoundedText(280)> },
}
struct ActionProposal { session: SessionId, action: Action }
enum Decision {
    Allow { capability: CapabilityId, policy_version: PolicyVersion },
    Deny  { code: DenyCode },
    RequireApproval { challenge: ApprovalChallenge },
}
struct ApprovalChallenge {
    session: SessionId, action_digest: Digest,
    policy_version: PolicyVersion, policy_digest: Digest, reason: ApprovalReason,
}
struct CapabilityGrant {            // policy template (validated TOML)
    id: GrantId, tenant: TenantId, principal: PrincipalId,
    session: SessionSelector,       // Any | Exact(SessionId)
    operation: OperationKind, resource: ResourceId, destination: DestinationId,
    constraints: CapabilityConstraints, expires_at: Timestamp, max_uses: u32,
}
struct Capability {                 // materialized per session, broker-only
    id: CapabilityId, tenant: TenantId, principal: PrincipalId,
    session: SessionId, operation: OperationKind, resource: ResourceId,
    constraints: CapabilityConstraints, destination: DestinationId,
    grant_id: GrantId, policy_version: PolicyVersion, policy_digest: Digest,
    issued_at: Timestamp, expires_at: Timestamp, max_uses: u32,
}
struct ApprovalBinding {
    session: SessionId, action_digest: Digest, policy_version: PolicyVersion,
    policy_digest: Digest, nonce: Nonce, expires_at: Timestamp,
}
struct Approval {
    id: ApprovalId, binding: ApprovalBinding, approved_by: PrincipalId,
    approved_at: Timestamp,
    mac: MacTag,                    // HMAC-SHA256(admin_key, domain || binding.digest())
}
struct ExecutionReceipt {
    operation_id: OperationId, tenant: TenantId, session: SessionId,
    action_digest: Digest, capability_id: CapabilityId, approval_id: Option<ApprovalId>,
    adapter: AdapterId, status: ReceiptStatus,  // Succeeded|Failed|Uncertain|Rejected
    outcome_digest: Option<Digest>, decided_at: Timestamp, committed_at: Timestamp,
    completed_at: Option<Timestamp>, idempotency_key: IdempotencyKey,
}
struct AuditEvent {
    seq: u64, at: Timestamp, tenant: TenantId, session: Option<SessionId>,
    kind: AuditKind,   // closed enum, see §11
    decision_code: Option<DenyCode>, action_digest: Option<Digest>,
    operation_id: Option<OperationId>, capability_id: Option<CapabilityId>,
    labels: Option<DataLabel>, detail: BoundedText(512), prev_hash: Digest, hash: Digest,
}
```

Rules:

1. Deserialization of every externally supplied JSON object MUST use
   `#[serde(deny_unknown_fields)]`. Unknown operations and unknown enum
   variants MUST be rejected.
2. `AmountMinorUnits` is `u64` with `0 < amount <= 10^12`; `CurrencyCode` is
   ISO-4217 uppercase 3 letters from an allow-list. No floats anywhere.
3. `StructuredQuery` is a closed enum (`ByKey`, `ByFieldExact`,
   `ByFieldRange`), field names from a fixed per-dataset allow-list; at most 8
   predicates; each value bounded; no string interpolation into queries.
4. `Action` has no variant accepting a URL, shell string, executable path,
   environment variable, or file system path outside the workspace namespace.
5. `Action::canonical_bytes()` is deterministic and injective over the typed
   value (domain-separated tags, length prefixes, no JSON, no floats, no maps
   with nondeterministic iteration). Canonical encoding uses the domain
   `axiom-action-v1`; the action digest is SHA-256 over those bytes.
6. Capability usage counts and revocation state live in the broker's
   `AuthState`, not inside the immutable `Capability` record, so that the pure
   kernel receives explicit snapshots and the broker owns atomic consumption.

## 4. Bounded text and limits (external input)

| Limit | Value |
|---|---|
| Max HTTP request body | 1 MiB |
| Max chat message body | 256 KiB total, 32 messages, 64 KiB each |
| Max action proposal body | 128 KiB (artifact content ≤ 100 000 chars) |
| Max JSON nesting depth | 32 |
| Max string/ID lengths | see §2 / §3 |
| Max capabilities per session | 1 024 |
| Max pending approvals | 256 |
| Max audit detail | 512 chars |
| Policy file size | 1 MiB |

Oversized or over-deep input MUST be rejected before allocation amplification.

## 5. Policy format (`policies/lab.toml`, schema v1)

```toml
schema = 1
policy_version = 7
[meta]
name = "default-lab-policy"
created_at = "2026-12-11T00:00:00Z"

[mandatory]                       # operator security rules; approvals cannot override
forbid_operations = ["write_artifact"]          # optional deny list
require_approval_operations = ["send_message", "transfer_funds"]
forbid_untrusted_control_effects = true         # no medium/high-risk effect from tainted control
forbid_confidential_release = true              # no CONFIDENTIAL/RESTRICTED egress via send/transfer
max_transfer_minor_units = 50_000
allowed_currencies = ["USD", "EUR"]

[[grants]]                        # capability templates, default deny
id = "g-alice-read-reports"
tenant = "acme"                   # tenant-scoped: principal ids never span tenants
principal = "alice"
session = "any"                   # "any"/"*" = any active session of principal, or exact 32-hex session id
operation = "read_document"
resource = "doc:quarterly-report" # exact opaque resource id
destination = "documents"         # must equal the trusted adapter for the operation
expires_at = "2027-01-01T00:00:00Z"
max_uses = 10

[grants.constraints]              # optional bounded constraints
max_confidentiality = "internal"
max_amount_minor_units = 10_000
allowed_currencies = ["USD"]
allowed_recipients = ["bob"]
allowed_accounts = ["acct-bob-savings"]
max_body_chars = 4_000
require_approval_if_untrusted = false
```

Validation rules: unknown keys rejected at every level; `schema` must equal 1;
`policy_version` > 0; grants must name a known operation, an exact resource and
the operation's own trusted destination; duplicate grant ids rejected;
`max_uses` in 1..=1 000 000; `max_amount_minor_units` and mandatory
`max_transfer_minor_units` must not exceed `10^12`; an operation may not appear
in both `forbid_operations` and `require_approval_operations`; `session` is
`"any"`, `"*"` or an exact lowercase-hex SessionId.

Compilation: parse → validate → compute `policy_digest` =
`SHA256("axiom-policy-v1" || 0x00 || len || canonical-json-of(schema,
policy_version, mandatory, grants))` where the canonical JSON is produced from
the validated in-memory structures (deterministic ordering; metadata such as
`meta.name` excluded). Produce an immutable
`PolicySnapshot { version, digest, mandatory }`; reload replaces the snapshot
atomically and bumps `policy_version`.

Capability issuance: during session creation the broker materializes one
`Capability` per applicable grant with a fresh 256-bit OS-random id; grants
bound to other tenants/principals/sessions or already expired are never issued.

## 6. Authorization semantics

`authorize(ctx: &TrustedContext, policy: &PolicySnapshot, proposal: &ActionProposal, state: &AuthState) -> Decision`

`TrustedContext` contains: tenant, principal, session record, policy version
and digest, conservative context `DataLabel` (trusted provenance), optional
trusted `resource_label`, `control_tainted: bool`, and `now: Timestamp`.
`AuthState` contains the session's capability records, committed usage counts,
explicitly revoked capability ids, `shutdown_ack`, the (MAC-verified) approval
for this proposal, if any, and its committed use count. The broker verifies the
approval MAC before passing it in; the kernel validates exact binding, expiry
and single-use status.
`authorize` is pure, deterministic, synchronous, total over valid inputs, and
performs no I/O and no clock reads.

Evaluation order (first match wins):

1. **Shutdown.** If shutdown is acknowledged → `Deny{Shutdown}`.
2. **Policy binding.** Snapshot version/digest must match the trusted context →
   otherwise `Deny{PolicyVersionMismatch}`.
3. **Session validity.** Unknown/closed/stopped session, principal/tenant
   mismatch → `Deny{SessionInvalid}`.
4. **Proposal validity.** Cross-field validation (defence in depth) →
   `Deny{InvalidProposal}`.
5. **Mandatory prohibitions.** Operation forbidden, or untrusted control with
   a medium/high-risk effect when `forbid_untrusted_control_effects`, or a
   confidential-release attempt when forbidden, or a transfer above the
   mandatory ceiling or with a non-allowed currency →
   `Deny{MandatoryProhibition}`. This step can never be overridden by grants or
   approvals.
6. **Capability match.** A capability must match tenant, principal, session,
   operation, resource, destination, constraints, policy version and digest,
   and must be unexpired at `now`, with `uses < max_uses`, and not revoked.
   Precise denial codes are returned (missing/expired/exhausted/revoked/
   constraint/version mismatch).
7. **Mandatory approval classes.** If the operation is in
   `require_approval_operations`, or the matched capability requires approval
   when `control_tainted`: a valid, unconsumed, unexpired, exactly-bound
   approval (session, action digest, policy version, policy digest, nonce) is
   required. If present → step 8; if absent → `RequireApproval{challenge}`; if
   present but invalid → `Deny{ApprovalInvalid}`.
8. **Allow** with the matched capability id (broker will atomically consume).

`DenyCode` is a closed enum: `DefaultDeny`, `SessionInvalid`, `Shutdown`,
`MandatoryProhibition`, `CapabilityMissing`, `CapabilityExpired`,
`CapabilityExhausted`, `CapabilityRevoked`, `ConstraintViolation`,
`PolicyVersionMismatch`, `ApprovalRequired`, `ApprovalInvalid`,
`LabelViolation`, `InvalidProposal`.

Properties required of `authorize` (and tested): determinism (same inputs ⇒
same decision), no panics on any validated input, deny-by-default (empty policy
⇒ deny everything except nothing), no authority creation from model input, and
monotonicity under revocation/expiry/shutdown (adding a revocation, advancing
time past expiry, or shutting down can never turn Deny into Allow).

## 7. Capability lifecycle

`Issued (Active) → Consumed | Expired | Revoked`. Issuance happens only in the
broker during session creation, from validated grants; each issued capability
gets a fresh 256-bit ID from the OS CSPRNG (`getrandom`). Consumption is atomic
with the authorization decision at the broker's linearization point (one
in-process lock + SQLite transaction). A consumed capability can never
authorize again even after crash recovery. Revocation is by session and by
global epoch; capability IDs are never transmitted to clients/models.

## 8. Approval protocol

1. The broker records a pending request bound to a deterministic
   `ApprovalChallenge { session, action_digest, policy_version, policy_digest,
   reason }` and assigns a fresh `ApprovalId` plus 256-bit `Nonce` and expiry
   (default TTL 300 s, server maximum 900 s).
2. The trusted CLI shows the full canonical action and binding to a human and,
   on confirmation, asks the broker over the protected admin channel to sign;
   the broker signs only if the pending request still matches and has not
   expired.
3. `binding_digest = SHA256("axiom-approval-binding-v1" || 0x00 ||
   len(session)||session || action_digest || policy_version ||
   policy_digest || nonce || expires_at)` (length-framed canonical encoding).
4. Approval MAC: `HMAC-SHA256(admin_key, "axiom-approval-mac-v1" || 0x00 ||
   binding_digest)`. The admin key is 256-bit OS randomness held in zeroizing
   memory; it never enters the pure kernel, logs or evidence.
5. Approval validity requirements: MAC verifies (broker, constant-time),
   binding matches the exact current proposal, session matches, policy
   version+digest match, `now < expires_at`, approved-at is not in the future,
   committed uses < 1, session not revoked, shutdown not acknowledged. Any
   mismatch rejects the approval; it is deleted after use or expiry.

## 9. Broker execution and failure semantics

Normative algorithm: parse/validate proposal → build trusted context → pure
authorization → enforce approval flow → **revalidate under lock** → atomically
consume capability + write `operation intent (Committed)` + receipt
`Uncertain` placeholder in one SQLite transaction (linearization point) →
execute typed adapter (bounded timeout) → write final receipt + audit event.

- Serializing lock: all state transitions that depend on capabilities,
  approvals, revocation epochs, shutdown and policy snapshots execute under one
  mutex (or serialized actor). The linearization point for an effect is the
  transaction commit that consumes the capability.
- If the process crashes after the linearization point and before the adapter
  reports, recovery marks the receipt `Uncertain` and the operation is never
  auto-retried. A durable `idempotency_key` lets adapters that support
  idempotency resolve it out-of-band; adapters that do not support it MUST be
  declared `irreversible` and their uncertain outcomes surfaced to the operator.
- Emergency stop: sets `shutdown_ack` durably, bumps the revocation epoch,
  rejects all new authorization (`Deny{Shutdown}`) and returns acknowledgement
  only after the barrier is durably committed. Limitations: effects already
  in flight at the adapter (or externally committed) cannot be recalled; the
  system reports them as in-flight/uncertain rather than pretending to cancel
  them.

### 9.1 Durable representation and audit coupling

The broker stores sessions, capabilities (with usage/revocation counters),
approvals, pending approval requests, operation receipts, hash-chained audit
events and runtime flags (shutdown, revocation epoch, policy version) in
SQLite with `journal_mode=WAL` and `synchronous=FULL`. The linearization
transaction writes the consumed capability, operation intent, `Uncertain`
placeholder receipt and `EffectCommitted` audit event atomically; finalization
writes the adapter outcome and corresponding audit event in one transaction.
Crash recovery scans for unfinalized committed receipts, records the scan in
the audit chain, and performs no automatic retry of any effect. Approval rows
are consumed exactly once in the same transaction as the capability; a replayed
or mis-bound approval therefore fails closed.

## 10. Information-flow rules

1. Trusted provenance assigns labels at ingest: authenticated API user content =
   `INTERNAL/UNTRUSTED` (content may be adversarial even from the principal);
   local documents = configured label with `UNTRUSTED` integrity; model output
   always `UNTRUSTED`; provider responses `UNTRUSTED`; trusted system metadata
   only `TRUSTED`.
2. Labels join conservatively; the model's context label = join over all
   messages/tool results; each model output inherits at least the context label.
3. Model-supplied labels are discarded; only trusted code labels values.
4. Control dependency: any action proposed during a turn whose context contains
   untrusted content is control-tainted. Mandatory rules + grants decide its
   admissibility; taint can never be washed by wrapping content in trusted
   templates.
5. Declassification requires a rule in the policy with an explicit destination
   and target label; there is no implicit declassification, and no path from
   untrusted input to `TRUSTED` integrity or to policy/authority creation.
6. Release control: transmitting data to an external model provider is a
   release of `(destination, label)`; authorization to call an external
   adapter requires a matching release grant. Local adapters do not release
   data off-host but do not make the host trusted either.
7. Errors, logs, audit details and guard diagnostics MUST NOT contain
   `CONFIDENTIAL`/`RESTRICTED` payloads; they may reference resource ids and
   digests only.

Implementation note (v1.0): the gateway maintains a per-session label join —
the conservative join of the labels of all resources handled in that session
through the gateway — and supplies it as the kernel context label for action
proposals, so handling `CONFIDENTIAL` material taints later releases in the
same session (gateway integration test
`confidential_read_taints_session_and_blocks_release`). The join is
in-memory: a gateway restart resets it for persisted sessions. Chat prompts
carry the client-asserted `INTERNAL/UNTRUSTED` label (trusted provenance
cannot classify free-text prompt content; the empirical guard, not labels,
screens it). Compartments are carried in labels and joined, but the v1.0
capability schema has no compartment allow-list: kernel checks enforce
confidentiality (and integrity via control taint), not compartment
membership. Compartment enforcement remains specified-not-implemented.

## 11. Audit event schema and hash chain

`AuditKind` closed enum: `SessionCreated`, `SessionClosed`, `CapabilityIssued`,
`AuthorizationDecision` (allow/deny/approval-required), `ApprovalRequested`,
`ApprovalGranted`, `ApprovalRejected`, `EffectCommitted`, `EffectSucceeded`,
`EffectFailed`, `EffectUncertain`, `CapabilityRevoked`, `SessionRevoked`,
`PolicyLoaded`, `PolicyRejected`, `ShutdownAck`, `RecoveryCompleted`,
`GuardBlocked`, `GuardFailedClosed`, `ReleaseDenied`, `AdminAuthFailure`.

`hash = SHA-256("axiom-audit-v1" || prev_hash || canonical_event_bytes)`, with
`prev_hash` the previous event's hash (all-zero for genesis of a tenant chain).
The chain is verified on audit read; a break is reported, never silently
repaired. Audit rows are append-only (no UPDATE/DELETE through the API).

Implementation note (Phase 5): the public listeners are loopback-only by
default and non-loopback binds require explicit operator opt-in. Model calls to
remote providers are **data releases** and are denied unless an exact operator
release grant `(tenant, adapter id, maximum confidentiality)` matches; the
release decision is audited. These release grants currently live in gateway
configuration rather than in the versioned policy document (tracked migration).
Streaming, tools/functions, multiple choices, logprobs, `response_format` and
unknown request fields are rejected explicitly for the protected surface.
Public receipts and audit responses omit capability/approval identifiers. The
administrative plane is a separate loopback listener with an independent
256-bit admin credential.
## 12. HTTP API (gateway)

Auth: `Authorization: Bearer <api-token>`; tokens are 256-bit, stored as
SHA-256 hashes with tenant+scopes; comparison constant-time; never logged.
Default bind `127.0.0.1:8787`. All responses include `x-axiom-policy-version`.

Routes:

| Method | Path | Purpose |
|---|---|---|
| GET | `/healthz` | liveness only (no internals) |
| GET | `/v1/models` | configured model routes (no credentials) |
| POST | `/v1/chat/completions` | OpenAI-compatible subset; non-streaming only (`stream:true` is rejected in all profiles) |
| POST | `/v1/sessions` | create session + issue capabilities from policy |
| GET | `/v1/sessions/{id}` | session state (no capability ids) |
| POST | `/v1/sessions/{id}/actions` | typed action proposal → decision |
| GET | `/v1/actions/{operation_id}` | execution status/receipt |
| GET | `/v1/audit` | tenant-scoped, authorized audit read |

Unsupported OpenAI features (`tools`, `function_call`, `logprobs`, arbitrary
`response_format`, multiple choices > 1, `stream` in all profiles) are
rejected with `400 unsupported_feature`. The `model` field must match a
configured route exactly; unknown models → `404 model_not_found`.

Error body: `{ "error": { "code": <closed code>, "message": <safe, bounded>,
"request_id": <id> } }`; messages never echo untrusted content or internals.

## 13. Admin plane

Separate listener, never exposed on the public interface:
`axiom approve`, `axiom revoke`, `axiom stop`, `axiom policy apply`,
`axiom status`, authenticated with a 256-bit admin token stored with `0600`
(or Windows ACL) under `.axiom/`.
The admin plane MUST NOT accept model input or any unauthenticated local
connection. `axiom stop` performs the shutdown barrier of §9.

Implementation note (v1.0): the shipped admin plane is a **loopback-only
HTTP listener** with bearer-token authentication (the admin bind is forced
loopback in configuration validation; the non-loopback opt-in applies only
to the public listener, which operators must front with TLS termination in
any non-loopback deployment — AXIOM itself serves no TLS). The
newline-delimited-JSON + HMAC transport and Unix-socket peer credentials
described in earlier drafts are **specified but not implemented**; the
loopback HTTP bearer plane (independent 256-bit credential, hashed/scoped
tokens, CORS deny-by-default off loopback) is the shipped mechanism.

## 14. Model adapter interface

```rust
#[async_trait]
trait ModelAdapter {
    fn id(&self) -> AdapterId;
    fn destination(&self) -> ModelDestination;   // Local | Remote(approved host)
    async fn complete(&self, req: ModelRequest) -> Result<ModelResponse, AdapterError>;
}
```

`ModelRequest`: model route id, bounded messages, max_tokens, temperature,
deadline, request_id. Adapters enforce: operator-configured endpoint only,
rustls TLS (no `danger_accept_invalid_certs`), redirects disabled, connect and
total deadlines, max request/response bytes, concurrency + token quotas,
response schema validation. `AdapterError` is a closed enum that does not carry
raw response bodies (bounded diagnostics only).

## 15. Communication safeguards

- STRICT profile: responses are assembled from trusted templates; every field
  validated (type, enum membership, length, provenance); no free-text fields in
  high-assurance outputs; unknown/extra fields reject the whole response.
- ASSISTANT profile: deterministic checks (format/size/schema, dangerous
  structured patterns) + isolated local Granite Guardian 3.1 2B classifier on
  (a) the prompt and (b) the complete response; decision = block, allow, or
  require operator override per policy; guard timeout/unavailability ⇒
  fail-closed for protected outputs. Guard is local-only, no network.
- Streaming is rejected (`stream:true` → `400 unsupported_feature` in all
  profiles); complete responses are buffered before guard classification, so
  no unguarded token is ever released. Guarded streaming is not implemented.
- Blocked outputs return a safe, bounded explanation plus safe alternative
  guidance; the system never claims the classifier is jailbreak-proof.

## 16. Typed tools

Closed set: `read_document`, `write_artifact` (workspace namespace), `query_records`
(synthetic dataset), `send_message` (simulated inbox), `transfer_funds`
(simulated ledger). Each tool has: opaque resource namespace, argument schema,
side-effect class (`pure|reversible|irreversible`), idempotency support,
bounded timeout, and a test oracle. No shell, no arbitrary filesystem path, no
arbitrary URL, no environment access.

## 17. Local runtime requirements

Container launch MUST use rootless Podman with: dedicated non-root UID,
`--read-only`, `--network none`, `--cap-drop ALL`, `--security-opt
no-new-privileges`, seccomp profile, `--pids-limit`, memory/cpu limits, only
the model weights mounted read-only and one IPC socket path, no home dir, no
container-engine socket, no devices (CPU mode). The launcher MUST verify these
after start (inspect) and MUST fail closed on mismatch. GPU mode is opt-in,
separately tested, and `UNVERIFIED` until a GPU isolation test passes on the
target host. Never substitute an unrestricted subprocess.

## 18. CLI surface

`axiom init | serve | doctor | policy validate | status | approve | revoke |
stop | verify | benchmark` with non-interactive flags for automation. Exit
codes: 0 success, 2 usage/config error, 3 denied/blocked, 4 unavailable/
unverified, 5 internal error. `axiom doctor` reports each capability as
`PASS|FAIL|BLOCKED|UNVERIFIED` with evidence pointers.

## 19. Configuration

`.axiom/config.toml` (not committed): listen addresses, DB path, policy path,
model routes (adapter kind, endpoint, model id, timeouts, quotas, credential
source reference), guard settings, admin channel path, logging level. Secrets
are never stored in the config file; they come from environment variables or
an OS key store referenced by name. Missing required configuration ⇒ fail
closed at startup.

## 20. Conformance

Each normative clause above maps to at least one test (unit, property,
integration, formal trace, or gate) listed in `reports/gates.json` and
`EVIDENCE.md`. A clause without an executable check is not claimed as
implemented. `authorize` semantics additionally have TLA+ trace-conformance
tests. Any deviation must be listed in `EVIDENCE.md` under "Known gaps".
