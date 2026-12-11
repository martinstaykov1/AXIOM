"""Make ``guard/`` importable for pytest without installing a package."""

import sys
from pathlib import Path

GUARD_DIR = Path(__file__).resolve().parents[1]
if str(GUARD_DIR) not in sys.path:
    sys.path.insert(0, str(GUARD_DIR))
