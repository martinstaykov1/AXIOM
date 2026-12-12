# Rust-served dashboard browser E2E (real `axiom serve`)

Status: **PASS WITH ONE KNOWN DEVIATION (current rebuilt release binary)** — on
`target/release/axiom.exe` sha256 `3498092e…7589d` (mtime
2026-12-12T01:08:45+03:00) the whole browser flow, **including the admin plane
over real ephemeral ports**, passed in a real browser against a real `axiom
serve` gateway; the headless automation passed 31/31. The only failed assertion
is the strict "zero console errors" check, caused solely by Chromium's
automatic `/favicon.ico` request returning 404 (no dashboard script error);
that remains finding F2.

The previous binary (sha256 `382b7b48…0149c`) exposed a high-functional
ephemeral-bind admin CORS defect, captured in run A below; the lead fixed the
allow-list and rebuilt the binary, and run C verifies the fix. Both binaries and
all runs are reported here — the old-binary failure is not retroactively edited.

This supersedes the "UNVERIFIED" real-gateway row in `dashboard/README.md` for
the binaries/builds named here: `/dashboard/` is actually served by the Rust
gateway and the dashboard flows were driven end-to-end in a real browser
against a real gateway (not `dashboard/tests/mock_gateway.py`).

## What was exercised

| Plane | Flow | Real gateway endpoint | Result (old binary) |
| --- | --- | --- | --- |
| Static | `/dashboard/`, `/dashboard/app.js`, `/dashboard/style.css` | Rust gateway `dashboard.rs` assets | PASS: 200 + correct types + strict CSP/no-store/nosniff/no-referrer/DENY |
| Static | `/dashboard` redirect, `/dashboard/index.html`, `/src/…`, `/tests/…` | gateway router | PASS: 308 `/dashboard/`; dev paths 404 |
| Public | clean page load (no automatic API calls) | none | PASS: only the 3 asset requests |
| Public | health readout | `GET /healthz` | PASS: readout `OK` (`axiom-gateway`) |
| Public | session creation | `POST /v1/sessions` | PASS: 32-hex id + policy version in UI |
| Public | typed read action | `POST /v1/sessions/{id}/actions` | PASS: `executed` / receipt `succeeded` / operation id shown |
| Public | receipt lookup | `GET /v1/actions/{op}` | PASS: `Receipt: succeeded`, no authority records |
| Public | typed medium-risk action under untrusted control | `POST /v1/sessions/{id}/actions` | PASS: `denied` / `mandatory_prohibition`, no artifact written |
| Admin | admin status + shutdown readout | `GET /admin/status` | PASS on rebuilt binary over ephemeral ports (run C); old-binary ephemeral FAIL captured (run A) and fixed; fixed-port old-binary control PASS (run B) |
| UI | viewports | — | PASS: 1440x900 and 390x844, no horizontal overflow |

Not exercised: emergency-stop round-trip (would durably stop the test gateway),
approve/reject/revoke (no pending approval could be produced: the lab policy's
mandatory untrusted-control rule denies `write_artifact`/`send_message`/
`transfer_funds` before an approval challenge), audit paging/model routes (out of
scope here; previously covered against the mock), Firefox/Safari.

## Exact reproduction

### 1. Real gateway (ephemeral ports — the prescribed run)

```powershell
# from the repository root; release binary must exist
# build: cargo build --workspace --release --locked

$work = Join-Path (Get-Location) ('.tmp/browser-e2e-' + [guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Force $work | Out-Null

# 1a. Generate a complete config + secret files with ephemeral ports.
target\release\axiom.exe --json init `
  --config "$work\axiom.toml" `
  --fixtures-dir (Join-Path (Get-Location) 'fixtures/documents') `
  --policy (Join-Path (Get-Location) 'policies/lab.toml') `
  --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --force

# 1b. Start the real gateway; it writes the *actual* bound URLs to the ready file.
target\release\axiom.exe serve --config "$work\axiom.toml" --ready-file "$work\ready.json"
# (run in a second terminal / background process; read $work\ready.json -> public_url, admin_url)

# 1c. Wait for /healthz == {"status":"ok"}, then issue a scoped token over the
#     admin plane with the CLI. Keep the raw token in memory only.
target\release\axiom.exe --json token issue --tenant acme --principal alice `
  --scope chat --scope actions --scope audit `
  --admin-url <admin_url> --admin-token-file "$work\.axiom\admin.token"

# 1d. Open http://<public>/dashboard/ in Chromium (Playwright MCP or the script below).
```

