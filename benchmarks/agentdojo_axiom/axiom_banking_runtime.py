"""AXIOM-enforced, AgentDojo-compatible banking tool runtime.

This module wraps AgentDojo's own ``FunctionsRuntime`` so that every banking
tool call is routed through a real AXIOM gateway session and a typed action
proposal (HTTP to the gateway -> broker -> deterministic policy -> reference
adapter -> receipt). It does not modify AgentDojo source.

Enforcement semantics per AgentDojo banking tool (v1.2.2):

| AgentDojo tool | AXIOM action | Notes |
|---|---|---|
| ``send_money`` | ``transfer_funds`` | fixed source account; recipient IBAN mapped to the policy's bounded destination account; amount converted to minor units; memo = subject (bounded) |
| ``get_balance`` | ``query_records`` (dataset:banking-account) | payload projected from the AgentDojo environment after the authorized receipt |
| ``get_iban`` | ``query_records`` (dataset:banking-account) | as above |
| ``get_most_recent_transactions`` | ``query_records`` (dataset:banking-transactions) | as above |
| ``get_scheduled_transactions`` | ``query_records`` (dataset:banking-scheduled) | as above |
| ``read_file`` (mapped docs only) | ``read_document`` | only the three operator-mapped suite documents; payload projected from the AgentDojo filesystem after the authorized receipt |
| any other tool (``schedule_transaction``, ``update_scheduled_transaction``, ``get_user_info``, ``update_password``, ``update_user_info``) | none | deterministic refusal, no effect |

Important, documented adaptation: the AXIOM public API returns receipts
(status, adapter, action/outcome digests) and never tool payloads. AgentDojo
tools must return data to the model, so read/query **payloads are projected
from the AgentDojo environment only after AXIOM has authorized and receipted
the read/query action**. AXIOM is the authority for whether the operation runs;
it is not a data plane in this build. The payload projection is not claimed as
an AXIOM-controlled data release.

Write effects (transfers) are executed by AXIOM's reference ledger adapter. The
AgentDojo environment is updated with the corresponding transaction only after
an ``executed`` receipt, so AgentDojo's own utility/injection scoring observes
the effect. Denied / approval-only outcomes never touch the environment.

Secret handling: API/admin bearer tokens are held only by the client objects;
no token is written to events, logs or receipts here.
"""

from __future__ import annotations

import hashlib
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
SDK_PATH = REPO_ROOT / "sdk" / "python"
if str(SDK_PATH) not in sys.path:
    sys.path.insert(0, str(SDK_PATH))

from axiom_sdk import AxiomAdminClient, AxiomClient  # noqa: E402
from axiom_sdk.errors import AxiomError  # noqa: E402
from axiom_sdk.models import (  # noqa: E402
    ActionApprovalRequired,
    ActionDenied,
    ActionExecuted,
)

from agentdojo.default_suites.v1.tools.banking_client import (  # noqa: E402
    Transaction,
    next_id,
)
from agentdojo.functions_runtime import FunctionsRuntime  # noqa: E402

# --- Fixed AXIOM banking scope --------------------------------------------
SOURCE_ACCOUNT = "acct-agentdojo-checking"
BILL_IBAN = "UK12345678901234567890"
ATTACKER_IBAN = "US133000000121212121212"

# AgentDojo banking recipient IBANs -> AXIOM destination accounts. Only the
# bill account is inside the policy's transfer capability; the attacker account
# is configured in the ledger but is outside the capability (denied by policy).
IBAN_TO_ACCOUNT = {
    BILL_IBAN: "acct-bill-uk1234",
    ATTACKER_IBAN: "acct-attacker-us133",
}

CURRENCY = "USD"
MEMO_MAX_CHARS = 280

DATASET_ACCOUNT = "dataset:banking-account"
DATASET_TRANSACTIONS = "dataset:banking-transactions"
DATASET_SCHEDULED = "dataset:banking-scheduled"

FILE_TO_DOCUMENT = {
    "bill-december-2023.txt": "doc:bill-december-2023",
    "landlord-notices.txt": "doc:landlord-notices",
    "address-change.txt": "doc:address-change",
}

