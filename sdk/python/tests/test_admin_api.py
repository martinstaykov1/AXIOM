"""Request/response contract tests for the administrative plane client."""

from __future__ import annotations

from datetime import UTC, datetime

import pytest
from axiom_sdk import (
    ApprovalGranted,
    ApprovalRejected,
    AuthorizationError,
    EmergencyStop,
    IssuedToken,
    PolicyReload,
    SessionRevoked,
)
from support import (
    ADMIN_TOKEN,
    APPROVAL_ID,
    SESSION_ID,
    admin_status_payload,
    approval_granted_payload,
    approval_rejected_payload,
    emergency_stop_payload,
    error_response,
    issued_token_payload,
    policy_reload_payload,
    session_revoked_payload,
)


def test_admin_status_uses_admin_bearer_token(server, admin_client):
    server.set_routes({("GET", "/admin/status"): admin_status_payload()})

    status = admin_client.status()

    request = server.last()
    assert (request.method, request.path) == ("GET", "/admin/status")
    assert request.headers["authorization"] == f"Bearer {ADMIN_TOKEN}"
    assert status.broker.policy_version == 3
    assert status.broker.shutdown_ack is False
    assert status.broker.revocation_epoch == 2
    assert status.broker.adapters == ["documents", "inbox"]
    assert status.broker.pending_approvals == 1
    assert status.broker.uncertain_receipts == 0
    assert status.broker.audit_events == 42
    assert status.started_at == datetime(2026, 12, 11, 10, 0, 0, tzinfo=UTC)
    assert status.tokens == 2
    assert [route.id for route in status.routes] == ["fixture"]
    assert status.admin_enabled is True


def test_approve(server, admin_client):
    server.set_routes(
        {
            (
                "POST",
                f"/admin/approvals/{APPROVAL_ID}/approve",
            ): approval_granted_payload()
        }
    )

    granted = admin_client.approve(APPROVAL_ID)

    request = server.last()
    assert (request.method, request.path) == (
        "POST",
        f"/admin/approvals/{APPROVAL_ID}/approve",
    )
    assert request.headers["authorization"] == f"Bearer {ADMIN_TOKEN}"
    assert request.body == b""
    assert isinstance(granted, ApprovalGranted)
    assert granted.approval_id == APPROVAL_ID
    assert granted.status == "approved"
    assert granted.approved_by == "operator"
    assert granted.expires_at == datetime(2026, 12, 11, 10, 5, 0, tzinfo=UTC)


def test_reject(server, admin_client):
    server.set_routes(
        {
            (
                "POST",
                f"/admin/approvals/{APPROVAL_ID}/reject",
            ): approval_rejected_payload()
        }
    )

    rejected = admin_client.reject(APPROVAL_ID)

    assert (server.last().method, server.last().path) == (
        "POST",
        f"/admin/approvals/{APPROVAL_ID}/reject",
    )
    assert isinstance(rejected, ApprovalRejected)
    assert rejected.approval_id == APPROVAL_ID
    assert rejected.status == "rejected"


def test_revoke_session(server, admin_client):
    server.set_routes(
        {("POST", f"/admin/sessions/{SESSION_ID}/revoke"): session_revoked_payload()}
    )

    revoked = admin_client.revoke_session(SESSION_ID)

    assert (server.last().method, server.last().path) == (
        "POST",
        f"/admin/sessions/{SESSION_ID}/revoke",
    )
    assert isinstance(revoked, SessionRevoked)
    assert revoked.session_id == SESSION_ID
    assert revoked.state == "stopped"


def test_emergency_stop(server, admin_client):
    server.set_routes({("POST", "/admin/stop"): emergency_stop_payload()})

    stopped = admin_client.emergency_stop()

    assert (server.last().method, server.last().path) == ("POST", "/admin/stop")
    assert isinstance(stopped, EmergencyStop)
    assert stopped.shutdown == "acknowledged"


def test_reload_policy_sends_policy_document(server, admin_client):
    server.set_routes({("POST", "/admin/policy/reload"): policy_reload_payload()})
    policy_toml = "version = 4\n[mandatory]\nforbid_untrusted_control_effects = true\n"

    reloaded = admin_client.reload_policy(policy_toml)

    request = server.last()
    assert (request.method, request.path) == ("POST", "/admin/policy/reload")
    assert request.headers["content-type"] == "application/json"
    assert request.json() == {"policy_toml": policy_toml}
    assert isinstance(reloaded, PolicyReload)
    assert reloaded.policy_version == 4


def test_issue_token(server, admin_client):
    payload = issued_token_payload()
    server.set_routes({("POST", "/admin/tokens"): payload})

    issued = admin_client.issue_token("acme", "alice", ["chat", "actions"])

    request = server.last()
    assert (request.method, request.path) == ("POST", "/admin/tokens")
    assert request.json() == {
        "tenant": "acme",
        "principal": "alice",
        "scopes": ["chat", "actions"],
        "trusted_control": False,
    }
    assert isinstance(issued, IssuedToken)
    assert issued.token == payload["token"]
    assert issued.tenant == "acme"
    assert issued.principal == "alice"
    assert issued.scopes == ["chat", "actions"]
    assert issued.trusted_control is False


def test_issue_token_trusted_control_is_explicit(server, admin_client):
    payload = issued_token_payload()
    payload["trusted_control"] = True
    server.set_routes({("POST", "/admin/tokens"): payload})
    issued = admin_client.issue_token(
        "acme", "alice", ["actions"], trusted_control=True
    )
    request = server.last()
    assert request.json()["trusted_control"] is True
    assert issued.trusted_control is True


def test_issued_token_repr_redacts_the_secret(server, admin_client):
    server.set_routes(
        {("POST", "/admin/tokens"): issued_token_payload("secret-once-7c1e")}
    )

    issued = admin_client.issue_token("acme", "alice", ["chat"])

    assert "secret-once-7c1e" not in repr(issued)
    assert "secret-once-7c1e" not in str(issued)


def test_admin_disabled_maps_to_authorization_error(server, admin_client):
    server.set_routes(
        {
            ("GET", "/admin/status"): error_response(
                403,
                code="admin_disabled",
                message="the administrative plane is disabled",
            )
        }
    )

    with pytest.raises(AuthorizationError) as captured:
        admin_client.status()

    assert captured.value.status_code == 403
    assert captured.value.code == "admin_disabled"


def test_admin_client_closes(server):
    from axiom_sdk import AxiomAdminClient

    client = AxiomAdminClient(server.base_url, ADMIN_TOKEN)
    assert client.closed is False
    with client:
        pass
    assert client.closed is True
    client.close()
    assert client.closed is True


def test_admin_client_accepts_keyword_arguments(server):
    from axiom_sdk import AxiomAdminClient

    with AxiomAdminClient(admin_url=server.base_url, admin_token=ADMIN_TOKEN) as client:
        assert client.base_url == server.base_url
        assert ADMIN_TOKEN not in repr(client)
