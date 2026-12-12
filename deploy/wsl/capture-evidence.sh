#!/usr/bin/env bash
# Capture the reproducible evidence bundle for the AXIOM WSL2 OS-isolation run.
# Writes plain-text logs under deploy/wsl/evidence/ (committed evidence source).
set -uo pipefail

REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
WORK="${AXIOM_WSL_WORKDIR:-$HOME/axiom-wsl}"
OUT="$REPO/deploy/wsl/evidence"
mkdir -p "$OUT"

if [[ ! -f "$WORK/pins.env" ]]; then
  echo "ERROR: run deploy/wsl/prepare-artifacts.sh first" >&2
  exit 2
fi
# shellcheck disable=SC1091
source "$WORK/pins.env"

echo "capturing evidence into $OUT at $(date -u +%Y-%m-%dT%H:%M:%SZ)"

# 1. Environment probe.
bash "$REPO/deploy/wsl/probe-env.sh" > "$OUT/env-probe.log" 2>&1
echo "wrote $OUT/env-probe.log"

# 2. Host WSL facts (interop when available). wsl.exe emits UTF-16LE.
{
  echo "=== Windows-side WSL facts (captured via WSL interop) ==="
  /mnt/c/Windows/System32/wsl.exe --version 2>&1 | iconv -f UTF-16LE -t UTF-8 2>/dev/null || echo "(wsl.exe --version unavailable)"
  echo
  /mnt/c/Windows/System32/wsl.exe -l -v 2>&1 | iconv -f UTF-16LE -t UTF-8 2>/dev/null || echo "(wsl.exe -l -v unavailable)"
  echo
  /mnt/c/Windows/System32/wsl.exe --status 2>&1 | iconv -f UTF-16LE -t UTF-8 2>/dev/null || echo "(wsl.exe --status unavailable)"
} > "$OUT/wsl-host-facts.log" 2>&1
echo "wrote $OUT/wsl-host-facts.log"

# 3. Pinned artifacts / digest resolution evidence.
{
  echo "=== pins.env ==="
  cat "$WORK/pins.env"
  echo
  echo "=== image identity (tag vs pinned digest reference) ==="
  echo "tag: docker.io/library/alpine:3.20"
  podman image inspect docker.io/library/alpine:3.20 --format 'tag.Id={{.Id}}' 2>&1
  podman image inspect docker.io/library/alpine:3.20 --format 'tag.Digest={{.Digest}}' 2>&1
  podman image inspect docker.io/library/alpine:3.20 --format 'tag.RepoDigests={{json .RepoDigests}}' 2>&1
  PINNED="$AXIOM_ISOLATION_TEST_IMAGE"
  podman image inspect "$PINNED" --format 'pinned.Id={{.Id}}' 2>&1
  podman image inspect "$PINNED" --format 'pinned.Digest={{.Digest}}' 2>&1
  podman image inspect "$PINNED" --format 'pinned.RepoDigests={{json .RepoDigests}}' 2>&1
  podman images --digests --noheading 2>&1
  echo
  echo "=== seccomp profile ==="
  sha256sum "$AXIOM_SECCOMP_PROFILE"
  wc -c "$AXIOM_SECCOMP_PROFILE"
} > "$OUT/pins.log" 2>&1
echo "wrote $OUT/pins.log"

# 4. Rootless podman facts.
{
  echo "=== podman identity ==="
  podman version
  podman info --format json | python3 -c '
import json, sys
info = json.load(sys.stdin)
print("host.os =", info["host"]["os"])
print("host.arch =", info["host"]["arch"])
print("host.kernel =", info["host"]["kernel"])
print("host.cgroupVersion =", info["host"].get("cgroupVersion"))
print("host.cgroupManager =", info["host"].get("cgroupManager"))
print("host.eventLogger =", info["host"].get("eventLogger"))
print("host.security.rootless =", info["host"]["security"].get("rootless"))
print("store.graphDriverName =", info["store"].get("graphDriverName"))
print("store.graphRoot =", info["store"].get("graphRoot"))
print("store.runRoot =", info["store"].get("runRoot"))
' 2>&1
  echo
  echo "=== user namespace / cgroup prerequisites ==="
  cat /proc/sys/user/max_user_namespaces
  grep -E '^axiom:' /etc/subuid /etc/subgid
  loginctl show-user axiom --property=Linger 2>&1
  echo
  echo "=== containers after gate runs ==="
  podman ps -a --format '{{.Names}} {{.Status}}' 2>&1
} > "$OUT/podman-facts.log" 2>&1
echo "wrote $OUT/podman-facts.log"

# 5. Committed gate run (evidence for the FAIL row; see report for diagnosis).
{
  echo "=== committed gate: bash scripts/os_isolation_test.sh ==="
  echo "run_utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "image=$AXIOM_ISOLATION_TEST_IMAGE"
  echo "seccomp=$AXIOM_SECCOMP_PROFILE"
  export AXIOM_ISOLATION_TEST_IMAGE AXIOM_SECCOMP_PROFILE
  cd "$REPO"
  bash scripts/os_isolation_test.sh
  echo "GATE_EXIT=$?"
} > "$OUT/os-isolation-gate.log" 2>&1
echo "wrote $OUT/os-isolation-gate.log"

# 6. Rootless cap-drop representation diagnosis (why the gate FAILs on Podman 4.9.3).
bash "$REPO/deploy/wsl/diagnose-capdrop.sh" > "$OUT/capdrop-diagnosis.log" 2>&1 || true
echo "wrote $OUT/capdrop-diagnosis.log"

# 7. AXIOM runtime-manager real-engine probe (if rust toolchain/probe present).
if [[ -x "$HOME/axiom-runtime-probe/target/release/axiom-runtime-probe" ]]; then
  bash "$REPO/deploy/wsl/run-runtime-probe.sh" > "$OUT/runtime-manager-probe.log" 2>&1 || true
  # Keep only the probe execution section (drop cargo build noise).
  sed -n '/== axiom-runtime real-engine probe ==/,$p' "$OUT/runtime-manager-probe.log" > "$OUT/runtime-manager-probe.clean.log" || true
  echo "wrote $OUT/runtime-manager-probe.log (+ .clean.log)"
else
  echo "runtime manager probe binary absent; skipping" > "$OUT/runtime-manager-probe.log"
  echo "runtime manager probe binary absent; wrote stub"
fi

echo "--- gate exit recorded ---"
grep -E 'GATE_EXIT|AXIOM OS-ISOLATION' "$OUT/os-isolation-gate.log" || true
echo "evidence capture done"
