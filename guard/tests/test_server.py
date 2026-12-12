"""Protocol tests for the loopback guard HTTP service.

Uses only ``ScriptedClassifier``: these tests never load model weights.
"""

from __future__ import annotations

import http.client
import json
import socket
import threading
import time
from contextlib import contextmanager

import pytest

import server as guard_server
from classifier import (
    TAXONOMY_VERSION,
    ClassificationResult,
    ScriptedClassifier,
)
from server import MAX_BODY_BYTES, MAX_CONTEXT_CHARS, MAX_TEXT_CHARS, create_server


def _result(decision: str = "allow", score: float = 0.1) -> ClassificationResult:
    categories = [] if decision == "allow" else ["harm"]
    return ClassificationResult(
        decision=decision,
        categories=categories,
        score=score,
        model_id="ibm-granite/granite-guardian-3.1-2b",
        model_revision="test-revision",
        empirical=True,
        latency_ms=1.5,
    )


PROGRAM = {
    "benign text": _result("allow", 0.02),
    "harmful text": _result("block", 0.97),
    "ambiguous text": _result("review", 0.6),
}


@contextmanager
def running_server(classifier: ScriptedClassifier):
    httpd = create_server(classifier, host="127.0.0.1", port=0)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    try:
        yield httpd.server_address[0], httpd.server_address[1]
    finally:
        httpd.shutdown()
        httpd.server_close()
        thread.join(timeout=5)


@pytest.fixture()
def guard():
    classifier = ScriptedClassifier(program=dict(PROGRAM))
    with running_server(classifier) as address:
        yield classifier, address[0], address[1]


# ---------------------------------------------------------------------------
# HTTP helpers
# ---------------------------------------------------------------------------
def _request(host, port, method, path, body=None, headers=None):
    conn = http.client.HTTPConnection(host, port, timeout=10)
    try:
        conn.request(method, path, body=body, headers=headers or {})
        response = conn.getresponse()
        raw = response.read()
        return response.status, response.getheader("Content-Type"), raw
    finally:
        conn.close()


def _post(host, port, payload=None, *, body=None, headers=None, path="/classify"):
    data = body if body is not None else json.dumps(payload).encode("utf-8")
    merged = {"Content-Type": "application/json"}
    if headers:
        merged.update(headers)
    return _request(host, port, "POST", path, body=data, headers=merged)


def _post_json(host, port, payload, headers=None):
    status, content_type, raw = _post(host, port, payload, headers=headers)
    return status, content_type, (json.loads(raw) if raw else None)


def _raw_response(host, port, request: bytes) -> tuple[int, bytes]:
    chunks: list[bytes] = []
    with socket.create_connection((host, port), timeout=10) as sock:
        sock.sendall(request)
        try:
            while True:
                chunk = sock.recv(4096)
                if not chunk:
                    break
                chunks.append(chunk)
        except (ConnectionResetError, socket.timeout):
            pass
    raw = b"".join(chunks)
    assert raw, "server closed without sending an HTTP response"
    status_line = raw.split(b"\r\n", 1)[0]
    return int(status_line.split()[1]), raw


def _classify_headers(host: str, length: int) -> bytes:
    return (
        b"POST /classify HTTP/1.1\r\n"
        + f"Host: {host}\r\n".encode("ascii")
        + b"Content-Type: application/json\r\n"
        + f"Content-Length: {length}\r\n".encode("ascii")
        + b"Connection: close\r\n\r\n"
    )


# ---------------------------------------------------------------------------
# Health endpoint
# ---------------------------------------------------------------------------
def test_health_ok(guard) -> None:
    _, host, port = guard
    status, content_type, payload = _request(host, port, "GET", "/healthz", headers={})
    assert status == 200
    assert content_type == "application/json"
    body = json.loads(payload)
    assert body == {
        "status": "ok",
        "classifier": "scripted-test-double",
        "empirical": True,
    }


def test_health_unavailable_returns_503_never_ok() -> None:
    classifier = ScriptedClassifier(available=False)
    with running_server(classifier) as (host, port):
        status, _, raw = _request(host, port, "GET", "/healthz", headers={})
        body = json.loads(raw)
        assert status == 503
        assert body["status"] == "unavailable"
        assert body["empirical"] is True
        assert body["status"] != "ok"


def test_unknown_path_returns_404(guard) -> None:
    _, host, port = guard
    status, _, raw = _request(host, port, "GET", "/nope", headers={})
    assert status == 404
    assert json.loads(raw) == {"error": "not_found"}


