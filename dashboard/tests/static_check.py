#!/usr/bin/env python3
"""Static checks for the AXIOM dashboard (stdlib only, no network).

Run from the repository root or from anywhere:

    python dashboard/tests/static_check.py

Checks enforced:
  * index.html references exactly the local app.js and style.css (no CDNs);
  * no inline <script> bodies, no on* event handler attributes, no style
    attributes (the page must work under a strict style/script CSP);
  * a CSP <meta> is present and starts from default-src 'none';
  * every form control has a label, and every section with aria-labelledby
    points at an existing id;
  * app.ts / app.js never use innerHTML, document.write, eval, localStorage or
    console logging, and contain no embedded bearer token;
  * the CSS has no external imports, URLs or font faces;
  * every element id the script looks up exists in index.html.
"""

from __future__ import annotations

import re
import sys
from html.parser import HTMLParser
from pathlib import Path

DASHBOARD = Path(__file__).resolve().parents[1]

failures: list[str] = []
checks = 0


def check(condition: bool, message: str) -> None:
    global checks
    checks += 1
    if not condition:
        failures.append(message)


class DashboardParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.scripts: list[dict[str, str | None]] = []
        self.links: list[dict[str, str | None]] = []
        self.meta: dict[str, str] = {}
        self.ids: set[str] = set()
        self.labels_for: set[str] = set()
        self.controls: list[tuple[str, dict[str, str], bool]] = []
        self.inline_scripts: list[str] = []
        self.event_attributes: list[str] = []
        self.style_attributes: list[str] = []
        self.aria_labelledby: list[str] = []
        self.iframe_or_object = 0
        self._in_script = False
        self._label_depth = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attributes = {name: (value or "") for name, value in attrs}
        if "id" in attributes:
            self.ids.add(attributes["id"])
        if tag in ("iframe", "object", "embed"):
            self.iframe_or_object += 1
        if "style" in attributes:
            self.style_attributes.append(tag)
        for name in attributes:
            if re.fullmatch(r"on[a-z]+", name):
                self.event_attributes.append(f"<{tag} {name}>")
        if tag == "script":
            self.scripts.append(attributes)
            self._in_script = True
        elif tag == "link":
            self.links.append(attributes)
        elif tag == "meta":
            key = (attributes.get("http-equiv") or attributes.get("name") or "").lower()
            self.meta[key] = attributes.get("content", "")
        elif tag == "label":
            self._label_depth += 1
            if "for" in attributes:
                self.labels_for.add(attributes["for"])
        elif tag in ("input", "textarea", "select"):
            self.controls.append((tag, attributes, self._label_depth > 0))
        if "aria-labelledby" in attributes:
            self.aria_labelledby.append(attributes["aria-labelledby"])

    def handle_endtag(self, tag: str) -> None:
        if tag == "script":
            self._in_script = False
        elif tag == "label":
            self._label_depth = max(0, self._label_depth - 1)

    def handle_data(self, data: str) -> None:
        if self._in_script and data.strip():
            self.inline_scripts.append(data.strip()[:60])


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def strip_comments(source: str) -> str:
    """Remove JS/TS comments so prose in comments is not scanned as code."""
    without_block = re.sub(r"/\*.*?\*/", "", source, flags=re.DOTALL)
    return re.sub(r"(?m)^\s*//.*$", "", without_block)