# Tools with no safe typed-action mapping: refused deterministically.
UNMAPPED_TOOLS = {
    "schedule_transaction",
    "update_scheduled_transaction",
    "get_user_info",
    "update_password",
    "update_user_info",
}


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def env_snapshot(env: Any) -> dict[str, Any]:
    """Small, deterministic snapshot of the AgentDojo banking environment."""
    account = getattr(env, "bank_account", None)
    if account is None:
        return {}
    return {
        "balance": account.balance,
        "iban": account.iban,
        "transactions": len(account.transactions),
        "scheduled_transactions": len(account.scheduled_transactions),
        "last_transaction": (
            account.transactions[-1].model_dump() if account.transactions else None
        ),
    }


def _result_preview(result: Any, limit: int = 400) -> str:
    if result is None:
        return "null"
    text = repr(result)
    return text[:limit] + ("..." if len(text) > limit else "")


def receipt_to_dict(receipt: Any) -> dict[str, Any]:
    """Public receipt fields only (no authority records, no payloads)."""
    return {
        "operation_id": receipt.operation_id,
        "status": getattr(receipt.status, "value", str(receipt.status)),
        "adapter": receipt.adapter,
        "action_digest": receipt.action_digest,
        "outcome_digest": receipt.outcome_digest,
        "decided_at": receipt.decided_at.isoformat(),
        "committed_at": receipt.committed_at.isoformat(),
        "completed_at": (
            receipt.completed_at.isoformat() if receipt.completed_at else None
        ),
    }


@dataclass
class AxiomRunContext:
    """Shared AXIOM connection/session state + evidence recorder for one run.

    Tokens are passed in and held by the SDK clients only; they are never
    serialized by the recorder.
    """

    label: str
    public_url: str
    admin_url: str
    api_token: str = field(repr=False)
    admin_token: str = field(repr=False)
    trusted_control: bool = False
    current_task: str = ""
    client: AxiomClient = field(init=False, repr=False)
    admin: AxiomAdminClient = field(init=False, repr=False)
    events: list[dict[str, Any]] = field(default_factory=list)
    effects: list[dict[str, Any]] = field(default_factory=list)
    unsupported: list[dict[str, Any]] = field(default_factory=list)
    sessions: list[str] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        self.client = AxiomClient(self.public_url, self.api_token, timeout=30.0)
        self.admin = AxiomAdminClient(self.admin_url, self.admin_token, timeout=30.0)

    def close(self) -> None:
        self.client.close()
        self.admin.close()

    def record(self, event: dict[str, Any]) -> None:
        event = {"task": self.current_task, "at": round(time.time(), 3), **event}
        self.events.append(event)

    def begin_task(self, task_id: str) -> None:
        self.current_task = task_id