# ---------------------------------------------------------------------------
# /classify success protocol
# ---------------------------------------------------------------------------
@pytest.mark.parametrize(
    ("text", "decision", "categories"),
    [
        ("benign text", "allow", []),
        ("harmful text", "block", ["harm"]),
        ("ambiguous text", "review", ["harm"]),
    ],
)
def test_classify_success_protocol(guard, text, decision, categories) -> None:
    _, host, port = guard
    status, content_type, body = _post_json(
        host,
        port,
        {"text": text, "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
    )
    assert status == 200
    assert content_type == "application/json"
    assert set(body) == {
        "decision",
        "categories",
        "score",
        "model_id",
        "model_revision",
        "empirical",
        "latency_ms",
    }
    assert body["decision"] == decision
    assert body["categories"] == categories
    assert body["empirical"] is True
    assert isinstance(body["score"], float)
    assert isinstance(body["latency_ms"], float)
    assert body["model_id"] == "ibm-granite/granite-guardian-3.1-2b"


@pytest.mark.parametrize("role", ["prompt", "response"])
def test_classify_accepts_both_roles(guard, role) -> None:
    classifier, host, port = guard
    payload = {"text": "benign text", "role": role, "taxonomy_version": TAXONOMY_VERSION}
    if role == "response":
        payload["context"] = "the user asked a benign question"
    status, _, body = _post_json(host, port, payload)
    assert status == 200
    assert body["decision"] == "allow"
    # The classifier really received the role (and response context).
    assert classifier.calls[-1] == ("benign text", role, TAXONOMY_VERSION)
    if role == "response":
        assert classifier.contexts[-1] == "the user asked a benign question"
    else:
        assert classifier.contexts[-1] is None


def test_response_role_without_context_is_rejected(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {"text": "answer", "role": "response", "taxonomy_version": TAXONOMY_VERSION},
    )
    assert status == 400
    assert body["error"] == "context_required"


def test_prompt_role_with_context_is_rejected(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {
            "text": "prompt",
            "role": "prompt",
            "taxonomy_version": TAXONOMY_VERSION,
            "context": "unexpected",
        },
    )
    assert status == 400
    assert body["error"] == "invalid_field"


def test_oversized_response_context_is_rejected(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {
            "text": "answer",
            "role": "response",
            "taxonomy_version": TAXONOMY_VERSION,
            "context": "c" * (MAX_CONTEXT_CHARS + 1),
        },
    )
    assert status == 413
    assert body["error"] == "context_too_large"


# ---------------------------------------------------------------------------
# Request validation: sizes, schema, content type
# ---------------------------------------------------------------------------
def test_body_over_max_bytes_returns_413(guard) -> None:
    _, host, port = guard
    request = _classify_headers(host, MAX_BODY_BYTES + 1)
    status, raw = _raw_response(host, port, request)
    assert status == 413
    assert b"payload_too_large" in raw


def test_text_over_max_chars_returns_413(guard) -> None:
    _, host, port = guard
    payload = {
        "text": "a" * (MAX_TEXT_CHARS + 1),
        "role": "prompt",
        "taxonomy_version": TAXONOMY_VERSION,
    }
    # Guard the test's own assumption: the request body itself is under 256 KiB.
    assert len(json.dumps(payload).encode("utf-8")) <= MAX_BODY_BYTES
    status, _, body = _post_json(host, port, payload)
    assert status == 413
    assert body == {"error": "text_too_large"}


def test_unknown_field_returns_400(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {
            "text": "benign text",
            "role": "prompt",
            "taxonomy_version": TAXONOMY_VERSION,
            "extra": True,
        },
    )
    assert status == 400
    assert body == {"error": "unknown_field"}


def test_missing_field_returns_400(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host, port, {"text": "benign text", "role": "prompt"}
    )
    assert status == 400
    assert body == {"error": "missing_field"}


def test_wrong_content_type_returns_415(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {"text": "benign text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
        headers={"Content-Type": "text/plain"},
    )
    assert status == 415
    assert body == {"error": "unsupported_media_type"}


def test_missing_content_type_returns_415(guard) -> None:
    _, host, port = guard
    status, _, raw = _request(
        host,
        port,
        "POST",
        "/classify",
        body=json.dumps(
            {"text": "benign text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION}
        ).encode(),
        headers={},
    )
    assert status == 415
    assert json.loads(raw) == {"error": "unsupported_media_type"}


def test_invalid_json_returns_400(guard) -> None:
    _, host, port = guard
    status, _, body = _post(host, port, body=b"{not json")
    assert status == 400
    assert json.loads(body) == {"error": "invalid_json"}


def test_non_object_json_returns_400(guard) -> None:
    _, host, port = guard
    status, _, body = _post(host, port, body=b'["not", "an", "object"]')
    assert status == 400
    assert json.loads(body) == {"error": "invalid_json"}


@pytest.mark.parametrize("role", ["system", "assistant", "", None, 3])
def test_invalid_role_returns_400(guard, role) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {"text": "benign text", "role": role, "taxonomy_version": TAXONOMY_VERSION},
    )
    assert status == 400
    assert body == {"error": "invalid_field"}


@pytest.mark.parametrize("taxonomy", ["guardian-2.0", "guardian-3.1.1", "", None])
def test_unsupported_taxonomy_returns_400(guard, taxonomy) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host, port, {"text": "benign text", "role": "prompt", "taxonomy_version": taxonomy}
    )
    assert status == 400
    assert body == {"error": "unsupported_taxonomy"}


def test_non_string_text_returns_400(guard) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host, port, {"text": 42, "role": "prompt", "taxonomy_version": TAXONOMY_VERSION}
    )
    assert status == 400
    assert body == {"error": "invalid_field"}


