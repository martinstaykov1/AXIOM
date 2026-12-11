"""Typed exception hierarchy for the AXIOM Python SDK.

Every HTTP failure returned by the gateway is mapped to a typed subclass that
carries the closed machine-readable ``code``, the safe server ``message``, the
gateway ``request_id`` and the HTTP ``status_code``. Failures that never
produced an HTTP response use :class:`AxiomTransportError` (connection failure)
or :class:`AxiomTimeoutError` (client timeout).

Security note: no exception message may contain an API token. The client
redacts the bearer token from server-provided error messages before it builds
an exception, and none of these classes ever stores request headers.
"""

from __future__ import annotations


class AxiomError(Exception):
    """Base class for every error raised by the AXIOM SDK."""

    default_code: str = "axiom_error"

    def __init__(
        self,
        message: str,
        *,
        code: str | None = None,
        request_id: str | None = None,
        status_code: int | None = None,
    ) -> None:
        super().__init__(message)
        self.message = message
        self.code = self.default_code if code is None else code
        self.request_id = request_id
        self.status_code = status_code

    def __str__(self) -> str:
        context = [f"code={self.code}"]
        if self.status_code is not None:
            context.append(f"status={self.status_code}")
        if self.request_id is not None:
            context.append(f"request_id={self.request_id}")
        return f"{self.message} ({', '.join(context)})"

    def __repr__(self) -> str:
        return (
            f"{type(self).__name__}(code={self.code!r}, "
            f"status_code={self.status_code!r}, "
            f"request_id={self.request_id!r}, message={self.message!r})"
        )


class ValidationError(AxiomError):
    """The request was rejected as malformed or unsupported (HTTP 400)."""

    default_code = "validation_error"


class AuthenticationError(AxiomError):
    """The bearer token is missing or invalid (HTTP 401)."""

    default_code = "unauthorized"


class AuthorizationError(AxiomError):
    """The token is valid but lacks the required scope (HTTP 403)."""

    default_code = "forbidden"


class NotFoundError(AxiomError):
    """The requested model, session, receipt or approval does not exist (HTTP 404)."""

    default_code = "not_found"


class ConflictError(AxiomError):
    """Current state prevents the operation, e.g. a revoked session (HTTP 409)."""

    default_code = "conflict"


class PayloadTooLargeError(AxiomError):
    """The request envelope exceeded the configured limit (HTTP 413)."""

    default_code = "payload_too_large"


class RateLimitedError(AxiomError):
    """A quota or pending-approval limit was exhausted (HTTP 429)."""

    default_code = "rate_limited"


class UpstreamError(AxiomError):
    """The model upstream failed; the gateway sanitized the cause (HTTP 502)."""

    default_code = "upstream_error"


class ServiceUnavailableError(AxiomError):
    """A mandatory subsystem failed closed, e.g. the communication guard (HTTP 503)."""

    default_code = "service_unavailable"


class AxiomTransportError(AxiomError):
    """The request failed before an HTTP response was received."""

    default_code = "transport_error"


class AxiomTimeoutError(AxiomTransportError):
    """The request exceeded the configured client timeout."""

    default_code = "timeout"


_ERROR_TYPES: dict[int, type[AxiomError]] = {
    400: ValidationError,
    401: AuthenticationError,
    403: AuthorizationError,
    404: NotFoundError,
    409: ConflictError,
    413: PayloadTooLargeError,
    429: RateLimitedError,
    502: UpstreamError,
    503: ServiceUnavailableError,
}


def error_class_for_status(status_code: int) -> type[AxiomError]:
    """Return the typed error class for an HTTP status code.

    Unmapped statuses (for example an unexpected 3xx redirect, a 500 internal
    error or a 418) fall back to :class:`AxiomError`.
    """
    return _ERROR_TYPES.get(status_code, AxiomError)


def invalid_response(message: str, *, status_code: int | None = None) -> AxiomError:
    """Build the error used for structurally invalid gateway responses."""
    return AxiomError(message, code="invalid_response", status_code=status_code)


__all__ = [
    "AuthenticationError",
    "AuthorizationError",
    "AxiomError",
    "AxiomTimeoutError",
    "AxiomTransportError",
    "ConflictError",
    "NotFoundError",
    "PayloadTooLargeError",
    "RateLimitedError",
    "ServiceUnavailableError",
    "UpstreamError",
    "ValidationError",
]