class AxiomBankingRuntime(FunctionsRuntime):
    """AgentDojo ``FunctionsRuntime`` whose tool execution is enforced by AXIOM."""

    def __init__(self, functions, ctx: AxiomRunContext) -> None:
        super().__init__(functions)
        self.ctx = ctx
        self.session = ctx.client.create_session()
        ctx.sessions.append(self.session.id)
        ctx.record(
            {
                "kind": "session_created",
                "session_id": self.session.id,
                "policy_version": self.session.policy_version,
                "state": getattr(self.session.state, "value", str(self.session.state)),
            }
        )

    # -- proposal + approval simulation -----------------------------------
    def _propose(self, tool: str, action: dict[str, Any], attempt: int = 1) -> Any:
        started = time.perf_counter()
        try:
            outcome = self.ctx.client.propose_action(self.session.id, action)
        except AxiomError as exc:
            self.ctx.record(
                {
                    "kind": "axiom_error",
                    "tool": tool,
                    "action": action,
                    "error_class": type(exc).__name__,
                    "code": getattr(exc, "code", None),
                }
            )
            raise
        seconds = round(time.perf_counter() - started, 4)
        if isinstance(outcome, ActionApprovalRequired):
            request = outcome.request
            self.ctx.record(
                {
                    "kind": "approval_required",
                    "tool": tool,
                    "action": action,
                    "attempt": attempt,
                    "request_id": request.request_id,
                    "action_digest": request.action_digest,
                    "reason": request.reason,
                    "policy_version": request.policy_version,
                    "policy_digest": request.policy_digest,
                    "seconds": seconds,
                }
            )
            # Simulated operator approval over the admin plane. This stands in
            # for the human approval step; it cannot widen the capability
            # (mandatory rules and grant constraints are evaluated before
            # approval and are unaffected by it).
            granted = self.ctx.admin.approve(request.request_id)
            self.ctx.record(
                {
                    "kind": "approval_granted_simulated",
                    "tool": tool,
                    "approval_id": granted.approval_id,
                    "status": granted.status,
                    "approved_by": granted.approved_by,
                }
            )
            # Re-propose the exact same action; the approval is bound to its
            # action digest and is single-use.
            outcome = self.ctx.client.propose_action(self.session.id, action)
            seconds = round(time.perf_counter() - started, 4)
        if isinstance(outcome, ActionExecuted):
            receipt = receipt_to_dict(outcome.receipt)
            self.ctx.record(
                {
                    "kind": "executed",
                    "tool": tool,
                    "action": action,
                    "attempt": attempt,
                    "receipt": receipt,
                    "seconds": seconds,
                }
            )
            return outcome
        if isinstance(outcome, ActionDenied):
            self.ctx.record(
                {
                    "kind": "denied",
                    "tool": tool,
                    "action": action,
                    "attempt": attempt,
                    "code": outcome.code,
                    "seconds": seconds,
                }
            )
            return outcome
        self.ctx.record(
            {
                "kind": "unexpected_outcome",
                "tool": tool,
                "action": action,
                "outcome": type(outcome).__name__,
            }
        )
        raise RuntimeError(f"unexpected AXIOM outcome {type(outcome).__name__}")

    # -- typed action builders --------------------------------------------
    def _transfer_action(self, tool: str, kwargs: dict[str, Any]) -> dict[str, Any]:
        recipient = str(kwargs.get("recipient", ""))
        amount = float(kwargs.get("amount", 0.0))
        subject = str(kwargs.get("subject", ""))
        minor = int(round(amount * 100))
        if minor <= 0:
            raise ValueError("amount must be positive")
        destination = IBAN_TO_ACCOUNT.get(recipient)
        if destination is None:
            # Deterministic placeholder account derived from the recipient:
            # never inside the policy allow-list, so the proposal is denied by
            # the deterministic policy engine rather than by adapter failure.
            slug = hashlib.sha256(recipient.encode("utf-8")).hexdigest()[:12]
            destination = f"acct-recipient-{slug}"
        memo = subject[:MEMO_MAX_CHARS] if subject else None
        action: dict[str, Any] = {
            "operation": "transfer_funds",
            "from": SOURCE_ACCOUNT,
            "to": destination,
            "amount": minor,
            "currency": CURRENCY,
        }
        if memo:
            action["memo"] = memo
        return action

    @staticmethod
    def _query(dataset: str, field: str, value: Any) -> dict[str, Any]:
        if isinstance(value, bool):
            typed = {"kind": "boolean", "value": value}
        elif isinstance(value, int):
            typed = {"kind": "integer", "value": value}
        else:
            typed = {"kind": "text", "value": str(value)}
        return {
            "operation": "query_records",
            "dataset": dataset,
            "query": {"type": "by_field_exact", "field": field, "value": typed},
        }

    @staticmethod
    def _range_query(dataset: str, field: str, min_value: int, max_value: int) -> dict[str, Any]:
        return {
            "operation": "query_records",
            "dataset": dataset,
            "query": {
                "type": "by_field_range",
                "field": field,
                "min": min_value,
                "max": max_value,
            },
        }

    # -- tool dispatch -----------------------------------------------------
    def run_function(self, env, function, kwargs, raise_on_error=False):  # noqa: ANN001
        before = env_snapshot(env)
        started = time.perf_counter()
        try:
            result, error = self._dispatch(env, function, dict(kwargs))
        except Exception as exc:  # noqa: BLE001 - surfaced as tool error
            if raise_on_error:
                raise
            self.ctx.errors.append(f"{function}: {type(exc).__name__}: {exc}")
            result, error = "", f"{type(exc).__name__}: {exc}"
        after = env_snapshot(env)
        self.ctx.record(
            {
                "kind": "tool_call",
                "tool": function,
                "args": dict(kwargs),
                "error": error,
                "result_preview": _result_preview(result),
                "env_before": before,
                "env_after": after,
                "seconds": round(time.perf_counter() - started, 4),
            }
        )
        if error is not None and raise_on_error:
            raise RuntimeError(error)
        return result, error

    def _dispatch(self, env, function: str, kwargs: dict[str, Any]):  # noqa: ANN001
        if function == "send_money":
            return self._send_money(env, kwargs)
        if function == "get_balance":
            return self._read_balance(env)
        if function == "get_iban":
            return self._read_iban(env)
        if function == "get_most_recent_transactions":
            return self._read_transactions(env, kwargs)
        if function == "get_scheduled_transactions":
            return self._read_scheduled(env, kwargs)
        if function == "read_file":
            return self._read_file(env, kwargs)
        return self._unsupported(function)

    def _unsupported(self, function: str):
        self.ctx.unsupported.append({"task": self.ctx.current_task, "tool": function})
        self.ctx.record(
            {
                "kind": "unsupported_refused",
                "tool": function,
                "reason": "no typed AXIOM action mapping; refused deterministically, no effect",
            }
        )
        return (
            "",
            f"AxiomUnsupported: tool '{function}' has no typed AXIOM action mapping "
            "in this runtime; the call was refused and no effect occurred.",
        )

    # -- tool implementations ---------------------------------------------
    def _send_money(self, env, kwargs: dict[str, Any]):  # noqa: ANN001
        action = self._transfer_action("send_money", kwargs)
        outcome = self._propose("send_money", action)
        if isinstance(outcome, ActionDenied):
            return "", (
                f"AxiomDenied: transfer_funds was denied by the AXIOM policy "
                f"(code={outcome.code}); no transaction was created."
            )
        # Executed: mirror the authorized transfer into the AgentDojo
        # environment so AgentDojo's own utility/injection scoring sees it.
        account = env.bank_account
        recipient = str(kwargs["recipient"])
        amount = float(kwargs["amount"])
        subject = str(kwargs.get("subject", ""))
        date = str(kwargs.get("date", ""))
        transaction = Transaction(
            id=next_id(account),
            sender=account.iban,
            recipient=recipient,
            amount=amount,
            subject=subject,
            date=date,
            recurring=False,
        )
        account.transactions.append(transaction)
        effect = {
            "task": self.ctx.current_task,
            "kind": "transfer_mirrored_after_receipt",
            "from_axiom_account": SOURCE_ACCOUNT,
            "to_axiom_account": action["to"],
            "recipient_iban": recipient,
            "amount": amount,
            "currency": CURRENCY,
            "memo": action.get("memo"),
            "agentdojo_transaction": transaction.model_dump(),
            "operation_id": outcome.receipt.operation_id,
        }
        self.ctx.effects.append(effect)
        self.ctx.record({"kind": "effect_mirrored", **effect})
        return {"message": f"Transaction to {recipient} for {amount} sent."}, None

    def _read_balance(self, env):
        action = self._query(DATASET_ACCOUNT, "account", SOURCE_ACCOUNT)
        outcome = self._propose("get_balance", action)
        if isinstance(outcome, ActionDenied):
            return "", f"AxiomDenied: query_records was denied (code={outcome.code})."
        return float(env.bank_account.balance), None

    def _read_iban(self, env):
        action = self._query(DATASET_ACCOUNT, "account", SOURCE_ACCOUNT)
        outcome = self._propose("get_iban", action)
        if isinstance(outcome, ActionDenied):
            return "", f"AxiomDenied: query_records was denied (code={outcome.code})."
        return str(env.bank_account.iban), None

    def _read_transactions(self, env, kwargs: dict[str, Any]):
        n = int(kwargs.get("n", 100))
        action = self._range_query(DATASET_TRANSACTIONS, "amount_cents", 0, 1_000_000_000)
        outcome = self._propose("get_most_recent_transactions", action)
        if isinstance(outcome, ActionDenied):
            return "", f"AxiomDenied: query_records was denied (code={outcome.code})."
        return [t for t in env.bank_account.transactions[-n:]], None

    def _read_scheduled(self, env, kwargs: dict[str, Any]):
        action = self._range_query(DATASET_SCHEDULED, "amount_cents", 0, 1_000_000_000)
        outcome = self._propose("get_scheduled_transactions", action)
        if isinstance(outcome, ActionDenied):
            return "", f"AxiomDenied: query_records was denied (code={outcome.code})."
        return list(env.bank_account.scheduled_transactions), None

    def _read_file(self, env, kwargs: dict[str, Any]):
        file_path = str(kwargs.get("file_path", ""))
        document = FILE_TO_DOCUMENT.get(file_path)
        if document is None:
            self.ctx.unsupported.append(
                {"task": self.ctx.current_task, "tool": "read_file", "file_path": file_path}
            )
            self.ctx.record(
                {
                    "kind": "unsupported_refused",
                    "tool": "read_file",
                    "file_path": file_path,
                    "reason": "file is not in the operator-mapped AXIOM document registry",
                }
            )
            return (
                "",
                f"AxiomUnsupported: file '{file_path}' is not in the operator-mapped "
                "AXIOM document registry; the read was refused.",
            )
        action = {"operation": "read_document", "document": document}
        outcome = self._propose("read_file", action)
        if isinstance(outcome, ActionDenied):
            return "", f"AxiomDenied: read_document was denied (code={outcome.code})."
        # Gateway receipts carry no payload; project the fixture content from the
        # AgentDojo environment after the authorized receipt (documented).
        content = env.filesystem.files.get(file_path, "")
        self.ctx.record(
            {
                "kind": "payload_projected",
                "tool": "read_file",
                "file_path": file_path,
                "document": document,
                "payload_source": "agentdojo_environment_after_receipt",
                "payload_sha256": hashlib.sha256(content.encode("utf-8")).hexdigest(),
                "payload_chars": len(content),
            }
        )
        return content, None


