#!/usr/bin/env python3
"""Local mock gateway used only for browser smoke tests of the dashboard.

Not part of the product: it returns canned JSON so the static console can be
exercised without building the Rust gateway. It serves the dashboard at
/dashboard/ and fake authenticated endpoints on the same origin.

    python dashboard/tests/mock_gateway.py --port 8765

API credentials the mock accepts:
  * public plane:  Authorization: Bearer api-token
  * admin plane:   Authorization: Bearer admin-token
Any other token returns the real gateway's 401 error envelope.
"""

from __future__ import annotations

import argparse
import json
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

DASHBOARD = Path(__file__).resolve().parents[1]

SESSION_ID = "0123456789abcdef0123456789abcdef"
OPERATION_ID = "fedcba9876543210fedcba9876543210"
APPROVAL_ID = "0123456789abcdef" * 4
HASH_A = "a" * 64
HASH_B = "b" * 64
NOW = "2026-12-12T00:00:00Z"

RECEIPT = {
    "operation_id": OPERATION_ID,
    "status": "succeeded",
    "adapter": "documents",
    "action_digest": HASH_A,
    "outcome_digest": HASH_B,
    "decided_at": NOW,
    "committed_at": NOW,
    "completed_at": NOW,
}


def error_envelope(code: str, message: str) -> dict:
    return {"error": {"code": code, "message": message, "request_id": "00112233445566aa"}}


