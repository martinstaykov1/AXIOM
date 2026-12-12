#!/usr/bin/env bash
# Capture installed package pins/provenance for the AXIOM WSL2 isolation run.
set -uo pipefail
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
OUT="$REPO/deploy/wsl/evidence"

{
  echo "=== installed package pins (Ubuntu 24.04.5 noble) ==="
  for pkg in podman conmon crun catatonit fuse-overlayfs slirp4netns uidmap \
             golang-github-containers-common python3 jq gcc rustc cargo; do
    dpkg-query -W -f='${Package} ${Version}\n' "$pkg" 2>/dev/null || echo "$pkg (not installed via dpkg)"
  done
  echo
  echo "=== seccomp profile provenance ==="
  dpkg -S /usr/share/containers/seccomp.json 2>&1
  sha256sum /usr/share/containers/seccomp.json
  echo
  echo "=== podman CLI ==="
  podman --version
  echo
  echo "=== rust toolchain ==="
  if [[ -x "$HOME/.cargo/bin/rustc" ]]; then
    "$HOME/.cargo/bin/rustc" --version
    "$HOME/.cargo/bin/cargo" --version
  else
    echo "(rust toolchain not on this user's HOME)"
  fi
} > "$OUT/packages.log" 2>&1
echo "wrote $OUT/packages.log"
cat "$OUT/packages.log"