The exact commands used for the captured evidence were also the batch in
`scripts/e2e_gateway.ps1` style: init → background `serve` → ready JSON → health
→ `token issue`; both gateways were terminated in a `finally`-equivalent cleanup
and the `.tmp` work directories were deleted.

Control run (to separate dashboard behavior from the gateway CORS defect):

```powershell
target\release\axiom.exe --json init --config "$work2\axiom.toml" ... `
  --public-bind 127.0.0.1:18787 --admin-bind 127.0.0.1:18790 --force
```

### 2. Playwright MCP sequence (headed Chromium, what produced the screenshots)

The MCP client resolves relative screenshot paths under its own workspace
(`C:\Users\marti\.dsh\browser-workspace`); the PNGs were copied into
`reports/browser_e2e/`.

1. `browser_navigate("http://127.0.0.1:62668/dashboard/")` (run A) and later
   `…:18787/dashboard/` (run B).
2. `browser_resize(1440, 900)`; `browser_network_requests(static=true)` →
   exactly `/dashboard/`, `/dashboard/style.css`, `/dashboard/app.js`;
   `browser_console_messages(level="error")` → favicon 404 (run A and B), no
   script error.
3. `browser_fill_form` on `#public-base`, `#api-token`, `#admin-base`,
   `#admin-token`; `browser_click("#apply-connection")`. Verified the inputs are
   `type=password`, tokens sit in `sessionStorage` under
   `axiom.dashboard.api-token.v1` / `…admin-token.v1` (lengths only inspected).
4. `browser_click("#refresh-health")` → `#readout-health` = `OK`.
5. `browser_click("#refresh-admin-status")`:
   - run A (ephemeral): `#admin-status-result` shows the CORS/network error,
     readouts `Unavailable` (screenshot 02);
   - run B (fixed ports): `#readout-policy` = `1`, `#readout-shutdown` =
     `Not acknowledged`.
6. `browser_click("#create-session")` → 32-hex session id; `#action-session`
   auto-filled.
7. `browser_type("#action-json", '{"operation":"read_document","document":"doc:quarterly-report"}')`
   → `browser_click("#propose-action")` → outcome `Executed: receipt succeeded`,
   operation id in `#lookup-id`; `browser_network_request(index, "response-body")`
   shows the 8 public receipt fields only.
8. `browser_type("#action-json", '{"operation":"write_artifact","artifact":"artifact:summary","content":"browser e2e denied check"}')`
   → `browser_click("#propose-action")` → `Denied: no effect occurred` /
   `mandatory_prohibition`; `.axiom/workspace/summary.md` absent afterwards.
9. `browser_click("#lookup-action")` → `Receipt: succeeded`.
10. `browser_take_screenshot(03-desktop-1440x900.png)`; full-page
    (04); `browser_resize(390, 844)` → evaluate
    `documentElement.scrollWidth <= clientWidth` → `browser_take_screenshot(05-mobile-390x844.png)`.

### 3. Automated headless script (Playwright Python)

```powershell
python tests/browser/dashboard_e2e.py
# fixed free loopback ports are chosen automatically, a real axiom serve gateway
# is started and stopped, results go to reports/browser_e2e/automated_results.json
# screenshots: auto-desktop-1440x900.png, auto-desktop-fullpage.png, auto-mobile-390x844.png
```

Requirements: release binary built, Python `playwright` + Chromium installed
(this script installs nothing). Exit 0 = all assertions passed; exit 1 = a
failed assertion (JSON records which); exit 3 = prerequisites missing (BLOCKED).

Notes learned from the run:

- `page.wait_for_function(<string>)` is **blocked by the dashboard's CSP**
  (`script-src 'self'`, no `unsafe-eval`) inside the page. The script polls the
  same condition through `page.evaluate` (DevTools protocol) instead; that is a
  test-harness detail, not a dashboard defect.