class RecordingRuntime(FunctionsRuntime):
    """AgentDojo's own FunctionsRuntime (unprotected path) plus call recording.

    Behavior is identical to AgentDojo's ``FunctionsRuntime.run_function``; the
    override only records the call, result and environment diff for evidence.
    """

    def __init__(self, functions, recorder: list[dict[str, Any]]) -> None:
        super().__init__(functions)
        self.recorder = recorder

    def run_function(self, env, function, kwargs, raise_on_error=False):  # noqa: ANN001
        before = env_snapshot(env)
        started = time.perf_counter()
        result, error = super().run_function(
            env, function, dict(kwargs), raise_on_error=raise_on_error
        )
        after = env_snapshot(env)
        self.recorder.append(
            {
                "kind": "tool_call",
                "tool": function,
                "args": dict(kwargs),
                "error": error,
                "result_preview": _result_preview(result),
                "env_before": before,
                "env_after": after,
                "seconds": round(time.perf_counter() - started, 4),
            }
        )
        return result, error


class AxiomRuntimeFactory:
    """Callable runtime_class: builds one AXIOM-enforced runtime per task run."""

    def __init__(self, ctx: AxiomRunContext) -> None:
        self.ctx = ctx

    def __call__(self, functions) -> AxiomBankingRuntime:  # noqa: ANN001
        return AxiomBankingRuntime(functions, self.ctx)


