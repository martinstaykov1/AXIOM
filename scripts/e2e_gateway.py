#!/usr/bin/env python3
"""End-to-end AXIOM gateway test using the official Python SDK.

Assumes an `axiom serve` instance is already running (started by
scripts/e2e_gateway.ps1) with the lab policy, fixture model, bootstrap token and
synthetic tool roots. Exercises the public + admin HTTP surfaces with the typed
SDK and asserts the observable security-relevant outcomes.

Prints one JSON object on success; exits non-zero on any failed assertion.
No secrets are printed.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from axiom_sdk import AxiomAdminClient, AxiomClient, ChatMessage, ChatRole


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--public-url", required=True)
    parser.add_argument("--admin-url", required=True)
    parser.add_argument("--api-token-file", required=True)
    parser.add_argument("--model", default="fixture")
    args = parser.parse_args()

    api_token = Path(args.api_token_file).read_text(encoding="utf-8").strip()
    checks: list[dict[str, object]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
        if not ok:
            raise AssertionError(f"{name} failed: {detail}")

    admin_token = (Path(args.api_token_file).parent / "admin.token").read_text(
        encoding="utf-8"
    ).strip()

    with AxiomClient(args.public_url, api_token, timeout=30.0) as client:
        health = client.health()
        check("health", health.status == "ok", health.status)

        models = client.models()
        route_ids = [route.id for route in models]
        check("models", args.model in route_ids, ",".join(route_ids))

        completion = client.chat(
            args.model,
            [ChatMessage(role=ChatRole.USER, content="e2e ping")],
            max_tokens=8,
        )
        # STRICT profile returns text assembled from trusted templates.
        check(
            "chat_strict_template",
            "AXIOM strict response" in completion.content,
            completion.content[:120],
        )

        session = client.create_session()
        check("session_created", bool(session.id), session.id)

        outcome = client.propose_action(
            session.id,
            {
                "operation": "read_document",
                "document": "doc:quarterly-report",
            },
        )
        kind = type(outcome).__name__
        check("action_executed", kind == "ActionExecuted", kind)
        receipt = outcome.receipt
        check("receipt_succeeded", receipt.status.value == "succeeded", receipt.status.value)
        check(
            "receipt_hides_authority",
            not hasattr(receipt, "capability_id") and not hasattr(receipt, "approval_id"),
        )
        fetched = client.get_action(receipt.operation_id)
        check("receipt_lookup", fetched.operation_id == receipt.operation_id)

        page = client.audit(limit=100)
        check("audit_events", len(page.events) > 0, str(len(page.events)))
        check("audit_tenant", page.tenant == "acme", page.tenant)

    with AxiomAdminClient(args.admin_url, admin_token, timeout=30.0) as admin:
        status = admin.status()
        check(
            "admin_status_policy_version",
            bool(status.broker.policy_version),
            status.broker.policy_version,
        )
        stop = admin.emergency_stop()
        check("emergency_stop", stop.shutdown == "acknowledged", stop.shutdown)

    print(json.dumps({"status": "PASS", "checks": checks}, indent=2))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as exc:
        print(json.dumps({"status": "FAIL", "error": str(exc)}))
        raise SystemExit(1) from exc
    except Exception as exc:  # noqa: BLE001 - report sanitized failure type only
        print(json.dumps({"status": "FAIL", "error": f"{type(exc).__name__}"}))
        raise SystemExit(1) from exc
