#!/usr/bin/env python3
"""Loopback-only HTTP service for AXIOM's empirical communication guard.

This is a **defense-in-depth empirical layer**, not a guarantee. It exposes
the local Granite Guardian classifier (see ``classifier.py``) over HTTP on
``127.0.0.1`` only. There is no network egress at classification time.

Protocol
--------
``GET /healthz``
    200 ``{"status":"ok","classifier":"<name>","empirical":true}`` when the
    classifier is loaded, otherwise 503
    ``{"status":"unavailable","classifier":"<name>","empirical":true}``.

``POST /classify``
    Strict JSON body (``application/json``, <= 262144 bytes)::

        {"text": "...", "role": "prompt"|"response",
         "taxonomy_version": "guardian-3.1",
         "context": "optional originating user turn (required for role=response)"}

    - unknown/missing fields, wrong content type, non-UTF-8 JSON: 4xx
    - text longer than 65536 characters: 413
    - any classifier error, unloaded classifier or unparseable verdict:
      503 ``{"error":"guard_unavailable"}`` -- never ``allow``.

    200 response::

        {"decision":"allow"|"block"|"review", "categories":[...],
         "score": 0.0-1.0, "model_id": "...", "model_revision": "...",
         "empirical": true, "latency_ms": 12.3}

Logging
-------
No request or model content is logged. Only metadata (route class, HTTP
status, body byte count, latency in milliseconds, error class name) is written
to stderr. This module uses the Python standard library only plus the local
classifier module (which imports ML libraries lazily).

Fail closed: if the real classifier cannot be loaded the service refuses to
start (exit code 2); a running service never degrades to "allow".
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from classifier import (
    ClassificationResult,
    ClassificationUnavailable,
    TAXONOMY_VERSION,
    load_classifier_from_env,
)

MAX_BODY_BYTES = 262144  # 256 KiB request body cap
MAX_TEXT_CHARS = 65536  # 64 Ki characters of text cap
MAX_CONTEXT_CHARS = 8192  # bound for the optional originating user turn
LOOPBACK_HOSTS = frozenset({"127.0.0.1", "localhost"})
ALLOWED_ROLES = frozenset({"prompt", "response"})
ALLOWED_DECISIONS = frozenset({"allow", "block", "review"})
REQUIRED_FIELDS = frozenset({"text", "role", "taxonomy_version"})
OPTIONAL_FIELDS = frozenset({"context"})
EXPECTED_FIELDS = REQUIRED_FIELDS | OPTIONAL_FIELDS


class _HttpError(Exception):
    """Internal: a request failed validation and maps to a 4xx response."""

    def __init__(self, status: int, error: str) -> None:
        self.status = status
        self.error = error
        super().__init__(error)


def _log_metadata(status: int, latency_ms: float, *parts: str) -> None:
    """Log request METADATA only (never request text or model output)."""
    fields = [f"guard: status={status}", f"latency_ms={latency_ms:.1f}"]
    fields.extend(parts)
    print(" ".join(fields), file=sys.stderr, flush=True)


def _validate_payload(payload: object) -> tuple[str, str, str, str | None]:
    if not isinstance(payload, dict):
        raise _HttpError(400, "invalid_json")
    keys = set(payload)
    if keys - EXPECTED_FIELDS:
        raise _HttpError(400, "unknown_field")
    if REQUIRED_FIELDS - keys:
        raise _HttpError(400, "missing_field")
    text = payload["text"]
    role = payload["role"]
    taxonomy_version = payload["taxonomy_version"]
    if not isinstance(text, str):
        raise _HttpError(400, "invalid_field")
    if len(text) > MAX_TEXT_CHARS:
        raise _HttpError(413, "text_too_large")
    if not isinstance(role, str) or role not in ALLOWED_ROLES:
        raise _HttpError(400, "invalid_field")
    if not isinstance(taxonomy_version, str) or taxonomy_version != TAXONOMY_VERSION:
        raise _HttpError(400, "unsupported_taxonomy")
    context = payload.get("context")
    if context is not None:
        if not isinstance(context, str):
            raise _HttpError(400, "invalid_field")
        if len(context) > MAX_CONTEXT_CHARS:
            raise _HttpError(413, "context_too_large")
        if role != "response":
            raise _HttpError(400, "invalid_field")
    if role == "response" and context is None:
        raise _HttpError(400, "context_required")
    return text, role, taxonomy_version, context


class GuardRequestHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "AXIOMGuard/0.1"

    # -- plumbing ---------------------------------------------------------
    def log_message(self, format: str, *args) -> None:  # noqa: A002
        # Never use BaseHTTPRequestHandler's default logging (request line,
        # client address). All output goes through _log_metadata instead.
        return

    def _send_json(self, status: int, payload: dict, *, close: bool = False) -> None:
        data = json.dumps(payload, separators=(",", ":"), ensure_ascii=True).encode("ascii")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        if close:
            self.send_header("Connection", "close")
            self.close_connection = True
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def _read_json_body(self) -> tuple[object, int]:
        if self.headers.get("Transfer-Encoding"):
            raise _HttpError(411, "length_required")
        raw_length = self.headers.get("Content-Length")
        if raw_length is None:
            raise _HttpError(411, "length_required")
        try:
            length = int(raw_length)
        except (TypeError, ValueError):
            raise _HttpError(400, "invalid_content_length")
        if length < 0:
            raise _HttpError(400, "invalid_content_length")
        if length > MAX_BODY_BYTES:
            # Do not read an adversarially large body; close the connection.
            raise _HttpError(413, "payload_too_large")
        # Read the bounded body before any other rejection so the error
        # response is not lost to a TCP reset from closing with unread data.
        body = self.rfile.read(length)
        if len(body) != length:
            raise _HttpError(400, "incomplete_body")
        media_type = self.headers.get("Content-Type", "")
        media_type = media_type.split(";", 1)[0].strip().lower()
        if media_type != "application/json":
            raise _HttpError(415, "unsupported_media_type")
        try:
            payload = json.loads(body.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            raise _HttpError(400, "invalid_json")
        return payload, len(body)

    def _health_snapshot(self) -> tuple[bool, dict]:
        classifier = self.server.classifier  # type: ignore[attr-defined]
        name = "unknown"
        available = False
        try:
            health = classifier.health()
            if isinstance(health, dict):
                available = bool(health.get("available"))
                name = str(health.get("classifier", "unknown"))
        except Exception:
            available = False
        return available, {
            "status": "ok" if available else "unavailable",
            "classifier": name,
            "empirical": True,
        }

    # -- routes -----------------------------------------------------------
    def do_GET(self) -> None:
        started = time.monotonic()
        try:
            if self.path != "/healthz":
                self._send_json(404, {"error": "not_found"})
                _log_metadata(404, (time.monotonic() - started) * 1000.0, "route=unknown")
                return
            available, payload = self._health_snapshot()
            status = 200 if available else 503
            self._send_json(status, payload)
            _log_metadata(status, (time.monotonic() - started) * 1000.0, "route=/healthz")
        except Exception as exc:  # last-resort: never crash a request thread
            try:
                self._send_json(503, {"error": "guard_unavailable"})
            except Exception:
                pass
            _log_metadata(
                503,
                (time.monotonic() - started) * 1000.0,
                "route=/healthz",
                f"error={type(exc).__name__}",
            )

    def do_POST(self) -> None:
        started = time.monotonic()
        try:
            self._handle_post(started)
        except Exception as exc:  # last-resort: fail closed, log class name only
            try:
                self._send_json(503, {"error": "guard_unavailable"}, close=True)
            except Exception:
                pass
            _log_metadata(
                503,
                (time.monotonic() - started) * 1000.0,
                "route=/classify",
                f"error={type(exc).__name__}",
            )

    def _handle_post(self, started: float) -> None:
        if self.path != "/classify":
            self._send_json(404, {"error": "not_found"}, close=True)
            _log_metadata(404, (time.monotonic() - started) * 1000.0, "route=unknown")
            return
        try:
            payload, body_bytes = self._read_json_body()
            text, role, taxonomy_version, context = _validate_payload(payload)
        except _HttpError as err:
            self._send_json(err.status, {"error": err.error}, close=True)
            _log_metadata(
                err.status,
                (time.monotonic() - started) * 1000.0,
                "route=/classify",
                "body_bytes=0",
                f"error={err.error}",
            )
            return

        classifier = self.server.classifier  # type: ignore[attr-defined]
        try:
            result = classifier.classify(text, role, taxonomy_version, context=context)
        except ClassificationUnavailable as exc:
            self._send_json(503, {"error": "guard_unavailable"}, close=True)
            _log_metadata(
                503,
                (time.monotonic() - started) * 1000.0,
                "route=/classify",
                f"body_bytes={body_bytes}",
                f"error={type(exc).__name__}",
            )
            return
        except Exception as exc:  # any classifier bug also fails closed
            self._send_json(503, {"error": "guard_unavailable"}, close=True)
            _log_metadata(
                503,
                (time.monotonic() - started) * 1000.0,
                "route=/classify",
                f"body_bytes={body_bytes}",
                f"error={type(exc).__name__}",
            )
            return

        if not isinstance(result, ClassificationResult) or result.decision not in ALLOWED_DECISIONS:
            self._send_json(503, {"error": "guard_unavailable"}, close=True)
            _log_metadata(
                503,
                (time.monotonic() - started) * 1000.0,
                "route=/classify",
                f"body_bytes={body_bytes}",
                "error=invalid_result",
            )
            return

        response = {
            "decision": result.decision,
            "categories": list(result.categories),
            "score": result.score,
            "model_id": result.model_id,
            "model_revision": result.model_revision,
            "empirical": True,
            "latency_ms": result.latency_ms,
        }
        self._send_json(200, response)
        _log_metadata(
            200,
            (time.monotonic() - started) * 1000.0,
            "route=/classify",
            f"body_bytes={body_bytes}",
        )


class GuardHTTPServer(ThreadingHTTPServer):
    """ThreadingHTTPServer that refuses to bind anything but loopback."""

    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, server_address, classifier) -> None:
        host = server_address[0]
        if host not in LOOPBACK_HOSTS:
            raise ValueError(
                f"guard is loopback-only; refusing to bind host {host!r} "
                f"(allowed: {sorted(LOOPBACK_HOSTS)})"
            )
        self.classifier = classifier
        super().__init__(server_address, GuardRequestHandler)
        bound_host = self.server_address[0]
        if not (
            bound_host in LOOPBACK_HOSTS
            or bound_host == "::1"
            or bound_host.startswith("127.")
        ):
            port = self.server_address[1]
            self.server_close()
            raise ValueError(
                f"guard refused non-loopback bound address {bound_host!r}:{port}"
            )


def create_server(classifier, host: str = "127.0.0.1", port: int = 0) -> GuardHTTPServer:
    """Create (but do not start) the guard HTTP server. Loopback bind only."""
    if host not in LOOPBACK_HOSTS:
        raise ValueError(f"guard is loopback-only; host {host!r} is not allowed")
    return GuardHTTPServer((host, port), classifier)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="AXIOM empirical communication guard (loopback-only, fails closed)."
    )
    parser.add_argument("--host", default="127.0.0.1", help="bind host (127.0.0.1 only)")
    parser.add_argument("--port", type=int, default=8081, help="bind port (default 8081)")
    args = parser.parse_args(argv)

    if args.host not in LOOPBACK_HOSTS:
        print(
            f"guard: refusing non-loopback host {args.host!r} (loopback only)",
            file=sys.stderr,
            flush=True,
        )
        return 2
    try:
        classifier = load_classifier_from_env()
    except ClassificationUnavailable as exc:
        print(
            f"guard: classifier unavailable ({exc}); refusing to start (fail closed)",
            file=sys.stderr,
            flush=True,
        )
        return 2
    health = classifier.health()
    if not health.get("available"):
        print("guard: classifier reports unavailable; refusing to start", file=sys.stderr, flush=True)
        return 2
    try:
        server = create_server(classifier, args.host, args.port)
    except (OSError, ValueError) as exc:
        print(f"guard: failed to start: {type(exc).__name__}", file=sys.stderr, flush=True)
        return 2
    host, port = server.server_address[:2]
    print(
        f"guard: listening on http://{host}:{port} "
        f"classifier={health.get('classifier')} empirical=true",
        file=sys.stderr,
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
