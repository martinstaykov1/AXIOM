#!/usr/bin/env bash
# Token/credential scan over the GPU-isolation validation artifacts.
set -uo pipefail
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
fi
PATTERN='sk-[A-Za-z0-9]{20,}|hf_[A-Za-z0-9]{20,}|Bearer [A-Za-z0-9._-]{20,}|AXIOM_[A-Z_]*(TOKEN|KEY|SECRET)[A-Z_]*=|api[_-]?key["'"'"'[:space:]]*[:=][[:space:]]*["'"'"']?[A-Za-z0-9]'
echo "=== scanning deploy/wsl/gpu + reports/gpu_isolation.* for token patterns ==="
HITS=0
while IFS= read -r f; do
  if grep -Eqi "$PATTERN" "$f" 2>/dev/null; then
    echo "HIT: $f"
    grep -Eoi "$PATTERN" "$f" | head -3
    HITS=$((HITS + 1))
  fi
done < <(find "$REPO/deploy/wsl/gpu" -type f \( -name '*.txt' -o -name '*.log' -o -name '*.json' -o -name '*.out' -o -name '*.csv' -o -name '*.md' -o -name '*.sh' \) 2>/dev/null; \
         find "$REPO/reports" -maxdepth 1 -name 'gpu_isolation.*' 2>/dev/null)
echo "files_with_hits=$HITS"
if [[ $HITS -eq 0 ]]; then echo "TOKEN_SCAN_CLEAN"; else echo "TOKEN_SCAN_HITS"; fi
