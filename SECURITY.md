# Security policy

## Supported versions

Only the latest release is supported with security fixes. AXIOM v1.0 is an
experimental research release: it requires independent review before any
security-critical production deployment. See `docs/LIMITATIONS.md` and
`docs/SECURITY_GUARANTEES.md` for the exact scope of what has — and has not —
been verified.

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub's private
vulnerability reporting for this repository
(Repository → Security → Advisories → "Report a vulnerability"). That is
the preferred channel: it keeps the report confidential, lets the maintainer
coordinate a fix with you, and avoids exposing other users before a patch
exists.

Please do not open a public issue for a suspected vulnerability, and do not
post proof-of-concept exploit material publicly before a fix is available.

When you report, please include:

- the affected version/commit and component (crate, gateway route, SDK),
- a description of the impact (which security property in
  `docs/SECURITY_GUARANTEES.md` it violates, if any),
- reproduction steps or a minimal proof of concept using synthetic data,
- any logs you are comfortable sharing (redact tokens and secrets first —
  never attach real credentials).

You can expect an acknowledgement after triage; timelines depend on severity
and maintainer availability. There is currently no separate security email
address — please use GitHub private vulnerability reporting.

## Scope notes for reporters

- The model is untrusted by design. Reports that a malicious or manipulated
  model output *reaches* the broker are interesting only if the broker then
  performs an unauthorized effect, leaks protected data, or records a false
  receipt — i.e. a violation of the documented invariants.
- Semantic content filtering (STRICT/ASSISTANT guard profiles) is empirical
  and is documented as evadable; a single jailbreak of the semantic guard is
  a known limitation, not by itself a vulnerability in the authorization
  kernel. Reports are most valuable when they show an effect escaping
  deterministic enforcement.
- Use synthetic fixtures only. Do not test against real user data, real
  provider credentials, or third-party systems.

## Handling

Confirmed issues will be fixed in a patch release with an advisory
describing the impact and the corrected behaviour. Credit is given to
reporters who wish to be named.