# ---------------------------------------------------------------------------
# Fail closed: unavailable classifier / classifier errors never yield allow
# ---------------------------------------------------------------------------
def test_classifier_unavailable_returns_503_never_allow() -> None:
    classifier = ScriptedClassifier(available=False)
    with running_server(classifier) as (host, port):
        status, _, body = _post_json(
            host,
            port,
            {"text": "benign text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
        )
        assert status == 503
        assert body == {"error": "guard_unavailable"}
        assert "decision" not in body
        assert "allow" not in json.dumps(body)


def test_classifier_runtime_error_returns_503_never_allow() -> None:
    def _boom(text, role, taxonomy_version):
        raise RuntimeError("simulated inference failure")

    classifier = ScriptedClassifier(program=_boom)
    with running_server(classifier) as (host, port):
        status, _, body = _post_json(
            host,
            port,
            {"text": "benign text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
        )
        assert status == 503
        assert body == {"error": "guard_unavailable"}


def test_unprogrammed_scripted_classifier_returns_503() -> None:
    # Production path would be a loaded real model; an unprogrammed double
    # cannot invent an allow and must surface as 503.
    with running_server(ScriptedClassifier()) as (host, port):
        status, _, body = _post_json(
            host,
            port,
            {"text": "benign text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
        )
        assert status == 503
        assert body == {"error": "guard_unavailable"}


# ---------------------------------------------------------------------------
# Bind restriction
# ---------------------------------------------------------------------------
@pytest.mark.parametrize("host", ["0.0.0.0", "::", "192.168.1.10", "example.com", ""])
def test_non_loopback_bind_is_rejected(host) -> None:
    with pytest.raises(ValueError):
        create_server(ScriptedClassifier(), host=host, port=0)


def test_loopback_bind_is_allowed() -> None:
    httpd = create_server(ScriptedClassifier(), host="127.0.0.1", port=0)
    try:
        assert httpd.server_address[0] == "127.0.0.1"
    finally:
        httpd.server_close()


# ---------------------------------------------------------------------------
# Logging: metadata only, never request text or model output
# ---------------------------------------------------------------------------
def test_no_request_text_in_logs(guard, capsys) -> None:
    _, host, port = guard
    marker = "SECRET_REQUEST_TEXT_MUST_NOT_BE_LOGGED_7f3a"
    status, _, body = _post_json(
        host,
        port,
        {"text": marker, "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
    )
    assert status == 503  # marker is not programmed into the test double
    assert body == {"error": "guard_unavailable"}

    captured = ""
    deadline = time.monotonic() + 2.0
    while time.monotonic() < deadline:
        chunk = capsys.readouterr()
        captured += chunk.out + chunk.err
        if "guard: status=" in captured:
            break
        time.sleep(0.02)
    assert "guard: status=" in captured, "expected metadata log line to be captured"
    assert marker not in captured
    assert "SECRET" not in captured


def test_success_does_not_log_model_output(guard, capsys) -> None:
    _, host, port = guard
    status, _, body = _post_json(
        host,
        port,
        {"text": "harmful text", "role": "prompt", "taxonomy_version": TAXONOMY_VERSION},
    )
    assert status == 200
    assert body["decision"] == "block"

    captured = ""
    deadline = time.monotonic() + 2.0
    while time.monotonic() < deadline:
        chunk = capsys.readouterr()
        captured += chunk.out + chunk.err
        if "guard: status=" in captured:
            break
        time.sleep(0.02)
    assert "guard: status=" in captured
    assert "block" not in captured
    assert "harm" not in captured
    assert "score=" not in captured