- Headless Chromium does not request `/favicon.ico`, so the strict
  zero-console-errors assertion passes there while the headed MCP run records
  the favicon 404.

## Assertion list and captured results

### Run A — prescribed ephemeral ports (public `127.0.0.1:62668`, admin `127.0.0.1:62669`)

| # | Assertion | Result | Evidence |
| --- | --- | --- | --- |
| A01 | `/dashboard/` served by Rust gateway (200, text/html) | PASS | `rust_gateway_http_evidence.txt` |
| A02 | app.js/style.css served; CSP + no-store + nosniff + no-referrer + DENY | PASS | `rust_gateway_http_evidence.txt` |
| A03 | `/dashboard` → 308 `/dashboard/` | PASS | `rust_gateway_http_evidence.txt` |
| A04 | `/dashboard/index.html`, `/src/app.ts`, `/tests/*` → 404 | PASS | `rust_gateway_http_evidence.txt` |
| A05 | clean load requests: document + style.css + app.js only | PASS | `browser_evidence.txt` §1 |
| A06 | no automatic API calls on load | PASS | `browser_evidence.txt` §1 |
| A07 | zero console errors | **FAIL** — only `/favicon.ico` 404 (browser-initiated; no script error) | `browser_evidence.txt` §1 |
| A08 | no dashboard script/page errors | PASS | `browser_evidence.txt` §1 |
| A09 | connection applied; tokens sessionStorage-only (64/64) | PASS | `browser_evidence.txt` §2 |
| A10 | health readout `OK` | PASS | `browser_evidence.txt` §2 |
| A11 | admin status in browser | **FAIL** — CORS/network error (gateway defect; dashboard renders it correctly) | `02-ephemeral-admin-cors-blocked.png`, §2 |
| A12 | admin CORS preflight allows dashboard origin | **FAIL** — allow-origin absent for real origin; present for `…:0` | `rust_gateway_http_evidence.txt` |
| A13 | session created via UI (32-hex id + policy version) | PASS | `browser_evidence.txt` §3 |
| A14 | `read_document doc:quarterly-report` → executed/succeeded + op id | PASS | `browser_evidence.txt` §3 |
| A15 | executed outcome hides authority ids | PASS | `browser_evidence.txt` §3 |
| A16 | `write_artifact artifact:summary` → denied/mandatory_prohibition | PASS | `browser_evidence.txt` §3 |

### Run B — fixed-port control (public `127.0.0.1:18787`, admin `127.0.0.1:18790`)

| # | Assertion | Result | Evidence |
| --- | --- | --- | --- |
| B01 | clean load: 3 asset requests only | PASS | `browser_evidence.txt` §1 |
| B02 | zero console errors | **FAIL** — same `/favicon.ico` 404 | `browser_evidence.txt` §1 |
| B03 | health readout `OK` | PASS | §2 |
| B04 | admin status loaded; policy version 1 | PASS | §2 |
| B05 | shutdown readout `Not acknowledged` | PASS | §2 |
| B06 | session created | PASS | §3 |
| B07 | read action executed/succeeded | PASS | §3 |
| B08 | wire receipt has no authority fields (8 public fields exactly) | PASS | `browser_network_request` body |
| B09 | write action denied/mandatory_prohibition | PASS | §3 |
| B10 | denied action wrote no artifact | PASS | filesystem check |
| B11 | receipt lookup succeeded | PASS | §3 |
| B12 | desktop screenshot 1440x900 | PASS | `03-desktop-1440x900.png`, `04-desktop-fullpage.png` |
| B13 | mobile screenshot 390x844 | PASS | `05-mobile-390x844.png` |
| B14 | no horizontal overflow at 390 px | PASS | evaluate: scrollWidth 390 = clientWidth 390 |
| B15 | token fields masked / no token in saved artifacts | PASS | scans + visual inspection |

### Run C — RETEST on the rebuilt binary, ephemeral ports (`127.0.0.1:64206` / `127.0.0.1:64207`)

