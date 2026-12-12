"""Typed request and response models for the AXIOM HTTP API.

The models mirror the wire format of ``crates/axiom-gateway`` exactly:

* actions are a closed, tagged vocabulary (``operation`` discriminator);
* receipts are the public view (authority records are never returned);
* timestamps are whole-second UTC RFC 3339 strings parsed to aware
  :class:`datetime.datetime` objects.

Parsing is strict: a missing or malformed field raises
:class:`axiom_sdk.errors.AxiomError` with ``code="invalid_response"`` instead of
leaking an ``AttributeError`` or ``TypeError`` to the caller.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from datetime import UTC, datetime
from enum import StrEnum
from typing import (
    Any,
    Literal,
    NotRequired,
    TypeAlias,
    TypedDict,
    TypeVar,
)

from .errors import invalid_response

# ---------------------------------------------------------------------------
# Request models
# ---------------------------------------------------------------------------


class ChatRole(StrEnum):
    """Roles accepted by ``POST /v1/chat/completions``.

    The gateway deliberately rejects ``tool``/``function`` roles and any other
    value; the SDK exposes only the supported subset.
    """

    SYSTEM = "system"
    USER = "user"
    ASSISTANT = "assistant"


@dataclass(frozen=True)
class ChatMessage:
    """One chat message, serialized as ``{"role", "content"}``."""

    role: ChatRole
    content: str

    def to_json(self) -> dict[str, str]:
        """Wire representation (role coerced from its enum value)."""
        return {"role": ChatRole(self.role).value, "content": self.content}


# --- Closed action request vocabulary --------------------------------------
#
# These TypedDicts document the exact action bodies the gateway accepts. A
# plain ``dict`` literal is the natural way to use them; the gateway remains
# the authority that validates and enforces actions.


class TextQueryValue(TypedDict):
    """Text value in a structured record query."""

    kind: Literal["text"]
    value: str


class IntegerQueryValue(TypedDict):
    """Integer value in a structured record query."""

    kind: Literal["integer"]
    value: int


class BooleanQueryValue(TypedDict):
    """Boolean value in a structured record query."""

    kind: Literal["boolean"]
    value: bool


QueryValue: TypeAlias = TextQueryValue | IntegerQueryValue | BooleanQueryValue


class ByKeyQuery(TypedDict):
    """Exact match by primary key."""

    type: Literal["by_key"]
    key: str
    value: QueryValue


class ByFieldExactQuery(TypedDict):
    """Exact match on one field."""

    type: Literal["by_field_exact"]
    field: str
    value: QueryValue


class ByFieldRangeQuery(TypedDict):
    """Inclusive numeric range match on one field."""

    type: Literal["by_field_range"]
    field: str
    min: int
    max: int


StructuredQuery: TypeAlias = ByKeyQuery | ByFieldExactQuery | ByFieldRangeQuery


class ReadDocumentAction(TypedDict):
    """Read an authorized document."""

    operation: Literal["read_document"]
    document: str


class WriteArtifactAction(TypedDict):
    """Write an authorized workspace artifact."""

    operation: Literal["write_artifact"]
    artifact: str
    content: str


class QueryRecordsAction(TypedDict):
    """Query a structured synthetic dataset."""

    operation: Literal["query_records"]
    dataset: str
    query: StructuredQuery


class SendMessageAction(TypedDict):
    """Send a message to a simulated inbox."""

    operation: Literal["send_message"]
    inbox: str
    recipient: str
    body: str


# ``from`` is a Python keyword, so the transfer shape uses the functional
# TypedDict form. Field names match the wire format.
TransferFundsAction = TypedDict(
    "TransferFundsAction",
    {
        "operation": Literal["transfer_funds"],
        "from": str,
        "to": str,
        "amount": int,
        "currency": str,
        "memo": NotRequired[str],
    },
)

ActionModel: TypeAlias = (
    ReadDocumentAction
    | WriteArtifactAction
    | QueryRecordsAction
    | SendMessageAction
    | TransferFundsAction
)


# ---------------------------------------------------------------------------
# Parsing helpers
# ---------------------------------------------------------------------------

_EnumT = TypeVar("_EnumT", bound=StrEnum)


def _malformed(field_name: str) -> Exception:
    return invalid_response(f"response field {field_name!r} is missing or malformed")


def _mapping(value: Any, field_name: str) -> Mapping[str, Any]:
    if not isinstance(value, Mapping):
        raise _malformed(field_name)
    return value


def _string(value: Any, field_name: str) -> str:
    if not isinstance(value, str):
        raise _malformed(field_name)
    return value


def _optional_string(value: Any, field_name: str) -> str | None:
    if value is None:
        return None
    return _string(value, field_name)


def _integer(value: Any, field_name: str) -> int:
    # bool is an int subclass; JSON true/false is never a valid integer.
    if isinstance(value, bool) or not isinstance(value, int):
        raise _malformed(field_name)
    return value


def _boolean(value: Any, field_name: str) -> bool:
    if not isinstance(value, bool):
        raise _malformed(field_name)
    return value


def _sequence(value: Any, field_name: str) -> list[Any]:
    if not isinstance(value, list):
        raise _malformed(field_name)
    return value


def _timestamp(value: Any, field_name: str) -> datetime:
    text = _string(value, field_name)
    try:
        parsed = datetime.fromisoformat(text)
    except ValueError:
        raise _malformed(field_name) from None
    if parsed.tzinfo is None:
        raise _malformed(field_name)
    return parsed.astimezone(UTC)


def _optional_timestamp(value: Any, field_name: str) -> datetime | None:
    if value is None:
        return None
    return _timestamp(value, field_name)


def _enum_value(enum_type: type[_EnumT], value: Any, field_name: str) -> _EnumT:
    try:
        return enum_type(_string(value, field_name))
    except ValueError:
        raise _malformed(field_name) from None


# ---------------------------------------------------------------------------
# Public API response models
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class HealthStatus:
    """Response of ``GET /healthz``."""

    status: str
    service: str

    @classmethod
    def from_json(cls, payload: Any) -> HealthStatus:
        data = _mapping(payload, "health")
        return cls(
            status=_string(data.get("status"), "status"),
            service=_string(data.get("service"), "service"),
        )


@dataclass(frozen=True)
class ModelRoute:
    """One operator-configured model route."""

    id: str
    destination: str

    @classmethod
    def from_json(cls, payload: Any, index: int = 0) -> ModelRoute:
        data = _mapping(payload, f"data[{index}]")
        return cls(
            id=_string(data.get("id"), f"data[{index}].id"),
            destination=_string(data.get("destination"), f"data[{index}].destination"),
        )


def models_from_json(payload: Any) -> list[ModelRoute]:
    """Parse the ``GET /v1/models`` response."""
    data = _mapping(payload, "models")
    entries = _sequence(data.get("data"), "data")
    return [ModelRoute.from_json(entry, index) for index, entry in enumerate(entries)]


@dataclass(frozen=True)
class Usage:
    """Tokenizer usage reported by a model adapter."""

    prompt_tokens: int
    completion_tokens: int
    total_tokens: int

    @classmethod
    def from_json(cls, payload: Any) -> Usage:
        data = _mapping(payload, "usage")
        return cls(
            prompt_tokens=_integer(data.get("prompt_tokens"), "usage.prompt_tokens"),
            completion_tokens=_integer(
                data.get("completion_tokens"), "usage.completion_tokens"
            ),
            total_tokens=_integer(data.get("total_tokens"), "usage.total_tokens"),
        )


@dataclass(frozen=True)
class ChatCompletion:
    """Response of ``POST /v1/chat/completions`` (guarded, non-streaming)."""

    id: str
    object: str
    created: int
    model: str
    content: str
    finish_reason: str
    usage: Usage

    @classmethod
    def from_json(cls, payload: Any) -> ChatCompletion:
        data = _mapping(payload, "chat completion")
        choices = _sequence(data.get("choices"), "choices")
        if not choices:
            raise _malformed("choices")
        choice = _mapping(choices[0], "choices[0]")
        message = _mapping(choice.get("message"), "choices[0].message")
        return cls(
            id=_string(data.get("id"), "id"),
            object=_string(data.get("object"), "object"),
            created=_integer(data.get("created"), "created"),
            model=_string(data.get("model"), "model"),
            content=_string(message.get("content"), "choices[0].message.content"),
            finish_reason=_string(
                choice.get("finish_reason"), "choices[0].finish_reason"
            ),
            usage=Usage.from_json(data.get("usage")),
        )


class SessionState(StrEnum):
    """Lifecycle state of an AXIOM session."""

    ACTIVE = "active"
    CLOSED = "closed"
    STOPPED = "stopped"


@dataclass(frozen=True)
class Session:
    """Response of session creation/lookup; carries no authority record."""

    id: str
    tenant: str
    principal: str
    state: SessionState
    policy_version: int
    created_at: datetime

    @classmethod
    def from_json(cls, payload: Any) -> Session:
        data = _mapping(payload, "session")
        return cls(
            id=_string(data.get("id"), "id"),
            tenant=_string(data.get("tenant"), "tenant"),
            principal=_string(data.get("principal"), "principal"),
            state=_enum_value(SessionState, data.get("state"), "state"),
            policy_version=_integer(data.get("policy_version"), "policy_version"),
            created_at=_timestamp(data.get("created_at"), "created_at"),
        )


class ReceiptStatus(StrEnum):
    """Terminal or in-progress status of an attempted effect."""

    SUCCEEDED = "succeeded"
    FAILED = "failed"
    UNCERTAIN = "uncertain"
    REJECTED = "rejected"


@dataclass(frozen=True)
class Receipt:
    """Public execution receipt; authority records are omitted by the gateway."""

    operation_id: str
    status: ReceiptStatus
    adapter: str
    action_digest: str
    outcome_digest: str | None
    decided_at: datetime
    committed_at: datetime
    completed_at: datetime | None

    @classmethod
    def from_json(cls, payload: Any) -> Receipt:
        data = _mapping(payload, "receipt")
        return cls(
            operation_id=_string(data.get("operation_id"), "operation_id"),
            status=_enum_value(ReceiptStatus, data.get("status"), "status"),
            adapter=_string(data.get("adapter"), "adapter"),
            action_digest=_string(data.get("action_digest"), "action_digest"),
            outcome_digest=_optional_string(
                data.get("outcome_digest"), "outcome_digest"
            ),
            decided_at=_timestamp(data.get("decided_at"), "decided_at"),
            committed_at=_timestamp(data.get("committed_at"), "committed_at"),
            completed_at=_optional_timestamp(data.get("completed_at"), "completed_at"),
        )


@dataclass(frozen=True)
class ApprovalRequest:
    """Pending approval challenge returned by ``propose_action``.

    The SDK holds no approval authority: an operator resolves the request
    through the separate administrative plane.
    """

    request_id: str
    action_digest: str
    policy_version: int
    policy_digest: str
    expires_at: datetime
    reason: str

    @classmethod
    def from_json(cls, payload: Any) -> ApprovalRequest:
        data = _mapping(payload, "approval request")
        return cls(
            request_id=_string(data.get("request_id"), "request_id"),
            action_digest=_string(data.get("action_digest"), "action_digest"),
            policy_version=_integer(data.get("policy_version"), "policy_version"),
            policy_digest=_string(data.get("policy_digest"), "policy_digest"),
            expires_at=_timestamp(data.get("expires_at"), "expires_at"),
            reason=_string(data.get("reason"), "reason"),
        )


@dataclass(frozen=True)
class ActionExecuted:
    """The effect committed and executed (or is explicitly uncertain)."""

    receipt: Receipt


@dataclass(frozen=True)
class ActionDenied:
    """The action was denied; no effect occurred."""

    code: str


@dataclass(frozen=True)
class ActionApprovalRequired:
    """A human approval is required before any effect may occur."""

    request: ApprovalRequest


ActionOutcome: TypeAlias = ActionExecuted | ActionDenied | ActionApprovalRequired


def action_outcome_from_json(payload: Any) -> ActionOutcome:
    """Parse the tagged ``POST /v1/sessions/{id}/actions`` response."""
    data = _mapping(payload, "action response")
    outcome = data.get("outcome")
    if outcome == "executed":
        return ActionExecuted(receipt=Receipt.from_json(data.get("receipt")))
    if outcome == "denied":
        return ActionDenied(code=_string(data.get("code"), "code"))
    if outcome == "approval_required":
        return ActionApprovalRequired(
            request=ApprovalRequest.from_json(data.get("request"))
        )
    raise _malformed("outcome")


@dataclass(frozen=True)
class DataLabel:
    """Information-flow label attached to an audit event (no payload)."""

    confidentiality: str
    integrity: str
    compartments: list[str]

    @classmethod
    def from_json(cls, payload: Any) -> DataLabel:
        data = _mapping(payload, "labels")
        compartments = _sequence(data.get("compartments"), "labels.compartments")
        return cls(
            confidentiality=_string(
                data.get("confidentiality"), "labels.confidentiality"
            ),
            integrity=_string(data.get("integrity"), "labels.integrity"),
            compartments=[
                _string(entry, "labels.compartments[]") for entry in compartments
            ],
        )


@dataclass(frozen=True)
class AuditEvent:
    """One append-only, hash-chained audit event."""

    seq: int
    at: datetime
    kind: str
    session: str | None
    decision_code: str | None
    action_digest: str | None
    operation_id: str | None
    labels: DataLabel | None
    detail: str
    prev_hash: str
    hash: str

    @classmethod
    def from_json(cls, payload: Any, index: int = 0) -> AuditEvent:
        prefix = f"events[{index}]"
        data = _mapping(payload, prefix)
        raw_labels = data.get("labels")
        return cls(
            seq=_integer(data.get("seq"), f"{prefix}.seq"),
            at=_timestamp(data.get("at"), f"{prefix}.at"),
            kind=_string(data.get("kind"), f"{prefix}.kind"),
            session=_optional_string(data.get("session"), f"{prefix}.session"),
            decision_code=_optional_string(
                data.get("decision_code"), f"{prefix}.decision_code"
            ),
            action_digest=_optional_string(
                data.get("action_digest"), f"{prefix}.action_digest"
            ),
            operation_id=_optional_string(
                data.get("operation_id"), f"{prefix}.operation_id"
            ),
            labels=None if raw_labels is None else DataLabel.from_json(raw_labels),
            detail=_string(data.get("detail"), f"{prefix}.detail"),
            prev_hash=_string(data.get("prev_hash"), f"{prefix}.prev_hash"),
            hash=_string(data.get("hash"), f"{prefix}.hash"),
        )


@dataclass(frozen=True)
class AuditPage:
    """One page of tenant-scoped audit events."""

    tenant: str
    after_seq: int
    events: list[AuditEvent]

    @classmethod
    def from_json(cls, payload: Any) -> AuditPage:
        data = _mapping(payload, "audit")
        entries = _sequence(data.get("events"), "events")
        return cls(
            tenant=_string(data.get("tenant"), "tenant"),
            after_seq=_integer(data.get("after_seq"), "after_seq"),
            events=[
                AuditEvent.from_json(entry, index)
                for index, entry in enumerate(entries)
            ],
        )


# ---------------------------------------------------------------------------
# Administrative plane response models
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class BrokerStatus:
    """Broker health counters exposed on the administrative plane."""

    policy_version: int
    policy_digest: str
    shutdown_ack: bool
    revocation_epoch: int
    adapters: list[str]
    sessions: int
    active_sessions: int
    pending_approvals: int
    uncertain_receipts: int
    audit_events: int

    @classmethod
    def from_json(cls, payload: Any) -> BrokerStatus:
        data = _mapping(payload, "broker")
        adapters = _sequence(data.get("adapters"), "broker.adapters")
        return cls(
            policy_version=_integer(
                data.get("policy_version"), "broker.policy_version"
            ),
            policy_digest=_string(data.get("policy_digest"), "broker.policy_digest"),
            shutdown_ack=_boolean(data.get("shutdown_ack"), "broker.shutdown_ack"),
            revocation_epoch=_integer(
                data.get("revocation_epoch"), "broker.revocation_epoch"
            ),
            adapters=[_string(entry, "broker.adapters[]") for entry in adapters],
            sessions=_integer(data.get("sessions"), "broker.sessions"),
            active_sessions=_integer(
                data.get("active_sessions"), "broker.active_sessions"
            ),
            pending_approvals=_integer(
                data.get("pending_approvals"), "broker.pending_approvals"
            ),
            uncertain_receipts=_integer(
                data.get("uncertain_receipts"), "broker.uncertain_receipts"
            ),
            audit_events=_integer(data.get("audit_events"), "broker.audit_events"),
        )


@dataclass(frozen=True)
class AdminStatus:
    """Response of ``GET /admin/status``."""

    broker: BrokerStatus
    started_at: datetime
    tokens: int
    routes: list[ModelRoute]
    admin_enabled: bool

    @classmethod
    def from_json(cls, payload: Any) -> AdminStatus:
        data = _mapping(payload, "admin status")
        gateway = _mapping(data.get("gateway"), "gateway")
        routes = _sequence(gateway.get("routes"), "gateway.routes")
        return cls(
            broker=BrokerStatus.from_json(data.get("broker")),
            started_at=_timestamp(gateway.get("started_at"), "gateway.started_at"),
            tokens=_integer(gateway.get("tokens"), "gateway.tokens"),
            routes=[
                ModelRoute.from_json(route, index) for index, route in enumerate(routes)
            ],
            admin_enabled=_boolean(
                gateway.get("admin_enabled"), "gateway.admin_enabled"
            ),
        )


@dataclass(frozen=True)
class ApprovalGranted:
    """Response of ``POST /admin/approvals/{id}/approve``."""

    approval_id: str
    status: str
    expires_at: datetime
    approved_by: str

    @classmethod
    def from_json(cls, payload: Any) -> ApprovalGranted:
        data = _mapping(payload, "approval")
        return cls(
            approval_id=_string(data.get("approval_id"), "approval_id"),
            status=_string(data.get("status"), "status"),
            expires_at=_timestamp(data.get("expires_at"), "expires_at"),
            approved_by=_string(data.get("approved_by"), "approved_by"),
        )


@dataclass(frozen=True)
class ApprovalRejected:
    """Response of ``POST /admin/approvals/{id}/reject``."""

    approval_id: str
    status: str

    @classmethod
    def from_json(cls, payload: Any) -> ApprovalRejected:
        data = _mapping(payload, "approval")
        return cls(
            approval_id=_string(data.get("approval_id"), "approval_id"),
            status=_string(data.get("status"), "status"),
        )


@dataclass(frozen=True)
class SessionRevoked:
    """Response of ``POST /admin/sessions/{id}/revoke``."""

    session_id: str
    state: str

    @classmethod
    def from_json(cls, payload: Any) -> SessionRevoked:
        data = _mapping(payload, "session")
        return cls(
            session_id=_string(data.get("session_id"), "session_id"),
            state=_string(data.get("state"), "state"),
        )


@dataclass(frozen=True)
class EmergencyStop:
    """Response of ``POST /admin/stop``."""

    shutdown: str

    @classmethod
    def from_json(cls, payload: Any) -> EmergencyStop:
        data = _mapping(payload, "stop")
        return cls(shutdown=_string(data.get("shutdown"), "shutdown"))


@dataclass(frozen=True)
class PolicyReload:
    """Response of ``POST /admin/policy/reload``."""

    policy_version: int

    @classmethod
    def from_json(cls, payload: Any) -> PolicyReload:
        data = _mapping(payload, "policy reload")
        return cls(
            policy_version=_integer(data.get("policy_version"), "policy_version")
        )


@dataclass(frozen=True)
class IssuedToken:
    """Response of ``POST /admin/tokens``.

    The raw token is shown exactly once by the gateway. ``repr`` excludes it so
    an accidental log line cannot leak the credential; access it explicitly via
    the ``token`` attribute when provisioning a client.
    """

    token: str = field(repr=False)
    tenant: str
    principal: str
    scopes: list[str]
    trusted_control: bool = False

    @classmethod
    def from_json(cls, payload: Any) -> IssuedToken:
        data = _mapping(payload, "token")
        scopes = _sequence(data.get("scopes"), "scopes")
        trusted = data.get("trusted_control", False)
        if not isinstance(trusted, bool):
            raise AxiomError(
                "token.trusted_control must be a boolean",
                code="invalid_response",
            )
        return cls(
            token=_string(data.get("token"), "token"),
            tenant=_string(data.get("tenant"), "tenant"),
            principal=_string(data.get("principal"), "principal"),
            scopes=[_string(entry, "scopes[]") for entry in scopes],
            trusted_control=trusted,
        )


__all__ = [
    "ActionApprovalRequired",
    "ActionDenied",
    "ActionExecuted",
    "ActionModel",
    "ActionOutcome",
    "AdminStatus",
    "ApprovalGranted",
    "ApprovalRejected",
    "ApprovalRequest",
    "AuditEvent",
    "AuditPage",
    "BrokerStatus",
    "ChatCompletion",
    "ChatMessage",
    "ChatRole",
    "DataLabel",
    "EmergencyStop",
    "HealthStatus",
    "IssuedToken",
    "ModelRoute",
    "PolicyReload",
    "Receipt",
    "ReceiptStatus",
    "Session",
    "SessionRevoked",
    "SessionState",
    "Usage",
]
