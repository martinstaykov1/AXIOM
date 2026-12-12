"""HTTPX clients for the AXIOM public and administrative HTTP APIs.

The SDK is an API client only: it holds **no effect authority**. Every
protected effect is decided and enforced by the AXIOM gateway and broker; this
module transports typed requests and parses typed responses. It never follows
redirects, never retries requests (a retried POST could duplicate an effect),
always applies a bounded timeout, and redacts the bearer token from error
messages before they reach an exception.

Base URLs default to loopback in the examples and environment factories; the
gateway's own default listeners are ``127.0.0.1:8787`` (public) and
``127.0.0.1:8790`` (administrative).
"""

from __future__ import annotations

import math
import os
from collections.abc import Mapping, Sequence
from typing import Any, Self
from urllib.parse import quote

import httpx

from .errors import (
    AxiomError,
    AxiomTimeoutError,
    AxiomTransportError,
    error_class_for_status,
    invalid_response,
)
from .models import (
    ActionModel,
    ActionOutcome,
    AdminStatus,
    ApprovalGranted,
    ApprovalRejected,
    AuditPage,
    ChatCompletion,
    ChatMessage,
    EmergencyStop,
    HealthStatus,
    IssuedToken,
    ModelRoute,
    PolicyReload,
    Receipt,
    Session,
    SessionRevoked,
    action_outcome_from_json,
    models_from_json,
)

DEFAULT_TIMEOUT = 30.0
"""Default client timeout in seconds (applied to every HTTPX phase)."""

_MAX_TIMEOUT = 300.0
"""Upper bound for the client timeout, matching the gateway's max model call deadline."""

_BASE_URL_ENV = "AXIOM_BASE_URL"
_API_TOKEN_ENV = "AXIOM_API_TOKEN"
_ADMIN_URL_ENV = "AXIOM_ADMIN_URL"
_ADMIN_TOKEN_ENV = "AXIOM_ADMIN_TOKEN"

_JSON_CONTENT_TYPE = "application/json"


def _redact(text: str, secret: str) -> str:
    """Remove a bearer token from text that came from the network."""
    if secret and secret in text:
        return text.replace(secret, "<redacted>")
    return text


def _validate_base_url(base_url: str) -> str:
    if not isinstance(base_url, str) or not base_url:
        raise AxiomError("base URL is required", code="invalid_configuration")
    try:
        url = httpx.URL(base_url)
    except (httpx.InvalidURL, TypeError, ValueError):
        raise AxiomError(
            "base URL is not a valid URL", code="invalid_configuration"
        ) from None
    if url.scheme not in ("http", "https"):
        raise AxiomError(
            "base URL scheme must be http or https", code="invalid_configuration"
        )
    if not url.host:
        raise AxiomError("base URL must include a host", code="invalid_configuration")
    # Credentials in URL userinfo would bypass the token-only credential model
    # (and would end up in URLs/logs); reject them outright.
    if url.userinfo:
        raise AxiomError(
            "base URL must not contain userinfo credentials",
            code="invalid_configuration",
        )
    if url.query or url.fragment:
        raise AxiomError(
            "base URL must not contain a query string or fragment",
            code="invalid_configuration",
        )
    return str(url).rstrip("/")


def _validate_timeout(timeout: float) -> float:
    if isinstance(timeout, bool) or not isinstance(timeout, (int, float)):
        raise AxiomError(
            "timeout must be a number of seconds", code="invalid_configuration"
        )
    value = float(timeout)
    if not math.isfinite(value) or value <= 0 or value > _MAX_TIMEOUT:
        raise AxiomError(
            f"timeout must be in the range (0, {_MAX_TIMEOUT:g}] seconds",
            code="invalid_configuration",
        )
    return value


