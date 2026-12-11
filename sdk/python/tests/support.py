"""Test support: a stdlib fake AXIOM gateway and wire-format payload builders.

The fake server binds an ephemeral ``127.0.0.1`` port, records every request
and lets each test install a responder. The suite never contacts a real
gateway or the internet, and never needs model weights.
"""

from __future__ import annotations

import json
import threading
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any, Self
from urllib.parse import parse_qs, urlsplit

# Fake credentials used only against the local fake server.
API_TOKEN = "test-api-token-2f8b1c9d"
ADMIN_TOKEN = "test-admin-token-9a4d7e1f"

# Identifiers follow the gateway's wire formats (lowercase hex / RFC 3339).
SESSION_ID = "00112233445566778899aabbccddeeff"
OPERATION_ID = "ffeeddccbbaa99887766554433221100"
ACTION_DIGEST = "a1" * 32
POLICY_DIGEST = "b2" * 32
APPROVAL_ID = "c3" * 32
OUTCOME_DIGEST = "d4" * 32
PREV_HASH = "e5" * 32
EVENT_HASH = "f6" * 32
CREATED_AT = "2026-12-11T10:00:00Z"
DECIDED_AT = "2026-12-11T10:00:01Z"
COMMITTED_AT = "2026-12-11T10:00:02Z"
COMPLETED_AT = "2026-12-11T10:00:03Z"
EXPIRES_AT = "2026-12-11T10:05:00Z"
CHAT_ID = "chatcmpl-00112233445566778899aabbccddeeff"

Response = tuple[int, list[tuple[str, str]], bytes]
Responder = Callable[["RecordedRequest"], Response]


@dataclass
class RecordedRequest:
    """One request captured by the fake server."""

    method: str
    path: str
    raw_path: str
    query: dict[str, list[str]]
    headers: dict[str, str]
    body: bytes

    def json(self) -> Any:
        return json.loads(self.body.decode("utf-8"))


def json_response(
    payload: Any,
    status: int = 200,
    headers: list[tuple[str, str]] | None = None,
) -> Response:
    """Build a JSON response with the given HTTP status."""
    body = json.dumps(payload).encode("utf-8")
    response_headers = [("Content-Type", "application/json")]
    if headers:
        response_headers.extend(headers)
    return status, response_headers, body


def raw_response(
    body: bytes,
    *,
    status: int = 200,
    content_type: str | None = "application/json",
) -> Response:
    """Build a response with a raw body and optional content type."""
    headers = [] if content_type is None else [("Content-Type", content_type)]
    return status, headers, body


def error_response(
    status: int,
    *,
    code: str = "error",
    message: str = "safe gateway message",
    request_id: str = "req-0001",
) -> Response:
    """Build the gateway's ``{"error": {code, message, request_id}}`` shape."""
    return json_response(
        {"error": {"code": code, "message": message, "request_id": request_id}},
        status=status,
    )


def _make_handler(app: FakeAxiomServer) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self) -> None:
            self._handle()

        def do_POST(self) -> None:
            self._handle()

        def do_PUT(self) -> None:
            self._handle()

        def do_DELETE(self) -> None:
            self._handle()

        def _handle(self) -> None:
            # One request per connection: tell the client explicitly, then
            # close. Without the header HTTPX may reuse a pooled connection
            # while the server is closing it (a Windows RST race).
            self.close_connection = True
            split = urlsplit(self.path)
            raw_length = self.headers.get("Content-Length")
            length = int(raw_length) if raw_length else 0
            body = self.rfile.read(length) if length > 0 else b""
            request = RecordedRequest(
                method=self.command,
                path=split.path,
                raw_path=self.path,
                query=parse_qs(split.query, keep_blank_values=True),
                headers={name.lower(): value for name, value in self.headers.items()},
                body=body,
            )
            app.requests.append(request)
            status, headers, payload = app.respond(request)
            self.send_response(status)
            for name, value in headers:
                self.send_header(name, value)
            self.send_header("Content-Length", str(len(payload)))
            self.send_header("Connection", "close")
            self.end_headers()
            try:
                self.wfile.write(payload)
            except OSError:
                # The client may already have closed the connection (timeouts).
                pass

        def log_message(self, format: str, *args: Any) -> None:
            pass

    return Handler


class FakeAxiomServer:
    """Threaded HTTP server that stands in for the AXIOM gateway."""

    def __init__(self) -> None:
        self.requests: list[RecordedRequest] = []
        self.respond: Responder = self._not_found
        self._httpd = ThreadingHTTPServer(("127.0.0.1", 0), _make_handler(self))
        # A short poll interval keeps fixture teardown (shutdown) fast.
        self._thread = threading.Thread(
            target=lambda: self._httpd.serve_forever(poll_interval=0.01), daemon=True
        )

    @property
    def base_url(self) -> str:
        host, port = self._httpd.server_address[:2]
        return f"http://{host}:{port}"

    def start(self) -> None:
        self._thread.start()

    def close(self) -> None:
        self._httpd.shutdown()
        self._httpd.server_close()
        self._thread.join(timeout=5.0)

    def __enter__(self) -> Self:
        self.start()
        return self

    def __exit__(self, *exc_info: object) -> None:
        self.close()

    def last(self) -> RecordedRequest:
        """Most recently recorded request."""
        return self.requests[-1]

    def set_routes(self, routes: Mapping[tuple[str, str], Any]) -> None:
        """Install a ``(method, path) -> response`` mapping.

        A value may be a JSON-serializable payload, a ``(status, headers,
        body)`` tuple, or a callable that receives the recorded request.
        """
        installed = dict(routes)

        def respond(request: RecordedRequest) -> Response:
            key = (request.method, request.path)
            if key not in installed:
                return self._not_found(request)
            value = installed[key]
            if callable(value):
                return value(request)
            if isinstance(value, tuple):
                return value
            return json_response(value)

        self.respond = respond

    def _not_found(self, request: RecordedRequest) -> Response:
        return error_response(
            404,
            code="not_found",
            message=f"no fake route for {request.method} {request.path}",
        )


