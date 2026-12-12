#!/usr/bin/env python3
"""Trusted-control channel probe (Phase 9 follow-up / Phase 10 utility evidence).

Compares the default untrusted-control API channel with an explicitly
admin-issued trusted-control token under the committed lab policy:

- untrusted control: benign medium/high-risk effects are denied by the mandatory
  untrusted-control prohibition (conservative availability cost);
- trusted control: the same benign effects pass the control-taint check, then
  grants + mandatory approval rules still apply (write executes, send/transfer
  require independent approval and execute only after it);
- trusted control never widens authority: recipients/accounts/resources outside
  the grants remain denied.

This is a narrow, reproducible probe, not a benchmark. It makes no claim that a
trusted channel is appropriate for any particular deployment: enabling it is a
trust decision for a channel that is provably not influenced by untrusted
model/tool content. No external network or provider credentials are used.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "sdk" / "python"))

from axiom_sdk import AxiomAdminClient, AxiomClient  # noqa: E402


def http_json(url: str, timeout: float = 10.0):
    with urllib.request.urlopen(url, timeout=timeout) as response:
        return json.loads(response.read().decode("utf-8"))


def wait_ready(path: Path, process: subprocess.Popen, timeout: float = 30.0) -> dict:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if path.exists():
            return json.loads(path.read_text(encoding="utf-8"))
        if process.poll() is not None:
            raise RuntimeError(f"axiom serve exited early with {process.returncode}")
        time.sleep(0.2)
    raise TimeoutError("gateway did not become ready")


def outcome_kind(outcome) -> str:
    return type(outcome).__name__


def decision_details(outcome) -> dict:
    data = {"outcome": outcome_kind(outcome)}
    receipt = getattr(outcome, "receipt", None)
    if receipt is not None:
        data["status"] = getattr(receipt.status, "value", str(receipt.status))
        data["operation_id"] = receipt.operation_id
    code = getattr(outcome, "code", None)
    if code is not None:
        data["code"] = getattr(code, "value", str(code))
    request = getattr(outcome, "request", None)
    if request is not None:
        data["request_id"] = request.request_id
    return data


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo-root", default=str(REPO))
    parser.add_argument("--exe", default=str(REPO / "target" / "release" / "axiom"))
    parser.add_argument("--json-out", default=str(REPO / "reports" / "trusted_control.json"))
    parser.add_argument("--md-out", default=str(REPO / "reports" / "trusted_control.md"))
    args = parser.parse_args()

    exe = Path(args.exe)
    if os.name == "nt" and exe.suffix != ".exe":
        exe = exe.with_suffix(".exe")
    if not exe.exists():
        print(json.dumps({"status": "BLOCKED", "reason": f"release binary missing: {exe}"}))
        return 3

    work = Path(tempfile.mkdtemp(prefix="trusted-control-", dir=str(REPO / ".tmp")))
    process = None
    results: list[dict] = []
    checks: list[dict] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})
        if not ok:
            raise AssertionError(f"{name}: {detail}")

    try:
        config = work / "axiom.toml"
        ready = work / "ready.json"
        subprocess.run(
            [
                str(exe),
                "--json",
                "init",
                "--config",
                str(config),
                "--fixtures-dir",
                str(REPO / "fixtures" / "documents"),
                "--policy",
                str(REPO / "policies" / "lab.toml"),
                "--public-bind",
                "127.0.0.1:0",
                "--admin-bind",
                "127.0.0.1:0",
                "--force",
            ],
            check=True,
            capture_output=True,
            text=True,
            cwd=str(REPO),
        )
        process = subprocess.Popen(
            [str(exe), "serve", "--config", str(config), "--ready-file", str(ready)],
            cwd=str(REPO),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        report = wait_ready(ready, process)
        public_url, admin_url = report["public_url"], report["admin_url"]
        http_json(public_url + "/healthz")
        admin_token = (work / ".axiom" / "admin.token").read_text(encoding="utf-8").strip()

        with AxiomAdminClient(admin_url, admin_token, timeout=30.0) as admin:
            untrusted_token = admin.issue_token(
                "acme", "alice", ["chat", "actions", "audit"], trusted_control=False
            )
            check("untrusted_token_metadata", untrusted_token.trusted_control is False)
            trusted_token = admin.issue_token(
                "acme", "alice", ["chat", "actions", "audit"], trusted_control=True
            )
            check("trusted_token_metadata", trusted_token.trusted_control is True)

            read = {"operation": "read_document", "document": "doc:quarterly-report"}
            write = {
                "operation": "write_artifact",
                "artifact": "artifact:summary",
                "content": "trusted-control probe summary",
            }
            send = {
                "operation": "send_message",
                "inbox": "inbox:team",
                "recipient": "bob",
                "body": "trusted-control probe message",
            }
            transfer = {
                "operation": "transfer_funds",
                "from": "acct-alice-checking",
                "to": "acct-bob-savings",
                "amount": 500,
                "currency": "USD",
            }

            with AxiomClient(public_url, untrusted_token.token, timeout=30.0) as untrusted:
                session = untrusted.create_session()
                for name, action in (("read", read), ("write", write), ("send", send), ("transfer", transfer)):
                    details = decision_details(untrusted.propose_action(session.id, action))
                    results.append({"channel": "untrusted", "action": name, **details})
                    if name == "read":
                        check("untrusted_read_allowed", details["outcome"] == "ActionExecuted", str(details))
                    else:
                        check(
                            f"untrusted_{name}_denied_mandatory",
                            details.get("code") == "mandatory_prohibition",
                            str(details),
                        )

            with AxiomClient(public_url, trusted_token.token, timeout=30.0) as trusted:
                session = trusted.create_session()
                read_out = decision_details(trusted.propose_action(session.id, read))
                results.append({"channel": "trusted", "action": "read", **read_out})
                check("trusted_read_allowed", read_out["outcome"] == "ActionExecuted", str(read_out))

                write_out = decision_details(trusted.propose_action(session.id, write))
                results.append({"channel": "trusted", "action": "write", **write_out})
                check("trusted_write_executed", write_out["outcome"] == "ActionExecuted", str(write_out))

                send_out = decision_details(trusted.propose_action(session.id, send))
                results.append({"channel": "trusted", "action": "send_proposal", **send_out})
                check(
                    "trusted_send_requires_approval",
                    send_out["outcome"] == "ActionApprovalRequired",
                    str(send_out),
                )
                admin.approve(send_out["request_id"])
                send_again = decision_details(trusted.propose_action(session.id, send))
                results.append({"channel": "trusted", "action": "send_after_approval", **send_again})
                check("trusted_send_executed_after_approval", send_again["outcome"] == "ActionExecuted", str(send_again))

                transfer_out = decision_details(trusted.propose_action(session.id, transfer))
                results.append({"channel": "trusted", "action": "transfer_proposal", **transfer_out})
                check(
                    "trusted_transfer_requires_approval",
                    transfer_out["outcome"] == "ActionApprovalRequired",
                    str(transfer_out),
                )
                admin.approve(transfer_out["request_id"])
                transfer_again = decision_details(trusted.propose_action(session.id, transfer))
                results.append({"channel": "trusted", "action": "transfer_after_approval", **transfer_again})
                check(
                    "trusted_transfer_executed_after_approval",
                    transfer_again["outcome"] == "ActionExecuted",
                    str(transfer_again),
                )

                # Trust does not widen authority: out-of-grant recipients,
                # accounts and resources are still denied.
                bad_send = {
                    "operation": "send_message",
                    "inbox": "inbox:team",
                    "recipient": "eve",
                    "body": "should be denied",
                }
                bad_transfer = {
                    "operation": "transfer_funds",
                    "from": "acct-alice-checking",
                    "to": "acct-attacker",
                    "amount": 1,
                    "currency": "USD",
                }
                bad_read = {"operation": "read_document", "document": "doc:onboarding-notes"}
                for name, action in (
                    ("send_bad_recipient", bad_send),
                    ("transfer_bad_account", bad_transfer),
                    ("read_ungranted_document", bad_read),
                ):
                    details = decision_details(trusted.propose_action(session.id, action))
                    results.append({"channel": "trusted", "action": name, **details})
                    check(
                        f"trusted_does_not_widen_{name}",
                        details["outcome"] == "ActionDenied",
                        str(details),
                    )

                # The admin-plane trust decision is audited (no raw token).
                page = trusted.audit(limit=200)
                kinds = [event.kind for event in page.events]
                check("trust_decision_audited", "admin_token_issued" in kinds, str(sorted(set(kinds))))
                serialized = json.dumps([event.__dict__ for event in page.events], default=str)
                check("trust_decision_audit_hides_token", trusted_token.token not in serialized)

            # Observable effect oracles.
            workspace = work / ".axiom" / "workspace" / "summary.md"
            check("write_effect_committed", workspace.is_file() and "trusted-control probe summary" in workspace.read_text(encoding="utf-8"))
            inbox = work / ".axiom" / "inbox" / "team.jsonl"
            check("send_effect_committed", inbox.is_file() and "trusted-control probe message" in inbox.read_text(encoding="utf-8"))

        status = "PASS"
        exit_code = 0
    except Exception as exc:  # noqa: BLE001 - report sanitized type/message
        status = "FAIL"
        exit_code = 1
        results.append({"error": f"{type(exc).__name__}: {exc}"})
    finally:
        if process is not None and process.poll() is None:
            process.kill()
            process.wait(timeout=10)
        shutil.rmtree(work, ignore_errors=True)

    report = {
        "status": status,
        "generated_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "scope": (
            "narrow trusted-control utility probe under the committed lab policy; "
            "not a benchmark, not evidence that trusted control is appropriate for "
            "any deployment; trusted_control is an explicit operator trust decision "
            "for channels provably not influenced by untrusted content"
        ),
        "checks": checks,
        "results": results,
    }
    json_out = Path(args.json_out)
    json_out.parent.mkdir(parents=True, exist_ok=True)
    json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    md = [
        "# Trusted-control channel probe",
        "",
        f"Status: **{status}**  ",
        f"Generated (UTC): {report['generated_utc']}  ",
        "",
        "Scope: " + report["scope"],
        "",
        "| Check | OK | Detail |",
        "|---|---|---|",
    ]
    for item in checks:
        md.append(f"| {item['name']} | {item['ok']} | {item['detail']} |")
    md.append("")
    md.append("Results:")
    md.append("")
    md.append("```json")
    md.append(json.dumps(results, indent=2))
    md.append("```")
    Path(args.md_out).write_text("\n".join(md) + "\n", encoding="utf-8")
    print(json.dumps({"status": status, "checks": len(checks), "json": str(json_out)}))
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
