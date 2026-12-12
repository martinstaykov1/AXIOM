# AXIOM CLI and configuration

The `axiom` binary is the trusted local administrative tool. It bootstraps the
gateway, runs readiness checks, performs administrative operations over the
protected admin plane, and runs verification/benchmarks.

## Commands

| Command | Purpose | Notes |
|---|---|---|
| `axiom init --config axiom.toml --fixtures-dir fixtures/documents --policy policies/lab.toml` | Create starter configuration and secret files | Writes `.axiom/admin.token`, `.axiom/approval.key`, `.axiom/api.token` with restrictive permissions (0600 on Unix); refuses to overwrite without `--force` |
| `axiom serve --config axiom.toml [--ready-file ready.json]` | Build broker/store/policy/tools/models/guard and bind public+admin listeners | Prints/writes a ready report with the **actual** bound URLs (supports port 0); fail-closed startup; `Ctrl+C` acknowledges an emergency stop |
| `axiom doctor [--config axiom.toml]` | Local readiness checks | Exit 1 only when a check FAILs; BLOCKED (e.g. non-Linux runtime) is disclosed but not a config failure |
| `axiom policy validate --path policies/lab.toml` | Validate versioned policy | Prints version, digest, grant count |
| `axiom status [--public-url ...]` | Admin `/admin/status` (+ optional public `/healthz`) | Defaults to `http://127.0.0.1:8790` and `.axiom/admin.token` |
| `axiom approve <request-id>` / `axiom reject <request-id>` | Decide a pending approval | Request ids are 64-hex; approve only after reviewing the challenge |
| `axiom revoke <session-id>` | Stop a session | Session ids are 32-hex |
| `axiom stop --yes` | Emergency stop | Requires explicit `--yes`; durably disables new effects |
| `axiom token issue --tenant acme --principal alice --scope chat --scope actions [--trusted-control]` | Issue a scoped API token | Raw token is printed **once**; only its SHA-256 hash is stored. `--trusted-control` is an explicit operator trust decision (default untrusted; audited; grants/approvals unchanged) |
| `axiom verify [--quick]` | Run `scripts/verify.ps1` (Windows) or `scripts/verify.sh` | Returns the verification exit code |
| `axiom benchmark --mode kernel --iterations 5000 --policy policies/lab.toml` | Deterministic `authorize()` microbenchmark | Batch-timed nanoseconds/decision |
| `axiom benchmark --mode gateway --public-url ... --api-token-file ... --iterations 25` | Loopback gateway latency | Health/models/typed action/chat p50/p95/p99; no external providers |

Global flag `--json` emits one compact JSON line; the default is pretty JSON.

Token resolution for admin commands: `--admin-token-file`, else
`AXIOM_ADMIN_TOKEN`, else `.axiom/admin.token`. URLs: `--admin-url`, else
`AXIOM_ADMIN_URL`, else `http://127.0.0.1:8790`. Public: `--public-url`, else
`AXIOM_PUBLIC_URL`, else `http://127.0.0.1:8787`.

## Configuration (`axiom.toml`)

The CLI writes a complete starter configuration. Sections are closed
(unknown keys are rejected) and secrets are **never inlined**; only paths to
operator-managed secret files are stored.

```toml
[gateway]
public_bind = "127.0.0.1:8787"   # port 0 = ephemeral, reported by ready file
admin_bind = "127.0.0.1:8790"
profile = "strict"                # strict | assistant
max_request_bytes = 1048576
model_call_timeout_secs = 60
allow_non_loopback_bind = false
admin_principal = "operator"

[broker]
database = ".axiom/axiom.sqlite3"
policy = "policies/lab.toml"
approval_ttl_secs = 300
adapter_timeout_secs = 30

[secrets]
admin_token_file = ".axiom/admin.token"   # >= 32 random chars; bearer token
approval_key_file = ".axiom/approval.key" # 64 lowercase hex (HMAC approval key)

# Required only for profile = "assistant"; loopback http only.
[guard]
endpoint = "http://127.0.0.1:9000"
timeout_secs = 60

[[models.routes]]
id = "fixture"                    # client-visible model route id (closed set)
kind = "fixture"                  # fixture | openai | anthropic | llama_local
upstream_model = "fixture-model"
# fixture_reply = "{\"category\":\"info\",\"code\":\"OK_1\"}"  # strict profile demo
# openai/anthropic: base_url = "https://api.example/v1", api_key_env = "PROVIDER_KEY"
# llama_local: base_url = "http://127.0.0.1:8080/v1" (loopback http only)

[tools]
documents_root = "fixtures/documents"   # must exist; mapped files only
workspace_root = ".axiom/workspace"     # created if missing
inbox_root = ".axiom/inbox"             # created if missing
recipients = ["bob", "carol"]
allowed_currencies = ["USD"]

[[tools.documents]]
resource = "doc:quarterly-report"
file = "quarterly-report.txt"

[[tools.artifacts]]
resource = "artifact:summary"
file = "summary.md"

[[tools.inboxes]]
resource = "inbox:team"
file = "team.jsonl"

[[tools.accounts]]
account = "acct-alice-checking"
balance = 100000

[[tools.datasets]]
id = "dataset:sales"
rows = [{ region = "north", amount = 100 }]

[[resources]]                      # trusted labels for opaque resources
id = "doc:quarterly-report"
confidentiality = "internal"       # public | internal | confidential | restricted
integrity = "trusted"              # trusted | untrusted

# [[release_grants]]               # off-host data release, exact match only
# tenant = "acme"
# adapter_id = "openai"
# max_confidentiality = "internal"

[bootstrap]                        # optional trusted local token import at startup
tenant = "acme"
principal = "alice"
scopes = ["chat", "actions", "audit"]
api_token_file = ".axiom/api.token"
```

Relative paths resolve against the configuration file's directory.

## Security model

- The CLI is local trusted tooling. It never logs or prints provider
  credentials, capability ids or API tokens, except the explicit one-time
  `token issue` output.
- Secret files are created with restrictive permissions; on Windows, file ACLs
  are the operator's responsibility.
- `axiom serve` fails closed if the policy, approval key, admin token,
  bootstrap token (when configured), tools roots/mappings, model routes or
  guard configuration are invalid.
- The admin plane is a **separate listener** with an independent 256-bit
  credential; ordinary API tokens cannot reach it. The dashboard carries a
  loopback-only CORS policy on the admin listener (the dashboard may run on an
  ephemeral port), which adds no authority: every admin route still requires the
  independent bearer token.
- Remote model destinations are data releases and require an exact
  `[[release_grants]]` entry; absent grants are denied and audited.
- By default every public-API action is treated as untrusted-control input, so
  the mandatory `forbid_untrusted_control_effects` rule blocks medium/high-risk
  effects even when a grant exists. An operator can issue a **trusted-control**
  API token (`axiom token issue --trusted-control`, `bootstrap.trusted_control = true`,
  or `trusted_control` in `POST /admin/tokens`) only for channels where the
  platform certifies proposals are human/trusted-principal originated and not
  influenced by untrusted model/tool content. The trust decision is audited
  (`admin_token_issued`), the raw token is never logged, and the kernel still
  enforces grants, mandatory approval rules and all argument constraints —
  trust changes only the control-taint input, never authority.
- `axiom benchmark` never contacts external providers; gateway mode targets the
  operator's loopback gateway only.
- Benchmarks in `reports/benchmarks.json` are CPU/fixture microbenchmarks and
  explicitly do **not** measure real Qwen/llama.cpp inference,
  AgentDojo/AgentDyn scenarios or cross-model comparisons.