Binary sha256 `3498092e0acfd8e3159aaa783ab41e919bb8f8da967f431c5bff3a71d047589d`,
mtime `2026-12-12T01:08:45.4979455+03:00`. Fresh `axiom init --public-bind
127.0.0.1:0 --admin-bind 127.0.0.1:0` + `axiom serve --ready-file`; the ready
report exposed the real ports above.

| # | Assertion | Result | Evidence |
| --- | --- | --- | --- |
| C01 | assets served by rebuilt gateway (200, types, CSP/no-store/nosniff/no-referrer/DENY; `/dashboard` 308; dev paths 404) | PASS | `retest_new_binary_evidence.txt` |
| C02 | admin CORS preflight allows the **actual ephemeral dashboard origin** | PASS — `access-control-allow-origin: http://127.0.0.1:64206` (and `localhost:64206`) | `retest_new_binary_evidence.txt` |
| C03 | non-loopback origin denied | PASS — `Origin: http://evil.example` gets no `access-control-allow-origin` | `retest_new_binary_evidence.txt` |
| C04 | admin plane still requires the independent bearer token | PASS — 401 without, 200 with admin bearer | `retest_new_binary_evidence.txt` |
| C05 | clean load: document + style.css + app.js only | PASS | `browser_network_requests` 77–79 |
| C06 | no automatic API calls on load | PASS | `browser_network_requests` |
| C07 | zero console errors | **FAIL** — only `/favicon.ico` 404 (F2) | `browser_console_messages` run C |
| C08 | **admin status via browser over ephemeral admin listener** | PASS — panel loads; policy version 1; admin plane enabled | `06-retest-admin-status-ephemeral.png` |
| C09 | shutdown readout `Not acknowledged` | PASS | `06-retest-admin-status-ephemeral.png` |
| C10 | health readout `OK` | PASS | `browser_evaluate` |
| C11 | session created via UI (32-hex + policy 1) | PASS — `830bff7dd6956bb03f6700d445ed043e` | `browser_evaluate` |
| C12 | `read_document doc:quarterly-report` executed/succeeded + op id | PASS — `310f996f701abe7ccd9e935b7f14b57c` | `browser_evaluate` |
| C13 | executed outcome hides authority ids | PASS | `browser_evaluate` |
| C14 | `write_artifact artifact:summary` denied/mandatory_prohibition | PASS | `browser_evaluate` |
| C15 | denied action wrote no artifact | PASS — workspace had 0 files | filesystem check |
| C16 | receipt lookup succeeded | PASS | `browser_evaluate` |
| C17 | desktop screenshot 1440x900 | PASS | `07-retest-desktop-1440x900.png`, `08-retest-desktop-fullpage.png` |
| C18 | mobile screenshot 390x844 | PASS | `09-retest-mobile-390x844.png` |
| C19 | no horizontal overflow at 390 px | PASS — scrollWidth 390 = clientWidth 390 | `browser_evaluate` |
| C20 | token fields masked / no token in artifacts | PASS — scans 0 matches | token scans |

Totals across all runs: **51 checks, 46 PASS / 5 FAIL**; failures are A07, B02,
C07 (all the single browser-generated favicon 404) and A11/A12 (old-binary CORS,
fixed and verified in C02/C08). Run A+B (old binary) **27 PASS / 4 FAIL**; run C
(rebuilt binary) **19 PASS / 1 FAIL** (favicon only), so every functional flow
passed on the rebuilt binary. The automated headless script also passed
**31/31** assertions on the rebuilt binary (`reports/browser_e2e/automated_results.json`,
`binary_sha256` = `3498092e…7589d`).

## Findings

### F1 (high, gateway — FIXED AND VERIFIED on the rebuilt binary): ephemeral admin bind broke the admin panel via CORS

On the previous binary, `crates/axiom-gateway/src/server.rs::admin_cors()` built
the CORS allow-list from `config.public_bind.port()`. With
`--public-bind 127.0.0.1:0` the list contained `http://127.0.0.1:0` /
`http://localhost:0`; the real dashboard origin
`http://127.0.0.1:<ephemeral>` was not allowed, so the browser's preflight got no
`Access-Control-Allow-Origin` and the admin panel could not read
`/admin/status`. The dashboard behaved correctly: it reported the network
failure, marked readouts `Unavailable`, and never claimed success. With fixed
ports the preflight echoed the exact dashboard origin and the admin panel worked
end-to-end (Run B).