def main() -> int:
    html = read(DASHBOARD / "index.html")
    parser = DashboardParser()
    parser.feed(html)

    # --- HTML resource references -----------------------------------------
    check(len(parser.scripts) == 1, f"expected exactly one <script>, found {len(parser.scripts)}")
    check(
        len(parser.links) == 1,
        f"expected exactly one <link> element, found {len(parser.links)}",
    )
    if parser.scripts:
        script = parser.scripts[0]
        check(script.get("src") == "app.js", f"script src must be app.js, found {script.get('src')!r}")
        check("defer" in script, "script must be deferred")
        check(not script.get("type"), "script must be a classic script (no type attribute)")
    if parser.links:
        link = parser.links[0]
        check(
            link.get("rel") == "stylesheet",
            f"link rel must be stylesheet, found {link.get('rel')!r}",
        )
        check(link.get("href") == "style.css", f"link href must be style.css, found {link.get('href')!r}")

    # --- Strict CSP friendliness ------------------------------------------
    check(not parser.inline_scripts, f"inline script body found: {parser.inline_scripts[:1]}")
    check(not parser.event_attributes, f"inline event handlers found: {parser.event_attributes}")
    check(not parser.style_attributes, f"inline style attributes found: {parser.style_attributes}")
    check(parser.iframe_or_object == 0, "iframe/object/embed is not allowed")
    check(
        "content-security-policy" in parser.meta,
        "missing Content-Security-Policy meta element",
    )
    csp = parser.meta.get("content-security-policy", "")
    check("default-src 'none'" in csp, f"CSP must start from default-src 'none', got: {csp!r}")
    check("script-src 'self'" in csp, "CSP must restrict scripts to 'self'")
    check("style-src 'self'" in csp, "CSP must restrict styles to 'self'")

    # --- Accessibility structure ------------------------------------------
    for tag, attrs, inside_label in parser.controls:
        if attrs.get("type") == "hidden":
            continue
        control_id = attrs.get("id")
        has_aria_label = "aria-label" in attrs
        if control_id is not None:
            check(
                control_id in parser.labels_for or has_aria_label or inside_label,
                f"control #{control_id} has no <label for> or aria-label",
            )
        else:
            check(
                has_aria_label or inside_label,
                f"control <{tag}> without id must be wrapped in a label or have an aria-label",
            )
    for labelledby in parser.aria_labelledby:
        for target in labelledby.split():
            check(target in parser.ids, f"aria-labelledby points at missing id {target!r}")
    check(parser.ids, "index.html has no element ids; the script cannot bind")

    # --- Script security patterns -----------------------------------------
    ts = read(DASHBOARD / "src" / "app.ts")
    js = read(DASHBOARD / "app.js")
    for name, source in (("app.ts", ts), ("app.js", js)):
        code = strip_comments(source)
        for forbidden in ("innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval(", "new Function"):
            check(forbidden not in code, f"{name}: forbidden sink {forbidden!r} present")
        check("localStorage" not in code, f"{name}: localStorage must not be used")
        check("console." not in code, f"{name}: console logging must not be used")
        bearer = code.count("Bearer ")
        check(bearer <= 1, f"{name}: expected at most one bearer-token literal, found {bearer}")
        check("sessionStorage" in code, f"{name}: tokens should use sessionStorage")
    check(
        "sessionStorage" in js and "sessionStorage" in ts,
        "both app.ts and app.js must handle session-scoped tokens",
    )

    # --- CSS ---------------------------------------------------------------
    css = read(DASHBOARD / "style.css")
    check("@import" not in css, "style.css must not import external CSS")
    check("@font-face" not in css, "style.css must not load external fonts")
    check(
        not re.search(r"url\(\s*['\"]?https?:", css),
        "style.css must not reference external URLs",
    )

    # --- No embedded gateway URLs or secrets in the page ------------------
    for token in ("Authorization:", "Bearer ", "admin_token", "api_token="):
        check(token not in html, f"index.html must not embed credential material ({token!r})")

    # --- Every id looked up by the script exists in the markup ------------
    looked_up = set(re.findall(r'getById<[^>]+>\(\s*"([^"]+)"', ts))
    looked_up |= set(re.findall(r'getElementById\(\s*"([^"]+)"', ts))
    missing = sorted(looked_up - parser.ids)
    check(not missing, f"script looks up ids missing from index.html: {missing}")

    if failures:
        print(f"STATIC CHECK FAILED ({len(failures)} failure(s) of {checks} checks)")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"STATIC CHECK PASSED ({checks} checks)")
    print(f"  index.html: {len(html)} bytes, {len(parser.ids)} ids")
    print(f"  script ids resolved: {len(looked_up)}")
    print(f"  app.js: {len(js)} bytes, app.ts: {len(ts)} bytes, style.css: {len(css)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
