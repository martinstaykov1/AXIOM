# AXIOM gateway dashboard

A static, dependency-free operator console for the AXIOM gateway. It reads
gateway state and submits explicit, operator-driven requests to the same
authenticated public and admin HTTP APIs a person could call with `curl`. It
**holds no execution authority**: the deterministic broker remains the only
authority for protected effects.

Everything ships in three files with no build step for the browser, no external
fonts, no CDNs and no network dependencies:

| Path | Role |
| --- | --- |
| `index.html` | Semantic markup, operator forms, CSP meta element |
| `style.css` | Offline styling, light and dark schemes, responsive layout |
| `src/app.ts` | TypeScript source of the console behaviour |
| `app.js` | Compiled ES2020 classic script loaded by the browser |
| `tsconfig.json` | Type-check/compile configuration |
| `tests/static_check.py` | Structural and security static checks (stdlib only) |
| `tests/mock_gateway.py` | Canned local gateway for browser smoke tests (not shipped) |

## Serving and gateway wiring

The gateway is expected to serve, from the public and/or admin listener:

```
GET /dashboard/           -> dashboard/index.html
GET /dashboard/app.js     -> dashboard/app.js
GET /dashboard/style.css  -> dashboard/style.css
```

Assets are referenced relatively (`app.js`, `style.css`), so the page must be
opened with the trailing slash (`/dashboard/`). Nothing else under `dashboard/`
may be served: `src/` and `tests/` are development-only.

Recommended response headers when wiring the static routes:

- `Content-Security-Policy` (the page also ships a meta CSP; a header wins and
  should keep `default-src 'none'`, `script-src 'self'`, `style-src 'self'`)
- `Cache-Control: no-store` (the page carries no secrets but must not be stale)
- `X-Content-Type-Options: nosniff`
- `Referrer-Policy: no-referrer`
- `X-Frame-Options: DENY` (or CSP `frame-ancestors 'none'`; `frame-ancestors`
  is ignored in a `<meta>` CSP, so it belongs in the header)

Correct content types: `text/html; charset=utf-8`, `text/javascript;
charset=utf-8`, `text/css; charset=utf-8`.

### Cross-listener caveat (UNVERIFIED until wired)

Public and admin planes are separate listeners with separate credentials. The
page lets the operator set both base URLs and defaults both to its own origin.
When the page is served by the public listener and the admin base URL points at
the admin listener, the browser makes a **cross-origin** request. The gateway
currently sends no CORS headers, so such calls will fail in the browser with a
network error even though the same request works from `curl`. Until the gateway
wiring addresses this, the page is fully usable only against endpoints that are
same-origin with it. Options, in order of preference:

1. serve `/dashboard/` on both listeners and add a narrow CORS policy that only
   allows the dashboard origin, `Authorization` and `Content-Type` headers, and
   `GET`/`POST` methods; or
2. put both listeners behind a same-origin reverse proxy; or
3. accept the limitation and operate the admin plane through `curl`/CLI.

This is a known, honest limitation: the UI itself is complete, but real
end-to-end integration with a live gateway is **UNVERIFIED** in this checkout
(no running gateway was available; behaviour was verified against
`tests/mock_gateway.py`).

## Security model

**No embedded secrets.** `index.html` contains no tokens, bearer strings, keys or
gateway URLs; the static checker enforces this.

**Runtime tokens.** The operator pastes the scoped API token and the separate
admin token. They are kept only in `sessionStorage` for the current tab, under
`axiom.dashboard.api-token.v1` and `axiom.dashboard.admin-token.v1`, and are
removed by the "Forget tokens" button or when the tab closes. They are never
placed in URLs, localStorage, cookies, server-side state or rendered text.

**Token storage tradeoff.** `sessionStorage` is readable by any script running
on the same origin. The page loads only its own `app.js`, forbids inline and
third-party scripts via CSP, and renders every server-derived value with
`textContent`/`createElement` (no `innerHTML`, `document.write`, `eval`,
`new Function`). The residual risk is a script on the gateway origin itself,
which session storage cannot defend against; the alternative (entering the token
every request) was judged worse for a monitoring console. Tokens are not
persisted server-side by this page.

**Request hygiene.** Requests use `fetch` with:
`credentials: "omit"` (no cookies), `cache: "no-store"`,
`redirect: "error"` (no token forwarding on redirects),
`referrerPolicy: "no-referrer"`, a 12 s timeout via `AbortController`, and the
bearer token only in the `Authorization` header.

**Origin discipline.** Base URLs must be absolute `http`/`https` URLs without
embedded credentials, query strings or fragments. Every request URL is built
against the configured base and checked to stay on that origin; arbitrary hosts
and non-HTTP schemes are refused. No automatic requests are made on page load.

**Content security policy.** The meta CSP is
`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self';
font-src 'self'; connect-src http: https:; base-uri 'none'; form-action 'none';
object-src 'none'`. `connect-src` is intentionally broad because the operator
chooses the gateway origins at runtime; once topology is fixed, the lead should
send a stricter CSP header (or same-origin deployment makes `'self'` enough).

**No automation of authority.** The page never approves, rejects, revokes or
stops on its own. Approval always needs a human clicking in the admin section;
emergency stop additionally requires typing exactly `STOP` before the button
enables. Health polling exists only behind a toggle that defaults to off (one
unauthenticated `GET /healthz` every 5 s while enabled). All other reads are
manual refresh buttons.

## What the dashboard cannot do

- grant capabilities, create authority, or approve its own proposals;
- bypass the broker or policy kernel; the UI only transports typed actions;
- read capability ids, approval bindings or idempotency keys (public receipts
  deliberately omit authority records);
