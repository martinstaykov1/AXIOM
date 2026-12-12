#!/usr/bin/env bash
# Run the GPU-isolation gate and capture its exact output + exit code into
# deploy/wsl/gpu/evidence/. Keeps the gate itself deterministic (no timestamps
# in file names). Exit code is preserved for scripts/verify.ps1-style callers.
set -uo pipefail
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
fi
EVID="$REPO/deploy/wsl/gpu/evidence"
mkdir -p "$EVID"
LOG="$EVID/23-gate-run.log"
bash "$REPO/deploy/wsl/gpu/run-gpu-isolation.sh" >"$LOG" 2>&1
rc=$?
printf '%s\n' "$rc" > "$EVID/23-gate-exit-code.txt"
echo "captured: $LOG"
echo "exit code: $rc"
tail -3 "$LOG"
exit "$rc"
