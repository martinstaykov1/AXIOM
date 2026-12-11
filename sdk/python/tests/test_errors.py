"""Error-mapping and transport-behaviour tests."""

from __future__ import annotations

import time

import httpx
import pytest
from axiom_sdk import (
    AuthenticationError,
    AuthorizationError,
    AxiomClient,
    AxiomError,
    AxiomTimeoutError,
    AxiomTransportError,
    ConflictError,
    NotFoundError,
    PayloadTooLargeError,
    RateLimitedError,
    ServiceUnavailableError,
    UpstreamError,
    ValidationError,
)
from support import (
    API_TOKEN,
    SESSION_ID,
    error_response,
    json_response,
    raw_response,
)

STATUS_CASES = [
    (400, ValidationError, "invalid_json"),
    (401, AuthenticationError, "unauthorized"),
    (403, AuthorizationError, "scope_missing"),
    (404, NotFoundError, "session_not_found"),
    (409, ConflictError, "session_inactive"),
    (413, PayloadTooLargeError, "payload_too_large"),
    (429, RateLimitedError, "rate_limited"),
    (502, UpstreamError, "upstream_timeout"),
    (503, ServiceUnavailableError, "guard_unavailable"),
]


@pytest.mark.parametrize(("status", "error_type", "code"), STATUS_CASES)
def test_status_codes_map_to_typed_errors(server, client, status, error_type, code):
    server.set_routes(
        {
            ("GET", "/v1/audit"): error_response(
                status, code=code, message="safe server message", request_id="req-0042"
            )
        }
    )

    with pytest.raises(error_type) as captured:
        client.audit()

    error = captured.value
    assert isinstance(error, AxiomError)
    assert type(error) is error_type
    assert error.status_code == status
    assert error.code == code
    assert error.message == "safe server message"
    assert error.request_id == "req-0042"


def test_unmapped_status_falls_back_to_base_error(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): error_response(
                500, code="internal_error", message="internal error"
            )
        }
    )

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert type(captured.value) is AxiomError
    assert captured.value.status_code == 500
    assert captured.value.code == "internal_error"


def test_malformed_json_success_body_raises_invalid_response(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): raw_response(
                b'{"status":', content_type="application/json"
            )
        }
    )

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert captured.value.code == "invalid_response"
    assert captured.value.status_code == 200


def test_non_json_content_type_is_rejected(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): raw_response(
                b'{"status":"ok","service":"axiom-gateway"}', content_type="text/plain"
            )
        }
    )

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert captured.value.code == "invalid_response"


def test_missing_content_type_is_rejected(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): raw_response(
                b'{"status":"ok","service":"axiom-gateway"}', content_type=None
            )
        }
    )

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert captured.value.code == "invalid_response"


def test_json_content_type_with_charset_is_accepted(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): raw_response(
                b'{"status":"ok","service":"axiom-gateway"}',
                content_type="application/json; charset=utf-8",
            )
        }
    )

    assert client.health().status == "ok"


def test_malformed_response_shape_raises_invalid_response(server, client):
    server.set_routes({("GET", "/healthz"): {"status": "ok"}})  # missing "service"

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert captured.value.code == "invalid_response"


def test_non_object_response_body_raises_invalid_response(server, client):
    server.set_routes({("GET", "/healthz"): []})

    with pytest.raises(AxiomError) as captured:
        client.health()

    assert captured.value.code == "invalid_response"


def test_malformed_chat_completion_raises_invalid_response(server, client):
    server.set_routes(
        {
            ("POST", "/v1/chat/completions"): {
                "id": "x",
                "object": "chat.completion",
                "choices": [],
            }
        }
    )

    with pytest.raises(AxiomError) as captured:
        client.chat("fixture", [])

    assert captured.value.code == "invalid_response"


def test_non_json_error_body_maps_status_without_leaking_body(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): raw_response(
                b"upstream exploded", status=503, content_type="text/plain"
            )
        }
    )

    with pytest.raises(ServiceUnavailableError) as captured:
        client.health()

    error = captured.value
    assert error.code == "http_error"
    assert error.status_code == 503
    assert error.message == "AXIOM API returned HTTP 503"
    assert "upstream exploded" not in str(error)


def test_error_body_without_error_object_uses_fallback(server, client):
    server.set_routes(
        {
            ("GET", "/healthz"): json_response(
                {"detail": "not the AXIOM shape"}, status=404
            )
        }
    )

    with pytest.raises(NotFoundError) as captured:
        client.health()

    assert captured.value.code == "http_error"
    assert captured.value.status_code == 404
    assert "not the AXIOM shape" not in str(captured.value)


def test_redirects_are_not_followed(server):
    def redirect(request):
        return (
            302,
            [
                ("Content-Type", "text/html"),
                ("Location", server.base_url + "/somewhere-else"),
            ],
            b"",
        )

    server.set_routes({("GET", "/healthz"): redirect})

    with (
        AxiomClient(server.base_url, API_TOKEN) as client,
        pytest.raises(AxiomError) as captured,
    ):
        client.health()

    assert captured.value.status_code == 302
    assert len(server.requests) == 1
    assert server.requests[0].path == "/healthz"


def test_timeout_maps_to_typed_timeout_error(server):
    def slow(request):
        time.sleep(0.5)
        return json_response({"status": "ok", "service": "axiom-gateway"})

    server.respond = slow

    with (
        AxiomClient(server.base_url, API_TOKEN, timeout=0.1) as client,
        pytest.raises(AxiomTimeoutError) as captured,
    ):
        client.health()

    error = captured.value
    assert isinstance(error, AxiomTransportError)
    assert error.code == "timeout"
    assert error.status_code is None
    assert error.request_id is None
    assert "timed out" in error.message


def test_connection_failure_maps_to_transport_error():
    def fail(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("connection refused", request=request)

    transport = httpx.MockTransport(fail)
    with (
        AxiomClient("http://127.0.0.1:1", API_TOKEN, transport=transport) as client,
        pytest.raises(AxiomTransportError) as captured,
    ):
        client.health()

    error = captured.value
    assert error.code == "transport_error"
    assert error.status_code is None
    assert "connection refused" not in str(error)


def test_post_effects_are_not_retried(server, client):
    server.set_routes(
        {
            ("POST", "/v1/sessions"): error_response(
                503, code="guard_unavailable", message="guard unavailable"
            )
        }
    )

    with pytest.raises(ServiceUnavailableError):
        client.create_session()

    assert len(server.requests) == 1


def test_validation_error_from_post_body(server, client):
    server.set_routes(
        {
            ("POST", f"/v1/sessions/{SESSION_ID}/actions"): error_response(
                400,
                code="invalid_json",
                message="request body is not valid JSON for this endpoint",
            )
        }
    )

    with pytest.raises(ValidationError):
        client.propose_action(
            SESSION_ID, {"operation": "read_document", "document": "doc:x"}
        )
