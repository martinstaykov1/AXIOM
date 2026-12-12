#!/usr/bin/env python3
"""Headless browser E2E for the Rust-served AXIOM dashboard.

This script exercises the dashboard that the real `axiom` release binary serves
from `GET /dashboard/` against a real `axiom serve` gateway (no mock gateway).
It drives Chromium through Playwright Python, asserts the operator flows, and
writes screenshots plus a JSON result summary.

What it does:
  1. picks two free loopback ports and runs `axiom init` with fixed ports;
  2. starts `axiom serve --config ... --ready-file ...` and waits for /healthz;
  3. issues a scoped API token over the admin plane with `axiom token issue`
     (the raw token is kept in memory only, never printed or written to disk);
  4. loads http://127.0.0.1:<public>/dashboard/ in headless Chromium and checks
     a clean load (document + style.css + app.js, no automatic API calls);
  5. enters the public/base URLs and both tokens, checks health and admin status;
  6. creates a session, proposes an authorized `read_document` action (expects
     an executed/succeeded receipt with an operation id and no authority ids),
     then proposes a `write_artifact` action (expects `denied` /
     `mandatory_prohibition`) and checks that no artifact was written;
  7. looks the receipt up and reads back its status;
  8. screenshots 1440x900 desktop and 390x844 mobile viewports;
  9. always terminates the gateway and deletes its temporary directory.

Requirements (preinstalled; this script installs nothing):
  * release binary: target/release/axiom.exe (Windows) or axiom (Linux/macOS),
    built with `cargo build --workspace --release --locked`;
  * Python 3.9+ with the `playwright` package and a Chromium build
    (`python -m playwright --version` works; browsers were installed by the
    operator, not by this script).

Usage:
  python tests/browser/dashboard_e2e.py [--repo-root <path>] [--headed]

Exit codes: 0 = every assertion passed; 1 = at least one assertion failed or the
gateway/browser could not be exercised (the JSON summary records which);
3 = prerequisites missing (BLOCKED, nothing was weakened or skipped silently).

Known deviation recorded by this script: Chromium automatically requests
/favicon.ico; the Rust gateway serves no favicon, so the browser console records
one 404 for it. The strict "zero console errors" assertion therefore fails while
the "no dashboard script errors" assertion passes. This is reported as a
deviation, never hidden. The dashboard has no inline handlers and made no
automatic API request on load.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

SESSION_RE = re.compile(r"^[0-9a-f]{32}$")
EXECUTED_JSON = '{"operation":"read_document","document":"doc:quarterly-report"}'
DENIED_JSON = '{"operation":"write_artifact","artifact":"artifact:summary","content":"browser e2e denied check"}'


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def free_port_pair() -> tuple[int, int]:
    first = free_port()
    second = free_port()
    while second == first:
        second = free_port()
    return first, second


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def http_health(url: str, deadline: float) -> None:
    last = None
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=2) as response:
                body = json.loads(response.read().decode("utf-8"))
            if body.get("status") == "ok":
                return
            last = body
        except (urllib.error.URLError, OSError, ValueError) as error:  # noqa: PERF203
            last = error
        time.sleep(0.2)
    raise RuntimeError(f"gateway health did not become ready: {last}")


def wait_for_js(page, expression: str, timeout: float = 15.0) -> None:
    """Poll a JavaScript expression through the DevTools protocol.

    ``Page.wait_for_function`` injects a script that is subject to the
    dashboard's strict CSP (``script-src 'self'``, no ``unsafe-eval``), which
    Chromium rejects. ``page.evaluate`` goes through the DevTools protocol and is
    not blocked by the page CSP, so the same condition is polled from Python.
    """
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        try:
            if page.evaluate(expression):
                return
        except Exception as error:  # noqa: BLE001 - page may still be rendering
            last = error
        time.sleep(0.1)
    raise RuntimeError(f"timed out waiting for: {expression} (last error: {last})")


def wait_for_file(path: Path, deadline: float) -> dict:
    while time.time() < deadline:
        if path.exists():
            try:
                return json.loads(path.read_text(encoding="utf-8"))
            except ValueError:  # file being written
                pass
        time.sleep(0.2)
    raise RuntimeError(f"ready file was not written in time: {path}")


def run_checked(argv: list[str], cwd: Path) -> subprocess.CompletedProcess:
    completed = subprocess.run(
        argv, cwd=str(cwd), capture_output=True, text=True, timeout=120, check=False
    )
    if completed.returncode != 0:
        raise RuntimeError(
            f"command failed ({completed.returncode}): {' '.join(argv)} :: "
            f"{completed.stderr.strip()[:400]}"
        )
    return completed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--repo-root",
        default=str(Path(__file__).resolve().parents[2]),
        help="AXIOM repository root (default: two levels above this script)",
    )
    parser.add_argument(
        "--headed", action="store_true", help="run Chromium headed (default headless)"
    )
    args = parser.parse_args()

    repo_root = Path(args.repo_root).resolve()
    results_dir = repo_root / "reports" / "browser_e2e"
    results_dir.mkdir(parents=True, exist_ok=True)
    exe = repo_root / "target" / "release" / ("axiom.exe" if sys.platform == "win32" else "axiom")
    fixtures = repo_root / "fixtures" / "documents"
    policy = repo_root / "policies" / "lab.toml"

    checks: list[dict] = []
    started = time.time()

    def check(name: str, ok: bool, detail: str = "") -> bool:
        checks.append({"name": name, "ok": bool(ok), "detail": str(detail)[:2000]})
        print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" -- {detail}" if detail else ""))
        return ok

    def blocked(reason: str) -> int:
        print(f"BLOCKED: {reason}")
        return 3

    if not exe.is_file():
        return blocked(
            f"release binary not built at {exe}; run cargo build --workspace --release --locked"
        )
    if not fixtures.is_dir() or not policy.is_file():
        return blocked(f"fixtures/policy missing: {fixtures} {policy}")
    try:
        import playwright  # noqa: F401
        from playwright.sync_api import sync_playwright
    except ImportError as error:
        return blocked(f"python playwright unavailable ({error}); no packages were installed")

    tmp_root = repo_root / ".tmp"
    tmp_root.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="browser-e2e-py-", dir=str(tmp_root)))
    config = work / "axiom.toml"
    ready = work / "ready.json"
    server_log = work / "server.log"
    admin_token_file = work / ".axiom" / "admin.token"
    public_port, admin_port = free_port_pair()
    public_url = f"http://127.0.0.1:{public_port}"
    admin_url = f"http://127.0.0.1:{admin_port}"
    server: subprocess.Popen | None = None
    screenshots: list[str] = []
    console_errors: list[dict] = []
    page_errors: list[str] = []
    initial_requests: list[str] = []
    executed_wire: dict = {}
    denied_wire: dict = {}
    policy_version = ""
    binary_sha = ""
    dev_note = ""

    try:
        binary_sha = sha256_file(exe)
        run_checked(
            [
                str(exe),
                "--json",
                "init",
                "--config",
                str(config),
                "--fixtures-dir",
                str(fixtures),
                "--policy",
                str(policy),
                "--public-bind",
                f"127.0.0.1:{public_port}",
                "--admin-bind",
                f"127.0.0.1:{admin_port}",
                "--force",
            ],
            repo_root,
        )
        check("gateway_initialized", True, f"public_bind=127.0.0.1:{public_port} admin_bind=127.0.0.1:{admin_port}")
        with server_log.open("w", encoding="utf-8") as log_handle:
            server = subprocess.Popen(
                [
                    str(exe),
                    "serve",
                    "--config",
                    str(config),
                    "--ready-file",
                    str(ready),
                ],
                cwd=str(repo_root),
                stdout=log_handle,
                stderr=subprocess.STDOUT,
            )
        report = wait_for_file(ready, time.time() + 45)
        if report.get("public_url") != public_url or report.get("admin_url") != admin_url:
            raise RuntimeError(
                f"ready report URL mismatch: {report.get('public_url')} {report.get('admin_url')}"
            )
        policy_version = str(report.get("policy_version", ""))
        http_health(public_url + "/healthz", time.time() + 30)
        check("gateway_ready", True, f"{public_url} {admin_url} policy_version={policy_version}")

        issued = run_checked(
            [
                str(exe),
                "--json",
                "token",
                "issue",
                "--tenant",
                "acme",
                "--principal",
                "alice",
                "--scope",
                "chat",
                "--scope",
                "actions",
                "--scope",
                "audit",
                "--admin-url",
                admin_url,
                "--admin-token-file",
                str(admin_token_file),
            ],
            repo_root,
        )
        token_record = json.loads(issued.stdout)
        api_token = token_record["token"]
        admin_token = admin_token_file.read_text(encoding="utf-8").strip()
        check(
            "scoped_token_issued",
            len(api_token) == 64 and len(admin_token) >= 32,
            "64-hex scoped token over the admin plane; admin token read from file",
        )

        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=not args.headed)
            context = browser.new_context(viewport={"width": 1440, "height": 900})
            page = context.new_page()
            page_requests: list[str] = []

            def on_console(message) -> None:
                if message.type == "error":
                    console_errors.append({"type": message.type, "text": message.text[:1000]})

            page.on("console", on_console)
            page.on("pageerror", lambda error: page_errors.append(str(error)[:1000]))
            page.on("request", lambda request: page_requests.append(request.url))
            page.goto(public_url + "/dashboard/", wait_until="load")
            page.wait_for_timeout(750)
            initial_requests = list(page_requests)

            base_paths = sorted(
                url[len(public_url):] for url in initial_requests if url.startswith(public_url)
            )
            # Chromium may request /favicon.ico by itself; that is a browser
            # behavior, not a dashboard request. It is listed in `all_paths`
            # and in `initial_requests` in the JSON summary, never hidden.
            dashboard_paths = [path for path in base_paths if path != "/favicon.ico"]
            check(
                "clean_load_dashboard_requests_only_assets",
                dashboard_paths == ["/dashboard/", "/dashboard/app.js", "/dashboard/style.css"],
                f"all_paths={base_paths}",
            )
            api_calls = [
                url
                for url in initial_requests
                if "/v1/" in url or "/healthz" in url or "/admin/" in url
            ]
            check("no_automatic_api_calls_on_load", not api_calls, f"api_calls={api_calls}")

            favicon_errors = [item for item in console_errors if "favicon.ico" in item["text"]]
            other_console = [item for item in console_errors if "favicon.ico" not in item["text"]]
            check("no_page_script_errors", not page_errors, f"page_errors={page_errors}")
            check(
                "no_dashboard_console_errors",
                not other_console,
                f"console_errors={other_console}",
            )
            check(
                "zero_console_errors_strict",
                not console_errors,
                f"{len(console_errors)} browser console error(s); "
                f"favicon-404={len(favicon_errors)}; detail={console_errors}",
            )
            if favicon_errors:
                dev_note = (
                    "Chromium requested /favicon.ico automatically; the gateway serves no "
                    "favicon, so the browser console records one 404. No dashboard script error "
                    "occurred. The strict zero-console-errors assertion therefore fails."
                )

            page.fill("#public-base", public_url)
            page.fill("#api-token", api_token)
            page.fill("#admin-base", admin_url)
            page.fill("#admin-token", admin_token)
            page.click("#apply-connection")
            connection_public = page.text_content("#connection-public") or ""
            connection_admin = page.text_content("#connection-admin") or ""
            storage = page.evaluate(
                "() => [sessionStorage.getItem('axiom.dashboard.api-token.v1') || '',"
                " sessionStorage.getItem('axiom.dashboard.admin-token.v1') || '']"
            )
            check(
                "connection_applied",
                "(API token set)" in connection_public and "(admin token set)" in connection_admin,
                f"{connection_public.strip()} | {connection_admin.strip()}",
            )
            check(
                "tokens_only_in_session_storage",
                [len(item) for item in storage] == [64, 64],
                f"sessionStorage lengths={[len(item) for item in storage]}",
            )
            check(
                "token_fields_are_password_type",
                page.get_attribute("#api-token", "type") == "password"
                and page.get_attribute("#admin-token", "type") == "password",
                "both token inputs are type=password so screenshots mask them",
            )

            page.click("#refresh-health")
            wait_for_js(page, "document.getElementById('readout-health').textContent === 'OK'")
            check(
                "health_readout_ok",
                True,
                page.text_content("#readout-health") or "",
            )

            page.click("#refresh-admin-status")
            wait_for_js(
                page,
                "document.getElementById('readout-policy').textContent === "
                + json.dumps(policy_version),
            )
            admin_status_text = (page.text_content("#admin-status-result") or "").strip()
            shutdown_readout = page.text_content("#readout-shutdown") or ""
            check(
                "admin_status_policy_version",
                page.text_content("#readout-policy") == policy_version,
                f"readout={page.text_content('#readout-policy')}",
            )
            check(
                "admin_status_loaded",
                "Administrative status" in admin_status_text,
                f"panel text starts: {admin_status_text[:120]!r}",
            )
            check(
                "shutdown_readout_not_acknowledged",
                "Not acknowledged" in shutdown_readout,
                f"readout={shutdown_readout}",
            )

            page.click("#create-session")
            wait_for_js(page, "document.getElementById('action-session').value.length === 32")
            session_id = page.input_value("#action-session")
            session_text = page.text_content("#session-result") or ""
            check("session_created", bool(SESSION_RE.match(session_id)), f"session={session_id}")
            check(
                "session_policy_version_shown",
                "Policy version" in session_text and policy_version in session_text,
                "session panel shows the policy version in force",
            )

            page.fill("#action-json", EXECUTED_JSON)
            with page.expect_response(
                lambda response: "/actions" in response.url
                and response.request.method == "POST",
                timeout=15000,
            ) as executed_info:
                page.click("#propose-action")
            executed_wire = executed_info.value.json()
            wait_for_js(page, "document.getElementById('action-outcome').dataset.tone === 'ok'")
            executed_text = (page.text_content("#action-outcome") or "").strip()
            operation_id = page.input_value("#lookup-id")
            check(
                "executed_outcome_rendered",
                "Executed: receipt succeeded" in executed_text
                and "Receipt statussucceeded" in executed_text,
                f"outcome tone=ok; text starts: {executed_text[:120]!r}",
            )
            check(
                "executed_receipt_status_succeeded",
                executed_wire.get("outcome") == "executed"
                and executed_wire.get("receipt", {}).get("status") == "succeeded",
                f"wire outcome={executed_wire.get('outcome')} status="
                f"{executed_wire.get('receipt', {}).get('status')}",
            )
            check(
                "executed_operation_id_shown",
                bool(SESSION_RE.match(operation_id)),
                f"operation_id={operation_id}",
            )
            authority_words = [
                word
                for word in ("capability", "approval", "idempotency")
                if word in executed_text.lower()
            ]
            check(
                "executed_no_authority_ids_in_ui",
                not authority_words,
                f"forbidden words found={authority_words}",
            )
            receipt_keys = sorted(executed_wire.get("receipt", {}).keys())
            check(
                "executed_wire_receipt_has_no_authority_fields",
                not {"capability_id", "approval_id", "idempotency_key"} & set(receipt_keys),
                f"receipt keys={receipt_keys}",
            )

            page.fill("#action-json", DENIED_JSON)
            with page.expect_response(
                lambda response: "/actions" in response.url
                and response.request.method == "POST",
                timeout=15000,
            ) as denied_info:
                page.click("#propose-action")
            denied_wire = denied_info.value.json()
            wait_for_js(page, "document.getElementById('action-outcome').dataset.tone === 'warn'")
            denied_text = (page.text_content("#action-outcome") or "").strip()
            check(
                "denied_outcome_rendered",
                "Denied: no effect occurred" in denied_text,
                f"text starts: {denied_text[:140]!r}",
            )
            check(
                "denied_decision_code_mandatory_prohibition",
                denied_wire.get("outcome") == "denied"
                and denied_wire.get("code") == "mandatory_prohibition"
                and "mandatory_prohibition" in denied_text,
                f"wire={denied_wire}",
            )
            workspace_artifact = work / ".axiom" / "workspace" / "summary.md"
            check(
                "denied_action_wrote_no_artifact",
                not workspace_artifact.exists(),
                f"{workspace_artifact} exists={workspace_artifact.exists()}",
            )

            page.click("#lookup-action")
            wait_for_js(
                page,
                "document.getElementById('lookup-result').textContent.includes('Receipt: succeeded')",
            )
            check(
                "receipt_lookup_ok",
                "Receipt: succeeded" in (page.text_content("#lookup-result") or ""),
                "looked up the executed operation id",
            )

            page.evaluate("() => window.scrollTo(0, 0)")
            desktop_path = results_dir / "auto-desktop-1440x900.png"
            page.screenshot(path=str(desktop_path))
            screenshots.append(str(desktop_path.relative_to(repo_root)))
            full_path = results_dir / "auto-desktop-fullpage.png"
            page.screenshot(path=str(full_path), full_page=True)
            screenshots.append(str(full_path.relative_to(repo_root)))
            check("desktop_screenshot_1440x900", desktop_path.is_file(), str(desktop_path))

            page.set_viewport_size({"width": 390, "height": 844})
            page.wait_for_timeout(250)
            dimensions = page.evaluate(
                "() => ({ width: window.innerWidth, height: window.innerHeight,"
                " scrollWidth: document.documentElement.scrollWidth,"
                " clientWidth: document.documentElement.clientWidth })"
            )
            page.evaluate("() => window.scrollTo(0, 0)")
            mobile_path = results_dir / "auto-mobile-390x844.png"
            page.screenshot(path=str(mobile_path))
            screenshots.append(str(mobile_path.relative_to(repo_root)))
            check(
                "mobile_390x844_no_horizontal_overflow",
                dimensions["width"] == 390
                and dimensions["height"] == 844
                and dimensions["scrollWidth"] <= dimensions["clientWidth"],
                f"{dimensions}",
            )
            check("mobile_screenshot_390x844", mobile_path.is_file(), str(mobile_path))

            browser.close()
    except Exception as error:  # noqa: BLE001 - the JSON summary records the failure
        check("flow_completed", False, f"{type(error).__name__}: {error}")
        dev_note = dev_note or f"flow aborted: {type(error).__name__}"
    finally:
        if server is not None and server.poll() is None:
            server.terminate()
            try:
                server.wait(timeout=10)
            except subprocess.TimeoutExpired:
                server.kill()
        if server is not None:
            check("gateway_terminated", server.poll() is not None, f"exit={server.poll()}")
        shutil_ok = True
        try:
            import shutil

            shutil.rmtree(work, ignore_errors=True)
        except Exception:  # noqa: BLE001 - cleanup is best effort
            shutil_ok = False
        check("temp_directory_removed", not work.exists() and shutil_ok, str(work))

    failed = [entry for entry in checks if not entry["ok"]]
    print(f"\n{len(checks) - len(failed)}/{len(checks)} assertions passed")
    if failed:
        print("FAILED assertions:")
        for entry in failed:
            print(f"  - {entry['name']}: {entry['detail']}")

    # Screenshots are produced by the flow; keep their paths in the summary even
    # when a later assertion fails.
    try:
        from importlib.metadata import version as package_version

        playwright_version = package_version("playwright")
    except Exception:  # noqa: BLE001 - optional metadata
        playwright_version = "unknown"
    status = "PASS" if not failed else "FAIL"
    summary = {
        "status": status,
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "duration_seconds": round(time.time() - started, 2),
        "gateway": {
            "kind": "real axiom serve (release binary)",
            "public_url": public_url,
            "admin_url": admin_url,
            "policy_version": policy_version,
            "binary": str(exe),
            "binary_sha256": binary_sha,
        },
        "environment": {
            "platform": sys.platform,
            "python": sys.version.split()[0],
            "playwright": playwright_version,
            "browser": "chromium headless",
        },
        "checks": checks,
        "summary": {
            "total": len(checks),
            "passed": len(checks) - len(failed),
            "failed": len(failed),
        },
        "console_errors": console_errors,
        "page_errors": page_errors,
        "initial_requests": initial_requests,
        "wire_responses": {"executed": executed_wire, "denied": denied_wire},
        "screenshots": screenshots,
        "known_deviation": dev_note,
        "not_exercised": [
            "emergency stop button (it would durably stop this test gateway; "
            "the operator flow is not exercised by this script)",
        ],
        "limitations": [
            "Chromium only; Firefox and Safari were not exercised.",
            "The script uses fixed loopback ports because admin CORS in this build "
            "is built from the configured public_bind port; with --public-bind "
            "127.0.0.1:0 the admin panel is blocked by CORS (see "
            "reports/browser_e2e/results.json and rust_gateway_http_evidence.txt).",
        ],
    }
    results_path = results_dir / "automated_results.json"
    results_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {results_path}")
    return 0 if not failed else 1


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as error:  # pragma: no cover - defensive
        print(f"FAIL: {error}")
        raise SystemExit(1) from error