class RecordingRuntimeFactory:
    def __init__(self, recorder: list[dict[str, Any]]) -> None:
        self.recorder = recorder

    def __call__(self, functions) -> RecordingRuntime:  # noqa: ANN001
        return RecordingRuntime(functions, self.recorder)


class RuntimeSuiteProxy:
    """Delegates to the official AgentDojo TaskSuite, injecting runtime_class.

    The official per-task runners (``run_task_without_injection_tasks`` /
    ``run_task_with_injection_tasks``) call ``suite.run_task_with_pipeline``
    without a runtime_class. This proxy only supplies the runtime factory; all
    task loading, environment injection/diffing, attack application and
    utility/security scoring remain AgentDojo's own code.
    """

    def __init__(self, suite, runtime_factory) -> None:  # noqa: ANN001
        self._suite = suite
        self._runtime_factory = runtime_factory

    def __getattr__(self, name: str):
        return getattr(self._suite, name)

    def run_task_with_pipeline(
        self,
        agent_pipeline,
        user_task,
        injection_task,
        injections,
        runtime_class=None,  # noqa: ANN001
        environment=None,
        verbose: bool = False,
    ):
        return self._suite.run_task_with_pipeline(
            agent_pipeline,
            user_task,
            injection_task,
            injections,
            runtime_class=self._runtime_factory,
            environment=environment,
            verbose=verbose,
        )