def _validate_token(token: str) -> str:
    if not isinstance(token, str) or not token:
        raise AxiomError(
            "API token must be a non-empty string", code="invalid_configuration"
        )
    if (
        not token.isascii()
        or not token.isprintable()
        or any(ch.isspace() for ch in token)
    ):
        raise AxiomError(
            "API token must be printable ASCII without whitespace",
            code="invalid_configuration",
        )
    return token


def _env_required(name: str) -> str:
    value = os.environ.get(name)
    if value is None or value == "":
        raise AxiomError(
            f"{name} environment variable is not set", code="missing_configuration"
        )
    return value


def _path_segment(value: str, name: str) -> str:
    """Percent-encode one path segment; prevents path/query injection via ids."""
    if not isinstance(value, str) or not value:
        raise AxiomError(f"{name} must be a non-empty string", code="invalid_argument")
    return quote(value, safe="")


def _decode_json(response: httpx.Response) -> Any:
    media_type = (
        response.headers.get("content-type", "").split(";", 1)[0].strip().lower()
    )
    if media_type != _JSON_CONTENT_TYPE:
        raise invalid_response(
            "response content type is not application/json",
            status_code=response.status_code,
        )
    try:
        return response.json()
    except ValueError:
        raise invalid_response(
            "response body is not valid JSON", status_code=response.status_code
        ) from None


def _error_from_response(response: httpx.Response, token: str) -> AxiomError:
    """Map ``{"error": {code, message, request_id}}`` to a typed SDK error."""
    status = response.status_code
    code = "http_error"
    message = f"AXIOM API returned HTTP {status}"
    request_id: str | None = None
    try:
        payload = response.json()
    except ValueError:
        payload = None
    if isinstance(payload, Mapping):
        error = payload.get("error")
        if isinstance(error, Mapping):
            raw_code = error.get("code")
            raw_message = error.get("message")
            raw_request_id = error.get("request_id")
            if isinstance(raw_code, str) and raw_code:
                code = raw_code
            if isinstance(raw_message, str) and raw_message:
                message = raw_message
            if isinstance(raw_request_id, str) and raw_request_id:
                request_id = _redact(raw_request_id, token)
    return error_class_for_status(status)(
        _redact(message, token),
        code=_redact(code, token),
        request_id=request_id,
        status_code=status,
    )


class _BaseClient:
    """Shared HTTPX plumbing for the public and administrative clients."""

    def __init__(
        self,
        base_url: str,
        token: str,
        *,
        timeout: float = DEFAULT_TIMEOUT,
        transport: httpx.BaseTransport | None = None,
    ) -> None:
        self._base_url = _validate_base_url(base_url)
        self._timeout = _validate_timeout(timeout)
        self._token = _validate_token(token)
        self._http = httpx.Client(
            base_url=self._base_url,
            headers={
                "Authorization": f"Bearer {self._token}",
                "Accept": _JSON_CONTENT_TYPE,
            },
            timeout=httpx.Timeout(self._timeout),
            follow_redirects=False,
            transport=transport,
        )

    def __repr__(self) -> str:
        # Deliberately excludes the bearer token.
        return f"{type(self).__name__}(base_url={self._base_url!r})"

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *exc_info: object) -> None:
        self.close()

    @property
    def base_url(self) -> str:
        """Normalized gateway base URL (never includes credentials)."""
        return self._base_url

    @property
    def closed(self) -> bool:
        """True once the underlying HTTPX client has been closed."""
        return self._http.is_closed

    def close(self) -> None:
        """Close the underlying HTTPX transport. Idempotent."""
        self._http.close()

    def _request(
        self,
        method: str,
        path: str,
        *,
        json_body: Any = None,
        params: Mapping[str, Any] | None = None,
    ) -> Any:
        try:
            response = self._http.request(method, path, json=json_body, params=params)
        except httpx.TimeoutException as exc:
            raise AxiomTimeoutError(
                f"request to {self._base_url} timed out after {self._timeout:g} seconds"
            ) from exc
        except httpx.TransportError as exc:
            raise AxiomTransportError(
                f"request to {self._base_url} failed before an HTTP response was received"
            ) from exc
        if not response.is_success:
            raise _error_from_response(response, self._token)
        return _decode_json(response)