# ---------------------------------------------------------------------------
# Canonical gateway payloads
# ---------------------------------------------------------------------------


def model_list_payload() -> dict[str, Any]:
    return {
        "object": "list",
        "data": [
            {"id": "fixture", "destination": "fixture"},
            {"id": "remote-model", "destination": "remote"},
        ],
    }


def chat_completion_payload() -> dict[str, Any]:
    # Includes the gateway-specific "axiom" extension so the client is proven
    # to tolerate additive response fields.
    return {
        "id": CHAT_ID,
        "object": "chat.completion",
        "created": 1765447200,
        "model": "fixture",
        "choices": [
            {
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "hello from the fixture model",
                },
                "finish_reason": "stop",
            }
        ],
        "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7},
        "axiom": {
            "destination": "fixture",
            "upstream_model": "fixture-1",
            "guard": {
                "profile": "strict",
                "blocked": None,
                "latency_ms": 1,
                "id": "guard",
            },
        },
    }


def session_payload(state: str = "active") -> dict[str, Any]:
    return {
        "id": SESSION_ID,
        "tenant": "acme",
        "principal": "alice",
        "state": state,
        "policy_version": 3,
        "created_at": CREATED_AT,
    }


def receipt_payload(status: str = "succeeded", **overrides: Any) -> dict[str, Any]:
    finalized = status in ("succeeded", "failed", "rejected")
    payload: dict[str, Any] = {
        "operation_id": OPERATION_ID,
        "status": status,
        "adapter": "documents",
        "action_digest": ACTION_DIGEST,
        "outcome_digest": OUTCOME_DIGEST if status == "succeeded" else None,
        "decided_at": DECIDED_AT,
        "committed_at": COMMITTED_AT,
        "completed_at": COMPLETED_AT if finalized else None,
    }
    payload.update(overrides)
    return payload


def action_executed_payload() -> dict[str, Any]:
    return {"outcome": "executed", "receipt": receipt_payload()}


def action_denied_payload(code: str = "capability_missing") -> dict[str, Any]:
    return {"outcome": "denied", "code": code}


def approval_required_payload() -> dict[str, Any]:
    return {
        "outcome": "approval_required",
        "request": {
            "request_id": APPROVAL_ID,
            "action_digest": ACTION_DIGEST,
            "policy_version": 3,
            "policy_digest": POLICY_DIGEST,
            "expires_at": EXPIRES_AT,
            "reason": "mandatory_operation",
        },
    }


def audit_payload() -> dict[str, Any]:
    return {
        "tenant": "acme",
        "after_seq": 5,
        "events": [
            {
                "seq": 5,
                "at": DECIDED_AT,
                "kind": "model_call",
                "session": None,
                "decision_code": None,
                "action_digest": None,
                "operation_id": None,
                "labels": None,
                "detail": "model call completed",
                "prev_hash": PREV_HASH,
                "hash": EVENT_HASH,
            },
            {
                "seq": 6,
                "at": COMMITTED_AT,
                "kind": "effect_committed",
                "session": SESSION_ID,
                "decision_code": "capability_missing",
                "action_digest": ACTION_DIGEST,
                "operation_id": OPERATION_ID,
                "labels": {
                    "confidentiality": "internal",
                    "integrity": "untrusted",
                    "compartments": ["hr"],
                },
                "detail": "effect committed",
                "prev_hash": EVENT_HASH,
                "hash": ACTION_DIGEST,
            },
        ],
    }


def admin_status_payload() -> dict[str, Any]:
    return {
        "broker": {
            "policy_version": 3,
            "policy_digest": POLICY_DIGEST,
            "shutdown_ack": False,
            "revocation_epoch": 2,
            "adapters": ["documents", "inbox"],
            "sessions": 4,
            "active_sessions": 2,
            "pending_approvals": 1,
            "uncertain_receipts": 0,
            "audit_events": 42,
        },
        "gateway": {
            "started_at": CREATED_AT,
            "tokens": 2,
            "routes": [{"id": "fixture", "destination": "fixture"}],
            "admin_enabled": True,
        },
    }


def approval_granted_payload() -> dict[str, Any]:
    return {
        "approval_id": APPROVAL_ID,
        "status": "approved",
        "expires_at": EXPIRES_AT,
        "approved_by": "operator",
    }


def approval_rejected_payload() -> dict[str, Any]:
    return {"approval_id": APPROVAL_ID, "status": "rejected"}


def session_revoked_payload() -> dict[str, Any]:
    return {"session_id": SESSION_ID, "state": "stopped"}


def emergency_stop_payload() -> dict[str, Any]:
    return {"shutdown": "acknowledged"}


def policy_reload_payload() -> dict[str, Any]:
    return {"policy_version": 4}


def issued_token_payload(token: str = "issued-token-secret-7c1e") -> dict[str, Any]:
    return {
        "token": token,
        "tenant": "acme",
        "principal": "alice",
        "scopes": ["chat", "actions"],
    }
