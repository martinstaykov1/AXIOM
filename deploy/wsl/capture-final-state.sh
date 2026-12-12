#!/usr/bin/env bash
# Capture final state before the validation distro is terminated.
set -uo pipefail
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
OUT="$REPO/deploy/wsl/evidence/final-state.log"
{
  echo "=== final rootless state before WSL termination ==="
  date -u +%Y-%m-%dT%H:%M:%SZ
  echo "--- containers ---"
  podman ps -a --format '{{.Names}} {{.Status}}' 2>&1
  echo "--- images ---"
  podman images --digests --noheading 2>&1
  echo "--- rootless storage size ---"
  du -sh /home/axiom/.local/share/containers 2>/dev/null
  echo "--- validation workspace size ---"
  du -sh /home/axiom/axiom-wsl /home/axiom/axiom-runtime-probe 2>/dev/null
  echo "--- disk ---"
  df -h / | tail -1
  echo "=== end ==="
} > "$OUT" 2>&1
cat "$OUT"
