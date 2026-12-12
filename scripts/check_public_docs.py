#!/usr/bin/env python3
"""Public-release documentation check.

Verifies the required public files exist, the license/citation metadata
is present, and every relative Markdown link in the public-facing docs
(README, root policy files, docs/) resolves to an existing file.
Historical evidence artifacts under reports/ and benchmarks/ are out of
scope (they are captured run output, checked by scripts/check_evidence.py).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REQUIRED = [
    "README.md",
    "LICENSE",
    "NOTICE",
    "THIRD_PARTY_NOTICES.md",
    "CITATION.cff",
    "SECURITY.md",
    "CONTRIBUTING.md",
    "CODE_OF_CONDUCT.md",
    "CHANGELOG.md",
    "SUPPORT.md",
    "docs/ARCHITECTURE.md",
    "docs/THREAT_MODEL.md",
    "docs/SECURITY_GUARANTEES.md",
    "docs/LIMITATIONS.md",
    "docs/QUICKSTART.md",
    "docs/REPRODUCIBILITY.md",
    "docs/FORMAL_VERIFICATION.md",
    "docs/BENCHMARKS.md",
    "docs/ROADMAP.md",
    "docs/cli.md",
    "SPECIFICATION.md",
    "RESEARCH.md",
    "EVIDENCE.md",
    "reports/FINAL_REPORT.md",
    "reports/gates.md",
]

LINK_RE = re.compile(r"\]\(([^)\s]+)\)")


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    failures: list[str] = []

    for rel in REQUIRED:
        if not (root / rel).is_file():
            failures.append(f"missing required file: {rel}")

    license_text = (root / "LICENSE").read_text(encoding="utf-8", errors="ignore") if (root / "LICENSE").is_file() else ""
    if "Apache License" not in license_text or "Version 2.0" not in license_text:
        failures.append("LICENSE does not contain the Apache-2.0 text header")

    citation = (root / "CITATION.cff").read_text(encoding="utf-8", errors="ignore") if (root / "CITATION.cff").is_file() else ""
    for needle in ("cff-version:", "title:", "license: Apache-2.0", "github.com/martinstaykov1/AXIOM"):
        if needle not in citation:
            failures.append(f"CITATION.cff missing: {needle}")

    link_files = [root / "README.md", root / "SECURITY.md", root / "CONTRIBUTING.md",
                  root / "SUPPORT.md", root / "CHANGELOG.md"] + sorted((root / "docs").glob("*.md"))
    for path in link_files:
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="ignore")
        for target in LINK_RE.findall(text):
            if target.startswith(("http://", "https://", "mailto:", "#")):
                continue
            rel = target.split("#", 1)[0]
            if not rel:
                continue
            resolved = (path.parent / rel).resolve()
            try:
                resolved.relative_to(root.resolve())
            except ValueError:
                failures.append(f"{path.relative_to(root)}: link escapes repo: {target}")
                continue
            if not resolved.exists():
                failures.append(f"{path.relative_to(root)}: broken link {target}")

    if failures:
        print("PUBLIC DOCS CHECK FAILED")
        for failure in failures:
            print(f" - {failure}")
        return 1
    print(f"public docs ok ({len(REQUIRED)} required files, links in {len(link_files)} files resolve)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
