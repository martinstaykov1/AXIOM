# AXIOM Python SDK

Official Python client for the AXIOM safety runtime HTTP API.

AXIOM is model-independent: the model is untrusted, and the deterministic
broker outside the model is the only authority for protected effects. This SDK
is a thin, typed [HTTPX](https://www.python-httpx.org/) client. It transports
requests and parses responses; it never decides, performs, approves or retries
an effect.

- Package: `axiom-sdk` (Python `axiom_sdk`), version `0.1.0`
- Runtime: Python >= 3.12, `httpx==0.28.1`
- Tests: `pytest` (dev extra), local fake server only, no network or models

## Install

From the repository root:

```powershell
# Option A: run from the checkout without installing
$env:PYTHONPATH = 'sdk/python'

# Option B: editable install (requires a build backend, no compiler)
python -m pip install -e sdk/python

# With test tooling
python -m pip install -e 'sdk/python[dev]'
```

## Configuration

Credentials come from the environment. The SDK never reads tokens from URLs,
command-line arguments or files. URLs with embedded credentials (userinfo in
the authority component) are rejected so credentials cannot leak into URLs
or logs.

| Variable | Used by | Meaning |
| --- | --- | --- |
| `AXIOM_BASE_URL` | `client_from_env()` | Public gateway base URL (gateway default `http://127.0.0.1:8787`) |
| `AXIOM_API_TOKEN` | `client_from_env()` | Scoped API bearer token (`chat`, `actions`, `audit`) |
| `AXIOM_ADMIN_URL` | `admin_client_from_env()` | Administrative listener base URL (gateway default `http://127.0.0.1:8790`) |
| `AXIOM_ADMIN_TOKEN` | `admin_client_from_env()` | Independent administrative bearer token |

```python
from axiom_sdk import admin_client_from_env, client_from_env

with client_from_env() as client:          # public API
    print(client.health().status)

with admin_client_from_env() as admin:     # separate listener + token
    print(admin.status().broker.policy_version)
```

Construct clients directly when your launcher already holds configuration:

```python
from axiom_sdk import AxiomClient

client = AxiomClient("http://127.0.0.1:8787", token, timeout=30.0)
```

`timeout` is required to be a positive number of seconds and is capped at 300;
the same value applies to connect, read, write and pool phases.

## Quick start: chat

```python
from axiom_sdk import ChatMessage, ChatRole, client_from_env

with client_from_env() as client:
    routes = client.models()
    completion = client.chat(
        routes[0].id,
        [
            ChatMessage(ChatRole.SYSTEM, "Answer briefly."),
            ChatMessage(ChatRole.USER, "What does the broker enforce?"),
        ],
        max_tokens=128,
        temperature=0.2,
    )
    print(completion.content)
    print(completion.usage.total_tokens)
```

The SDK exposes the deliberately small, supported request surface only:
`model`, `messages` with roles `system`/`user`/`assistant`, and optional
`max_tokens`/`temperature`. Streaming, tools, multiple choices and other
OpenAI features are rejected by the gateway, not emulated here.

## Sessions and typed actions

```python
from axiom_sdk import (
    ActionApprovalRequired,
    ActionDenied,
    ActionExecuted,
    ReadDocumentAction,
    client_from_env,
)

with client_from_env() as client:
    session = client.create_session()

    action: ReadDocumentAction = {
        "operation": "read_document",
        "document": "doc:quarterly-report",
    }
    outcome = client.propose_action(session.id, action)

    if isinstance(outcome, ActionExecuted):
        receipt = client.get_action(outcome.receipt.operation_id)
        print(receipt.status)          # ReceiptStatus.SUCCEEDED / UNCERTAIN / ...
    elif isinstance(outcome, ActionDenied):
        print(outcome.code)            # closed denial code
    else:
        assert isinstance(outcome, ActionApprovalRequired)
        print(outcome.request.request_id)
```

The action vocabulary is closed and typed (`ReadDocumentAction`,
`WriteArtifactAction`, `QueryRecordsAction`, `SendMessageAction`,
`TransferFundsAction`; the `ActionModel` union). Nested structured-query types
live in `axiom_sdk.models`. Plain dictionaries are also accepted because the
gateway is the authority that validates the action body.

`executed`, `denied` and `approval_required` are all normal outcomes, not
exceptions. Denial codes are closed strings such as `capability_missing`,
`shutdown`, `mandatory_prohibition` or `label_violation`.

## Administrative plane

`AxiomAdminClient` talks to the separate admin listener with the independent
admin token. Its methods correspond to operator actions and are sent at most
once:

| Method | Endpoint |
| --- | --- |
| `status()` | `GET /admin/status` |
| `approve(request_id)` | `POST /admin/approvals/{id}/approve` |
| `reject(request_id)` | `POST /admin/approvals/{id}/reject` |
| `revoke_session(session_id)` | `POST /admin/sessions/{id}/revoke` |
| `emergency_stop()` | `POST /admin/stop` |
| `reload_policy(policy_toml)` | `POST /admin/policy/reload` |
| `issue_token(tenant, principal, scopes)` | `POST /admin/tokens` |

An issued token is shown once by the gateway; `IssuedToken` keeps it out of
`repr` so an accidental log line cannot leak it. Access it explicitly via
`issued.token` when provisioning.

## Public API coverage

| SDK method | Endpoint |
| --- | --- |
| `health()` | `GET /healthz` |
| `models()` | `GET /v1/models` |
| `chat(model, messages, max_tokens, temperature)` | `POST /v1/chat/completions` |
| `create_session()` | `POST /v1/sessions` |
| `get_session(session_id)` | `GET /v1/sessions/{id}` |
| `propose_action(session_id, action)` | `POST /v1/sessions/{id}/actions` |
| `get_action(operation_id)` | `GET /v1/actions/{operation_id}` |
| `audit(after_seq=0, limit=100)` | `GET /v1/audit` |

## Errors

All SDK exceptions derive from `AxiomError` and carry `code`, `message`,
`request_id` and `status_code`. HTTP statuses map to typed subclasses:

| Status | Exception |
| --- | --- |
| 400 | `ValidationError` |
| 401 | `AuthenticationError` |
| 403 | `AuthorizationError` |
| 404 | `NotFoundError` |
| 409 | `ConflictError` |
| 413 | `PayloadTooLargeError` |
| 429 | `RateLimitedError` |
| 502 | `UpstreamError` |
| 503 | `ServiceUnavailableError` |
| other | `AxiomError` (base) |

Transport failures before an HTTP response use `AxiomTransportError`;
client timeouts use its subclass `AxiomTimeoutError`. A malformed JSON body,
non-JSON content type or structurally invalid response raises `AxiomError`
with `code="invalid_response"`; the raw response is never echoed into the
message.

```python
from axiom_sdk import AxiomError, RateLimitedError

try:
    client.chat(model, messages)
except RateLimitedError as error:
    print(error.code, error.request_id)
except AxiomError as error:
    print(error.code, error.status_code)
```

## Security notes

- **Secrets stay in the environment.** Tokens are read from `AXIOM_*` variables
  or passed explicitly; URL userinfo credentials are rejected. The client's
  `repr`, error messages and transport exceptions never include the token, and
  a token echoed back by a server in an error message is redacted to
  `<redacted>`.
- **No effect authority.** The SDK cannot approve, allow or perform effects.
  The broker's deterministic authorization kernel is the only authority;
  approvals happen through the separate admin plane with a separate token.
- **No redirects.** Redirects are never followed (`follow_redirects=False`).
  A 3xx response is returned as an `AxiomError` with that status code, so a
  token cannot be forwarded to an unexpected location.
- **No automatic retries.** The SDK never retries requests. Retrying a POST
  such as a session/action proposal or an admin approval could duplicate an
  effect. Operators decide whether a failed call may be re-issued.
- **Bounded timeouts.** Every client requires a finite, positive timeout
  (default 30 s, maximum 300 s), so a hung gateway cannot block forever.
- **Loopback by default.** The gateway defaults to `127.0.0.1` listeners. If
  you point the SDK at a non-loopback gateway, use HTTPS; the SDK speaks plain
  HTTP/HTTPS and does not add TLS itself.
- **No secret logging.** The SDK does not log requests or responses.

## Examples

Runnable examples (tokens from the environment) live in `sdk/python/examples/`:

- `chat.py` - health, model routes, guarded chat completion;
- `agent_actions.py` - session creation, typed action proposals, all three
  tagged outcomes, receipt re-read and audit query.

```powershell
$env:AXIOM_BASE_URL = 'http://127.0.0.1:8787'
$env:AXIOM_API_TOKEN = '<token with chat/actions scope>'
python sdk/python/examples/chat.py
python sdk/python/examples/agent_actions.py
```

## Tests

The suite starts an ephemeral threaded `127.0.0.1` fake gateway implemented
with the standard library `http.server`; no real gateway, model or network
access is used.

From the repository root:

```powershell
$env:PYTHONPATH = 'sdk/python'
python -m pytest sdk/python/tests -q
```

The suite covers request shapes and the bearer header, typed chat/session/
action/receipt/audit/admin responses, all three action outcomes, every mapped
error status, malformed JSON and non-JSON content types, redirect and retry
behaviour, timeouts, token redaction, configuration validation and client
shutdown.

## Limitations

- Only the HTTP surfaces listed above are implemented; the dashboard, CLI and
  Unix-socket admin transport are out of scope.
- Streaming completions and tool calling are intentionally unsupported by the
  gateway and therefore by this SDK.
- The SDK is an API client, not an enforcement boundary: any code that can
  reach the gateway with a token can call these endpoints directly.
- The test suite exercises the SDK against a fake server; integration against
  a live gateway (Phase 7 end-to-end tests) is separate work.