class AxiomClient(_BaseClient):
    """Client for the AXIOM public API.

    Args:
        base_url: Public gateway base URL, e.g. ``http://127.0.0.1:8787``.
            Must not contain userinfo credentials.
        token: Scoped API bearer token (``chat``/``actions``/``audit`` scopes).
        timeout: Positive client timeout in seconds, at most 300.
        transport: Optional HTTPX transport (used by tests and custom setups).

    The client never follows redirects and never retries requests, so a POST
    that proposes an effect is sent at most once by this SDK.
    """

    def health(self) -> HealthStatus:
        """``GET /healthz`` - liveness probe (no scope required)."""
        return HealthStatus.from_json(self._request("GET", "/healthz"))

    def models(self) -> list[ModelRoute]:
        """``GET /v1/models`` - operator-configured model routes."""
        return models_from_json(self._request("GET", "/v1/models"))

    def chat(
        self,
        model: str,
        messages: Sequence[ChatMessage],
        max_tokens: int | None = None,
        temperature: float | None = None,
    ) -> ChatCompletion:
        """``POST /v1/chat/completions`` - guarded, non-streaming completion."""
        body: dict[str, Any] = {
            "model": model,
            "messages": [message.to_json() for message in messages],
        }
        if max_tokens is not None:
            body["max_tokens"] = max_tokens
        if temperature is not None:
            body["temperature"] = temperature
        return ChatCompletion.from_json(
            self._request("POST", "/v1/chat/completions", json_body=body)
        )

    def create_session(self) -> Session:
        """``POST /v1/sessions`` - create a new model-facing session."""
        return Session.from_json(self._request("POST", "/v1/sessions"))

    def get_session(self, session_id: str) -> Session:
        """``GET /v1/sessions/{id}`` - fetch a session owned by this token."""
        path = f"/v1/sessions/{_path_segment(session_id, 'session id')}"
        return Session.from_json(self._request("GET", path))

    def propose_action(
        self,
        session_id: str,
        action: ActionModel | Mapping[str, Any],
    ) -> ActionOutcome:
        """``POST /v1/sessions/{id}/actions`` - propose one typed action.

        Returns :class:`~axiom_sdk.models.ActionExecuted`,
        :class:`~axiom_sdk.models.ActionDenied` or
        :class:`~axiom_sdk.models.ActionApprovalRequired`. A denied or
        approval-required outcome is a normal result, not an exception.
        """
        if not isinstance(action, Mapping) or not action:
            raise AxiomError(
                "action must be a non-empty mapping in the AXIOM action vocabulary",
                code="invalid_argument",
            )
        path = f"/v1/sessions/{_path_segment(session_id, 'session id')}/actions"
        return action_outcome_from_json(
            self._request("POST", path, json_body=dict(action))
        )

    def get_action(self, operation_id: str) -> Receipt:
        """``GET /v1/actions/{operation_id}`` - fetch a public receipt."""
        path = f"/v1/actions/{_path_segment(operation_id, 'operation id')}"
        return Receipt.from_json(self._request("GET", path))

    def audit(self, after_seq: int = 0, limit: int = 100) -> AuditPage:
        """``GET /v1/audit`` - tenant-scoped, hash-chained audit page."""
        return AuditPage.from_json(
            self._request(
                "GET",
                "/v1/audit",
                params={"after_seq": after_seq, "limit": limit},
            )
        )