- list pending approvals (the admin API exposes only a count in
  `/admin/status`; the page accepts an approval request id from an
  `approval_required` outcome);
- reload policy or issue API tokens (both admin endpoints exist but are
  deliberately not exposed here; use the CLI/`curl` with the admin credential);
- undo a committed effect, retry an uncertain receipt, or undo an emergency
  stop (a restart is a separate operator action);
- see another tenant's or principal's data (the gateway enforces this);
- render an audit chain verifier (the table shows the recorded hash and
  truncated identifiers with full values on hover; chain verification is the
  broker's job, not the page's).

## Error handling and display

Errors are rendered as text from the gateway's closed error envelope
`{"error":{"code","message","request_id"}}`: a readable explanation for known
codes, the machine code, HTTP status and **request_id** are shown. Network
failures, timeouts, local validation failures and malformed responses are
distinguished. Every server value (receipt fields, audit fields, model routes,
error messages) is inserted with `textContent`; raw JSON is available only in a
collapsed `<details>` block as text, truncated defensively.

## Browser support

Modern evergreen Chrome, Edge, Firefox and Safari are expected (ES2020,
`fetch`, `AbortController`, `sessionStorage`, CSS custom properties and
`prefers-color-scheme`). Internet Explorer is unsupported. Only system fonts are
used (`Bahnschrift` for readouts when present, with a system stack otherwise), so
there are no font downloads. Verified in Chromium only; Firefox and Safari are
UNTESTED. Reduced-motion preferences are respected (the only transitions are
button colour changes and they are disabled under
`prefers-reduced-motion: reduce`).

## Build

`app.js` is committed compiled output; do not hand-edit it. From the repository
root:

```powershell
npx tsc -p dashboard            # type-check and emit dashboard/app.js
npx tsc -p dashboard --noEmit   # type-check only
node --check dashboard/app.js   # syntax check the browser artifact
```

`tsconfig.json` targets ES2020 with `strict`, uses `rootDir: "src"` and
`outDir: "."`, and emits a classic (non-module) script. TypeScript 7 removed the
old `outFile` option, hence the directory layout. The compiler is not a runtime
dependency; if it is unavailable, `app.js` can be regenerated by hand only with
care, and it must stay equivalent to `src/app.ts` (the static checker verifies
the security-relevant patterns in both files).

## Testing

```powershell
# Structural/security checks (HTML assets, inline handlers, CSP, sinks, ids)
python dashboard/tests/static_check.py

# Browser smoke test against a canned gateway (not part of the product)
python dashboard/tests/mock_gateway.py --port 8765
# then open http://127.0.0.1:8765/dashboard/
```

The mock accepts `api-token` on the public plane and `admin-token` on the admin
plane; any other bearer token returns the gateway's 401 envelope. It exercises
`executed` (succeeded and uncertain), `denied` and `approval_required`
outcomes, audit paging, model routes, admin status, approve/reject, revoke and
stop.

### Results captured in this environment (2026-12-12)

- `node --version` → `v24.19.0`; `npx tsc --version` → `Version 7.0.2`;
  `python --version` → `Python 3.12.10`.
- `npx tsc -p dashboard` → exit 0; `npx tsc -p dashboard --noEmit` → exit 0.
- `node --check dashboard/app.js` → exit 0.
- `python dashboard/tests/static_check.py` → `STATIC CHECK PASSED (70 checks)`.
- Playwright (Chromium via MCP) against `tests/mock_gateway.py`, reviewed at
  1440x900, 390x844, light and dark:
  - clean page load issues exactly 3 requests (document, `style.css`,
    `app.js`) and 0 console errors — no automatic API calls;
  - health, admin status, model routes, session creation, action proposal
    (executed / denied / approval-required / uncertain), receipt lookup, audit
    paging (`[1,2] → [3,4] → [5] → empty`), approval, revoke and typed-`STOP`
    stop all behaved correctly;
  - stop button was disabled until exactly `STOP` was typed;
  - a deliberately wrong token produced the 401 envelope with
    `code`, `HTTP 401` and the `request_id` rendered as text;
  - "Forget tokens" cleared both sessionStorage keys and the fields, and a
    reload restored nothing;
  - no horizontal page overflow at 390 px (the audit table scrolls inside its
    own wrapper);
  - the only console error in the whole session was the browser's own network
    log for the deliberately induced 401 response, not a script error.

### Untested / blocked

- Real Rust gateway end-to-end serving of `/dashboard/`: **UNVERIFIED** (wiring
  is owned by the gateway workstream; the page was exercised against the mock).
- Cross-origin admin calls / CORS: **BLOCKED** until the gateway sends CORS
  headers or both planes are same-origin with the page.
- Firefox/Safari rendering: **UNTESTED**.
- `sessionStorage` token exposure via a compromised same-origin script:
  residual risk documented above, not mitigated by the page.

## Wiring status in AXIOM (Round 6)

The Rust gateway now serves the three assets from `crates/axiom-gateway` at
`/dashboard/`, `/dashboard/app.js` and `/dashboard/style.css` (with
`/dashboard` → `/dashboard/`), embedding them in the binary and attaching a
strict CSP, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
`X-Frame-Options: DENY` and `Cache-Control: no-store`. The admin listener has a
narrow CORS policy for the configured loopback dashboard origins (GET/POST,
`Authorization`+`Content-Type`, no credentials), so the admin panel works from
the browser when the dashboard is served on the public listener. `src/` and
`tests/` are not served. Browser end-to-end against the Rust-served dashboard
is still UNVERIFIED until the CLI `serve` wiring lands (it was verified against
the mock gateway).