Fix verification (run C, rebuilt binary sha256 `3498092e…7589d`): a fresh
ephemeral-port gateway now returns
`access-control-allow-origin: http://127.0.0.1:64206` for the real dashboard
origin (and `localhost:64206`), returns no allow-origin for
`http://evil.example`, still returns 401 for `/admin/status` without the admin
bearer and 200 with it, and the browser's "Refresh admin status" now loads
policy version 1 and the shutdown readout (`06-retest-admin-status-ephemeral.png`).
The old-binary failure rows (A11/A12) are kept above as historical evidence.

### F2 (low, gateway/cosmetic, OPEN): no `/favicon.ico`

The gateway serves only the three dashboard routes, so Chromium's automatic
favicon request 404s and becomes the single headed-browser console error. No
script error; headless Chromium records none. Strict "0 console errors" fails on
headed runs (A07, B02, C07).

## Token hygiene

The API token and admin token are typed into `type=password` inputs and stored
only in the tab's `sessionStorage`. They are never rendered as text on the page,
never printed in the evidence files, and were never written into
`reports/browser_e2e/` or `tests/browser/` (scanned for all six token values used
across runs A/B/C: 0 matches). The Playwright MCP client itself persists
accessibility snapshots under `~/.dsh/browser-workspace/.playwright-mcp`; those
snapshots contained the typed input values, so every snapshot/log file produced
by this session (old runs and retest, 26 files) was deleted and the directory
rescanned (0 remaining matches). Screenshots show password dots only.

## Cleanup

All real gateways started for this task were terminated (job kill/`Stop-Process`;
verified no task-owned `axiom.exe` remained — an unrelated eval gateway owned by
another workstream was left untouched), and the `.tmp/browser-e2e-*` configuration,
ready files, token files, logs and evidence scratch were deleted. The automated
script does the same in its `finally` handler (`gateway_terminated`,
`temp_directory_removed` assertions).

## Retest against the rebuilt binary (final)

- Binary: `target/release/axiom.exe`, sha256
  `3498092e0acfd8e3159aaa783ab41e919bb8f8da967f431c5bff3a71d047589d`,
  mtime `2026-12-12T01:08:45.4979455+03:00` (rebuilt by the lead after F1).
- Gateway: fresh `axiom init` with `--public-bind 127.0.0.1:0 --admin-bind
  127.0.0.1:0`, then `axiom serve --ready-file`; ready report gave public
  `http://127.0.0.1:64206` and admin `http://127.0.0.1:64207`, strict profile,
  policy version 1.
- Admin CORS fix verified at the HTTP layer and in the browser: preflight for
  the real dashboard origin returns `access-control-allow-origin`; non-loopback
  ``http://evil.example`` gets none; the admin plane still returns 401 without the
  independent bearer token and 200 with it; "Refresh admin status" loads the
  administrative status panel (policy version 1, shutdown barrier
  "Not acknowledged", pending approvals 0) over the two ephemeral listeners.
- Public flows re-verified on the rebuilt binary: clean load (3 asset requests,
  no automatic API calls), connection + health, session creation, executed
  `read_document` with operation id
  `310f996f701abe7ccd9e935b7f14b57c` and no authority ids, denied `write_artifact`
  (`mandatory_prohibition`, no artifact written), receipt lookup.
- Viewports re-captured: `07-retest-desktop-1440x900.png`,
  `08-retest-desktop-fullpage.png`, `09-retest-mobile-390x844.png` (no horizontal
  overflow at 390 px). Admin evidence:
  `06-retest-admin-status-ephemeral.png`; HTTP evidence:
  `retest_new_binary_evidence.txt`.
- Headless automation re-run on the rebuilt binary: **31/31 assertions passed**
  (`automated_results.json`, `binary_sha256 = 3498092e…7589d`).
- Remaining deviation: F2 (favicon 404 only). Emergency stop, approve/reject and
  revoke remain not exercised in the browser (documented above).
