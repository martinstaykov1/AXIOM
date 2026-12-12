#!/usr/bin/env bash
# Run the committed AXIOM OS-isolation gate inside Ubuntu 24.04 / WSL2 as the
# non-root `axiom` user, using the pins produced by prepare-artifacts.sh.
#
# Exit codes follow scripts/os_isolation_test.sh: 0 PASS, 1 FAIL, 2 BLOCKED.
set -uo pipefail

REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
WORK="${AXIOM_WSL_WORKDIR:-$HOME/axiom-wsl}"

if [[ ! -f "$WORK/pins.env" ]]; then
  echo "ERROR: missing $WORK/pins.env; run deploy/wsl/prepare-artifacts.sh first" >&2
  exit 2
fi
# shellcheck disable=SC1091
source "$WORK/pins.env"

echo "=== AXIOM OS-isolation gate (WSL2) start: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
echo "repo: $REPO"
echo "image: $AXIOM_ISOLATION_TEST_IMAGE"
echo "seccomp: $AXIOM_SECCOMP_PROFILE"
echo "podman: $(podman --version)"
echo "rootless=$(podman info --format '{{.Host.Security.Rootless}}')"
echo "captured git: no git command is run by this harness"
echo "--- gate output ---"

cd "$REPO"
export AXIOM_ISOLATION_TEST_IMAGE AXIOM_SECCOMP_PROFILE
bash scripts/os_isolation_test.sh
rc=$?

echo "--- gate output end ---"
echo "GATE_EXIT=$rc"
echo "=== AXIOM OS-isolation gate (WSL2) end: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
exit "$rc"
