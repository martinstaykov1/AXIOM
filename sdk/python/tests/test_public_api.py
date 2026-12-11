"""Request/response contract tests for the public AXIOM API client."""

from __future__ import annotations

from datetime import UTC, datetime

import pytest
from axiom_sdk import (
    ActionApprovalRequired,
    ActionDenied,
    ActionExecuted,
    AxiomError,
    ChatMessage,
    ChatRole,
    ReceiptStatus,
    SessionState,
)
from support import (
    ACTION_DIGEST,
    API_TOKEN,
    APPROVAL_ID,
    CHAT_ID,
    COMMITTED_AT,
    COMPLETED_AT,
    CREATED_AT,
    DECIDED_AT,
    EXPIRES_AT,
    OPERATION_ID,
    OUTCOME_DIGEST,
    POLICY_DIGEST,
    SESSION_ID,
    action_denied_payload,
    action_executed_payload,
    approval_required_payload,
    audit_payload,
    chat_completion_payload,
    json_response,
    model_list_payload,
    receipt_payload,
    session_payload,
)


def _utc(text: str) -> datetime:
    parsed = datetime.fromisoformat(text)
    assert parsed.tzinfo is not None
    return parsed.astimezone(UTC)


def test_health_sends_bearer_token(server, client):
    server.set_routes(
        {("GET", "/healthz"): {"status": "ok", "service": "axiom-gateway"}}
    )

    health = client.health()

    assert health.status == "ok"
    assert health.service == "axiom-gateway"
    request = server.last()
    assert (request.method, request.path) == ("GET", "/healthz")
    assert request.headers["authorization"] == f"Bearer {API_TOKEN}"
    assert request.headers["accept"] == "application/json"


def test_models_parses_route_list(server, client):
    server.set_routes({("GET", "/v1/models"): model_list_payload()})

    routes = client.models()

    assert [route.id for route in routes] == ["fixture", "remote-model"]
    assert [route.destination for route in routes] == ["fixture", "remote"]
    assert (server.last().method, server.last().path) == ("GET", "/v1/models")


def test_chat_sends_typed_request_and_parses_completion(server, client):
    server.set_routes({("POST", "/v1/chat/completions"): chat_completion_payload()})

    completion = client.chat(
        "fixture",
        [
            ChatMessage(ChatRole.SYSTEM, "be terse"),
            ChatMessage(role=ChatRole.USER, content="hello"),
        ],
    )

    request = server.last()
    assert (request.method, request.path) == ("POST", "/v1/chat/completions")
    assert request.headers["content-type"] == "application/json"
    assert request.headers["authorization"] == f"Bearer {API_TOKEN}"
    assert request.json() == {
        "model": "fixture",
        "messages": [
            {"role": "system", "content": "be terse"},
            {"role": "user", "content": "hello"},
        ],
    }
    assert completion.id == CHAT_ID
    assert completion.object == "chat.completion"
    assert completion.model == "fixture"
    assert completion.content == "hello from the fixture model"
    assert completion.finish_reason == "stop"
    assert completion.created == 1765447200
    assert completion.usage.prompt_tokens == 5
    assert completion.usage.completion_tokens == 2
    assert completion.usage.total_tokens == 7


def test_chat_forwards_only_provided_optional_fields(server, client):
    server.set_routes({("POST", "/v1/chat/completions"): chat_completion_payload()})

    client.chat(
        "fixture", [ChatMessage(ChatRole.USER, "hi")], max_tokens=64, temperature=0.25
    )

    body = server.last().json()
    assert body == {
        "model": "fixture",
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 64,
        "temperature": 0.25,
    }


def test_session_creation_and_lookup(server, client):
    server.set_routes(
        {
            ("POST", "/v1/sessions"): session_payload(),
            ("GET", f"/v1/sessions/{SESSION_ID}"): session_payload(),
        }
    )

    session = client.create_session()
    assert session.id == SESSION_ID
    assert session.tenant == "acme"
    assert session.principal == "alice"
    assert session.state is SessionState.ACTIVE
    assert session.policy_version == 3
    assert session.created_at == _utc(CREATED_AT)
    assert (server.last().method, server.last().path) == ("POST", "/v1/sessions")

    fetched = client.get_session(SESSION_ID)
    assert fetched.id == SESSION_ID
    assert (server.last().method, server.last().path) == (
        "GET",
        f"/v1/sessions/{SESSION_ID}",
    )


