"""Security-behaviour tests: secret handling, configuration, lifecycle."""

from __future__ import annotations

import httpx
import pytest
from axiom_sdk import (
    AuthenticationError,
    AxiomAdminClient,
    AxiomClient,
    AxiomError,
    AxiomTransportError,
)
from support import (
    ADMIN_TOKEN,
    API_TOKEN,
    admin_status_payload,
    error_response,
    json_response,
)

SECRET = "super-secret-token-do-not-leak-42"


def test_client_repr_does_not_expose_token(server):
    with AxiomClient(server.base_url, SECRET) as client:
        assert SECRET not in repr(client)
        assert SECRET not in str(client)
        assert server.base_url in repr(client)


def test_admin_client_repr_does_not_expose_token(server):
    with AxiomAdminClient(server.base_url, SECRET) as client:
        assert SECRET not in repr(client)
        assert SECRET not in str(client)


def test_server_echoed_token_is_redacted_from_exception(server):
    server.set_routes(
        {
            ("GET", "/healthz"): error_response(
                401,
                code="unauthorized",
                message=f"bad Authorization header: Bearer {SECRET}",
            )
        }
    )

    with (
        AxiomClient(server.base_url, SECRET) as client,
        pytest.raises(AuthenticationError) as captured,
    ):
        client.health()

    error = captured.value
    assert SECRET not in str(error)
    assert SECRET not in repr(error)
    assert SECRET not in error.message
    assert "<redacted>" in error.message


def test_transport_error_does_not_expose_token():
    def fail(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("boom", request=request)

    with (
        AxiomClient(
            "http://127.0.0.1:1", SECRET, transport=httpx.MockTransport(fail)
        ) as client,
        pytest.raises(AxiomTransportError) as captured,
    ):
        client.health()

    assert SECRET not in str(captured.value)
    assert SECRET not in repr(captured.value)


def test_timeout_error_does_not_expose_token(server):
    import time

    def slow(request):
        time.sleep(0.5)
        return json_response({"status": "ok", "service": "axiom-gateway"})

    server.respond = slow

    with (
        AxiomClient(server.base_url, SECRET, timeout=0.1) as client,
        pytest.raises(AxiomError) as captured,
    ):
        client.health()

    assert SECRET not in str(captured.value)
    assert SECRET not in repr(captured.value)


def test_userinfo_credentials_in_url_are_rejected():
    password = "url-embedded-password-9f8e"
    # Built by concatenation (dummy credential) so secret scanners do not
    # flag a literal credentials-in-URL string.
    url = "http://operator:" + password + "@127.0.0.1:8787"
    with pytest.raises(AxiomError) as captured:
        AxiomClient(url, API_TOKEN)

    error = captured.value
    assert error.code == "invalid_configuration"
    assert password not in str(error)
    assert password not in repr(error)


def test_non_http_scheme_is_rejected():
    with pytest.raises(AxiomError) as captured:
        AxiomClient("ftp://127.0.0.1:8787", API_TOKEN)

    assert captured.value.code == "invalid_configuration"


@pytest.mark.parametrize(
    "token", ["", "bad token", "bad\ntoken", "bad\ttoken", "tökén"]
)
def test_invalid_tokens_are_rejected(server, token):
    with pytest.raises(AxiomError) as captured:
        AxiomClient(server.base_url, token)

    assert captured.value.code == "invalid_configuration"
    if token:
        assert token not in str(captured.value)


@pytest.mark.parametrize(
    "timeout", [0, -1.0, 301, float("inf"), float("nan"), True, "5"]
)
def test_timeouts_must_be_bounded(server, timeout):
    with pytest.raises(AxiomError) as captured:
        AxiomClient(server.base_url, API_TOKEN, timeout=timeout)

    assert captured.value.code == "invalid_configuration"


def test_default_timeout_is_bounded():
    from axiom_sdk import DEFAULT_TIMEOUT

    assert DEFAULT_TIMEOUT == 30.0
    assert 0 < DEFAULT_TIMEOUT <= 300


def test_client_from_env(monkeypatch, server):
    from axiom_sdk import client_from_env

    monkeypatch.setenv("AXIOM_BASE_URL", server.base_url)
    monkeypatch.setenv("AXIOM_API_TOKEN", API_TOKEN)
    server.set_routes(
        {("GET", "/healthz"): {"status": "ok", "service": "axiom-gateway"}}
    )

    with client_from_env() as client:
        assert client.health().status == "ok"

    assert server.last().headers["authorization"] == f"Bearer {API_TOKEN}"


def test_admin_client_from_env(monkeypatch, server):
    from axiom_sdk import admin_client_from_env

    monkeypatch.setenv("AXIOM_ADMIN_URL", server.base_url)
    monkeypatch.setenv("AXIOM_ADMIN_TOKEN", ADMIN_TOKEN)
    server.set_routes({("GET", "/admin/status"): admin_status_payload()})

    with admin_client_from_env() as client:
        assert client.status().admin_enabled is True

    assert server.last().headers["authorization"] == f"Bearer {ADMIN_TOKEN}"


def test_client_from_env_requires_variables(monkeypatch):
    from axiom_sdk import client_from_env

    monkeypatch.delenv("AXIOM_BASE_URL", raising=False)
    monkeypatch.delenv("AXIOM_API_TOKEN", raising=False)

    with pytest.raises(AxiomError) as captured:
        client_from_env()

    assert captured.value.code == "missing_configuration"
    assert "AXIOM_BASE_URL" in captured.value.message


def test_admin_client_from_env_requires_variables(monkeypatch):
    from axiom_sdk import admin_client_from_env

    monkeypatch.delenv("AXIOM_ADMIN_URL", raising=False)
    monkeypatch.delenv("AXIOM_ADMIN_TOKEN", raising=False)

    with pytest.raises(AxiomError) as captured:
        admin_client_from_env()

    assert captured.value.code == "missing_configuration"
    assert "AXIOM_ADMIN_URL" in captured.value.message


def test_context_manager_closes_client(server):
    client = AxiomClient(server.base_url, API_TOKEN)
    assert client.closed is False
    with client:
        assert client.closed is False
    assert client.closed is True
    client.close()
    assert client.closed is True


def test_injected_transport_is_used_and_closed(server):
    class RecordingTransport(httpx.BaseTransport):
        def __init__(self) -> None:
            self.calls = 0
            self.closed = False

        def handle_request(self, request: httpx.Request) -> httpx.Response:
            self.calls += 1
            return httpx.Response(
                200,
                json={"status": "ok", "service": "axiom-gateway"},
                headers={"Content-Type": "application/json"},
            )

        def close(self) -> None:
            self.closed = True

    transport = RecordingTransport()
    client = AxiomClient(server.base_url, API_TOKEN, transport=transport)

    assert client.health().service == "axiom-gateway"
    assert transport.calls == 1
    assert transport.closed is False

    client.close()
    assert transport.closed is True