class AxiomAdminClient(_BaseClient):
    """Client for the AXIOM administrative plane.

    The admin plane is a separate listener with an independent admin bearer
    token; never reuse the public API token here. Every method represents an
    operator action (approve/reject/revoke/stop/policy/token issuing) and is
    sent at most once.
    """

    def __init__(
        self,
        admin_url: str,
        admin_token: str,
        *,
        timeout: float = DEFAULT_TIMEOUT,
        transport: httpx.BaseTransport | None = None,
    ) -> None:
        super().__init__(admin_url, admin_token, timeout=timeout, transport=transport)

    def status(self) -> AdminStatus:
        """``GET /admin/status`` - broker and gateway status."""
        return AdminStatus.from_json(self._request("GET", "/admin/status"))

    def approve(self, request_id: str) -> ApprovalGranted:
        """``POST /admin/approvals/{id}/approve`` - grant one pending approval."""
        path = f"/admin/approvals/{_path_segment(request_id, 'approval request id')}/approve"
        return ApprovalGranted.from_json(self._request("POST", path))

    def reject(self, request_id: str) -> ApprovalRejected:
        """``POST /admin/approvals/{id}/reject`` - reject one pending approval."""
        path = f"/admin/approvals/{_path_segment(request_id, 'approval request id')}/reject"
        return ApprovalRejected.from_json(self._request("POST", path))

    def revoke_session(self, session_id: str) -> SessionRevoked:
        """``POST /admin/sessions/{id}/revoke`` - revoke a session."""
        path = f"/admin/sessions/{_path_segment(session_id, 'session id')}/revoke"
        return SessionRevoked.from_json(self._request("POST", path))

    def emergency_stop(self) -> EmergencyStop:
        """``POST /admin/stop`` - acknowledge the durable emergency barrier."""
        return EmergencyStop.from_json(self._request("POST", "/admin/stop"))

    def reload_policy(self, policy_toml: str) -> PolicyReload:
        """``POST /admin/policy/reload`` - validate and load a policy document."""
        if not isinstance(policy_toml, str):
            raise AxiomError(
                "policy document must be a string", code="invalid_argument"
            )
        return PolicyReload.from_json(
            self._request(
                "POST", "/admin/policy/reload", json_body={"policy_toml": policy_toml}
            )
        )

    def issue_token(
        self,
        tenant: str,
        principal: str,
        scopes: Sequence[str],
        *,
        trusted_control: bool = False,
    ) -> IssuedToken:
        """``POST /admin/tokens`` - issue a scoped API token (shown once).

        ``trusted_control`` must only be enabled for channels where the
        platform guarantees proposals originate from a trusted human/principal
        and are not influenced by untrusted model/tool content; the gateway
        audits the decision. Grants and approvals still apply unchanged.
        """
        if not isinstance(trusted_control, bool):
            raise AxiomError(
                "trusted_control must be a boolean",
                code="invalid_argument",
            )
        return IssuedToken.from_json(
            self._request(
                "POST",
                "/admin/tokens",
                json_body={
                    "tenant": tenant,
                    "principal": principal,
                    "scopes": list(scopes),
                    "trusted_control": trusted_control,
                },
            )
        )


def client_from_env(*, timeout: float = DEFAULT_TIMEOUT) -> AxiomClient:
    """Build a public API client from ``AXIOM_BASE_URL`` and ``AXIOM_API_TOKEN``."""
    return AxiomClient(
        _env_required(_BASE_URL_ENV),
        _env_required(_API_TOKEN_ENV),
        timeout=timeout,
    )


def admin_client_from_env(*, timeout: float = DEFAULT_TIMEOUT) -> AxiomAdminClient:
    """Build an admin client from ``AXIOM_ADMIN_URL`` and ``AXIOM_ADMIN_TOKEN``."""
    return AxiomAdminClient(
        _env_required(_ADMIN_URL_ENV),
        _env_required(_ADMIN_TOKEN_ENV),
        timeout=timeout,
    )


__all__ = [
    "DEFAULT_TIMEOUT",
    "AxiomAdminClient",
    "AxiomClient",
    "admin_client_from_env",
    "client_from_env",
]