def test_propose_action_executed_returns_typed_receipt(server, client):
    route = ("POST", f"/v1/sessions/{SESSION_ID}/actions")
    server.set_routes({route: action_executed_payload()})
    action = {"operation": "read_document", "document": "doc:quarterly-report"}

    outcome = client.propose_action(SESSION_ID, action)

    request = server.last()
    assert (request.method, request.path) == route
    assert request.headers["content-type"] == "application/json"
    assert request.headers["authorization"] == f"Bearer {API_TOKEN}"
    assert request.json() == action
    assert isinstance(outcome, ActionExecuted)
    receipt = outcome.receipt
    assert receipt.operation_id == OPERATION_ID
    assert receipt.status is ReceiptStatus.SUCCEEDED
    assert receipt.adapter == "documents"
    assert receipt.action_digest == ACTION_DIGEST
    assert receipt.outcome_digest == OUTCOME_DIGEST
    assert receipt.decided_at == _utc(DECIDED_AT)
    assert receipt.committed_at == _utc(COMMITTED_AT)
    assert receipt.completed_at == _utc(COMPLETED_AT)


def test_propose_action_denied_returns_typed_outcome(server, client):
    server.set_routes(
        {
            ("POST", f"/v1/sessions/{SESSION_ID}/actions"): action_denied_payload(
                "capability_missing"
            )
        }
    )

    outcome = client.propose_action(
        SESSION_ID,
        {
            "operation": "send_message",
            "inbox": "inbox:team",
            "recipient": "bob",
            "body": "hello",
        },
    )

    assert isinstance(outcome, ActionDenied)
    assert outcome.code == "capability_missing"


def test_propose_action_approval_required_returns_typed_request(server, client):
    server.set_routes(
        {("POST", f"/v1/sessions/{SESSION_ID}/actions"): approval_required_payload()}
    )

    outcome = client.propose_action(
        SESSION_ID, {"operation": "read_document", "document": "doc:quarterly-report"}
    )

    assert isinstance(outcome, ActionApprovalRequired)
    request = outcome.request
    assert request.request_id == APPROVAL_ID
    assert request.action_digest == ACTION_DIGEST
    assert request.policy_version == 3
    assert request.policy_digest == POLICY_DIGEST
    assert request.expires_at == _utc(EXPIRES_AT)
    assert request.reason == "mandatory_operation"


def test_get_action_returns_receipt(server, client):
    server.set_routes(
        {("GET", f"/v1/actions/{OPERATION_ID}"): receipt_payload("uncertain")}
    )

    receipt = client.get_action(OPERATION_ID)

    assert receipt.operation_id == OPERATION_ID
    assert receipt.status is ReceiptStatus.UNCERTAIN
    assert receipt.outcome_digest is None
    assert receipt.completed_at is None
    assert (server.last().method, server.last().path) == (
        "GET",
        f"/v1/actions/{OPERATION_ID}",
    )


def test_audit_sends_pagination_parameters(server, client):
    server.set_routes({("GET", "/v1/audit"): audit_payload()})

    page = client.audit(after_seq=5, limit=2)

    request = server.last()
    assert (request.method, request.path) == ("GET", "/v1/audit")
    assert request.query == {"after_seq": ["5"], "limit": ["2"]}
    assert page.tenant == "acme"
    assert page.after_seq == 5
    assert [event.seq for event in page.events] == [5, 6]
    first, second = page.events
    assert first.at == _utc(DECIDED_AT)
    assert first.kind == "model_call"
    assert first.session is None
    assert first.labels is None
    assert second.decision_code == "capability_missing"
    assert second.labels is not None
    assert second.labels.confidentiality == "internal"
    assert second.labels.integrity == "untrusted"
    assert second.labels.compartments == ["hr"]


def test_audit_uses_documented_defaults(server, client):
    server.set_routes({("GET", "/v1/audit"): audit_payload()})

    client.audit()

    assert server.last().query == {"after_seq": ["0"], "limit": ["100"]}


def test_propose_action_rejects_non_mapping_without_network(server, client):
    with pytest.raises(AxiomError) as captured:
        client.propose_action(SESSION_ID, "read_document")  # type: ignore[arg-type]

    assert captured.value.code == "invalid_argument"
    assert server.requests == []


def test_path_identifiers_are_percent_encoded(server, client):
    server.respond = lambda request: json_response(session_payload())

    client.get_session("../../admin/status")

    request = server.last()
    assert request.path.startswith("/v1/sessions/")
    assert "/admin/status" not in request.path
    assert "%2F" in request.path