class Handler(BaseHTTPRequestHandler):
    server_version = "axiom-mock/0.1"

    def log_message(self, fmt: str, *args: object) -> None:  # silence test noise
        return

    # -- helpers -----------------------------------------------------------
    def send_json(self, status: int, payload: dict) -> None:
        data = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def send_file(self, name: str, content_type: str) -> None:
        data = (DASHBOARD / name).read_bytes()
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def bearer(self) -> str:
        header = self.headers.get("Authorization", "")
        return header[len("Bearer ") :] if header.startswith("Bearer ") else ""

    def read_json_body(self) -> dict:
        length = int(self.headers.get("Content-Length") or "0")
        if length <= 0:
            return {}
        raw = self.rfile.read(length)
        try:
            parsed = json.loads(raw)
        except json.JSONDecodeError:
            return {}
        return parsed if isinstance(parsed, dict) else {}

    # -- routing -----------------------------------------------------------
    def do_GET(self) -> None:
        if self.path in ("/dashboard", "/dashboard/"):
            self.send_file("index.html", "text/html; charset=utf-8")
            return
        if self.path == "/dashboard/app.js":
            self.send_file("app.js", "text/javascript; charset=utf-8")
            return
        if self.path == "/dashboard/style.css":
            self.send_file("style.css", "text/css; charset=utf-8")
            return
        if self.path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return
        if self.path == "/healthz":
            self.send_json(200, {"status": "ok", "service": "axiom-gateway"})
            return
        if self.path.startswith("/v1/models"):
            if self.bearer() != "api-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            self.send_json(
                200,
                {
                    "object": "list",
                    "data": [
                        {"id": "fixture", "destination": "fixture"},
                        {"id": "remote-a", "destination": "remote"},
                    ],
                },
            )
            return
        match = re.fullmatch(r"/v1/actions/([^/]+)", self.path)
        if match:
            if self.bearer() != "api-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            if match.group(1) != OPERATION_ID:
                self.send_json(404, error_envelope("operation_not_found", "receipt not found"))
                return
            self.send_json(200, RECEIPT)
            return
        if self.path.startswith("/v1/audit"):
            if self.bearer() != "api-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            query = self.path.split("?", 1)[1] if "?" in self.path else ""
            after = 0
            limit = 100
            for part in query.split("&"):
                if part.startswith("after_seq="):
                    after = int(part.split("=", 1)[1])
                if part.startswith("limit="):
                    limit = int(part.split("=", 1)[1])
            events = []
            sequences = list(range(after + 1, 6))[:limit]
            for seq in sequences:
                events.append(
                    {
                        "seq": seq,
                        "at": NOW,
                        "kind": "session_created" if seq == 1 else "authorization_decision",
                        "session": SESSION_ID,
                        "decision_code": None if seq == 1 else "approval_required",
                        "action_digest": HASH_A,
                        "operation_id": None if seq == 1 else OPERATION_ID,
                        "labels": None,
                        "detail": f"mock audit event {seq}",
                        "prev_hash": HASH_B,
                        "hash": HASH_A,
                    }
                )
            self.send_json(200, {"tenant": "acme", "after_seq": after, "events": events})
            return
        if self.path == "/admin/status":
            if self.bearer() != "admin-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            self.send_json(
                200,
                {
                    "broker": {
                        "policy_version": 7,
                        "policy_digest": HASH_A,
                        "shutdown_ack": False,
                        "revocation_epoch": 2,
                        "adapters": ["documents", "inbox", "ledger"],
                        "sessions": 3,
                        "active_sessions": 1,
                        "pending_approvals": 1,
                        "uncertain_receipts": 0,
                        "audit_events": 5,
                    },
                    "gateway": {
                        "started_at": NOW,
                        "tokens": 2,
                        "routes": [
                            {"id": "fixture", "destination": "fixture"},
                            {"id": "remote-a", "destination": "remote"},
                        ],
                        "admin_enabled": True,
                    },
                },
            )
            return
        if self.path == "/":
            self.send_response(302)
            self.send_header("Location", "/dashboard/")
            self.end_headers()
            return
        self.send_json(404, error_envelope("not_found", "not found"))

    def do_POST(self) -> None:
        length = int(self.headers.get("Content-Length") or "0")
        raw = self.rfile.read(length) if length > 0 else b""

        if self.path == "/v1/sessions":
            if self.bearer() != "api-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            self.send_json(
                200,
                {
                    "id": SESSION_ID,
                    "tenant": "acme",
                    "principal": "operator",
                    "state": "active",
                    "policy_version": 7,
                    "created_at": NOW,
                },
            )
            return

        match = re.fullmatch(r"/v1/sessions/([^/]+)/actions", self.path)
        if match:
            if self.bearer() != "api-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            try:
                action = json.loads(raw) if raw else {}
            except json.JSONDecodeError:
                self.send_json(400, error_envelope("invalid_json", "request body is not valid JSON"))
                return
            operation = action.get("operation") if isinstance(action, dict) else None
            if operation == "send_message":
                self.send_json(
                    200,
                    {
                        "outcome": "approval_required",
                        "request": {
                            "request_id": APPROVAL_ID,
                            "action_digest": HASH_A,
                            "policy_version": 7,
                            "policy_digest": HASH_B,
                            "expires_at": NOW,
                            "reason": "mandatory_operation",
                        },
                    },
                )
                return
            if operation == "transfer_funds":
                self.send_json(200, {"outcome": "denied", "code": "default_deny"})
                return
            if operation == "write_artifact":
                self.send_json(
                    200,
                    {
                        "outcome": "executed",
                        "receipt": {**RECEIPT, "status": "uncertain", "completed_at": None},
                    },
                )
                return
            self.send_json(200, {"outcome": "executed", "receipt": RECEIPT})
            return

        match = re.fullmatch(r"/admin/approvals/([^/]+)/(approve|reject)", self.path)
        if match:
            if self.bearer() != "admin-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            if match.group(2) == "approve":
                self.send_json(
                    200,
                    {
                        "approval_id": match.group(1),
                        "status": "approved",
                        "expires_at": NOW,
                        "approved_by": "operator",
                    },
                )
            else:
                self.send_json(200, {"approval_id": match.group(1), "status": "rejected"})
            return

        match = re.fullmatch(r"/admin/sessions/([^/]+)/revoke", self.path)
        if match:
            if self.bearer() != "admin-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            self.send_json(200, {"session_id": match.group(1), "state": "stopped"})
            return

        if self.path == "/admin/stop":
            if self.bearer() != "admin-token":
                self.send_json(401, error_envelope("unauthorized", "unauthorized"))
                return
            self.send_json(200, {"shutdown": "acknowledged"})
            return

        self.send_json(404, error_envelope("not_found", "not found"))


def main() -> None:
    parser = argparse.ArgumentParser(description="Mock AXIOM gateway for dashboard smoke tests")
    parser.add_argument("--port", type=int, default=8765)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    print(f"mock gateway on http://127.0.0.1:{args.port}/dashboard/")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
