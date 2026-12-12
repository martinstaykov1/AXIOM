#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM OS-isolation test (Linux + rootless Podman only).
#
# Proves, on a real Linux host, that the AXIOM local-runtime isolation contract
# can be established: rootless container, read-only rootfs, no network,
# capabilities dropped, no-new-privileges, seccomp filter, PID/memory limits,
# non-root user, no kvm/mem devices, no host home/engine-socket mounts.
#
# Requirements (all explicit; the script fails closed otherwise):
#   * Linux host with rootless Podman >= 4
#   * AXIOM_ISOLATION_TEST_IMAGE : a container image pinned by sha256 digest,
#     e.g. 'docker.io/library/alpine@sha256:<64 hex>'
#   * AXIOM_SECCOMP_PROFILE      : path to a seccomp profile accepted by Podman
#
# Exit codes: 0 = all checks PASS, 1 = FAIL, 2 = BLOCKED (environment missing).
# Nothing here is executed on Windows: the gate reports BLOCKED there.
# ---------------------------------------------------------------------------
set -uo pipefail

FAIL=0
BLOCKED=0
CONTAINER_NAME="axiom-isolation-$$"
MEMORY_BYTES="${AXIOM_TEST_MEMORY:-268435456}"
PIDS_LIMIT="${AXIOM_TEST_PIDS:-63}"
UID_INSIDE="${AXIOM_TEST_UID:-65534}"

pass() { echo "PASS  $1"; }
fail() { echo "FAIL  $1"; FAIL=1; }
blocked() { echo "BLOCKED  $1"; BLOCKED=1; }

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "BLOCKED: OS-isolation tests require Linux (this host: $(uname -s))"
  exit 2
fi
if ! command -v podman >/dev/null 2>&1; then
  echo "BLOCKED: rootless Podman is not installed"
  exit 2
fi
PODMAN_VERSION="$(podman --version 2>/dev/null || true)"
echo "podman: ${PODMAN_VERSION:-unknown}"
ROOTLESS="$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null || true)"
if [[ "$ROOTLESS" != "true" ]]; then
  echo "BLOCKED: Podman is not rootless (rootless=$ROOTLESS)"
  exit 2
fi
pass "podman is rootless"

IMAGE="${AXIOM_ISOLATION_TEST_IMAGE:-}"
SECCOMP="${AXIOM_SECCOMP_PROFILE:-}"
if [[ -z "$IMAGE" || "$IMAGE" != *"@sha256:"* ]]; then
  echo "BLOCKED: set AXIOM_ISOLATION_TEST_IMAGE to an image pinned by @sha256 digest"
  exit 2
fi
if [[ -z "$SECCOMP" || ! -f "$SECCOMP" ]]; then
  echo "BLOCKED: set AXIOM_SECCOMP_PROFILE to an existing seccomp profile file"
  exit 2
fi
pass "test image is digest-pinned and seccomp profile exists"

cleanup() {
  podman rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT

# Start the container with the AXIOM isolation contract.
if ! podman run --detach --name "$CONTAINER_NAME" \
  --read-only \
  --network none \
  --cap-drop ALL \
  --security-opt no-new-privileges \
  --security-opt "seccomp=$SECCOMP" \
  --pids-limit "$PIDS_LIMIT" \
  --memory "$MEMORY_BYTES" \
  --memory-swap "$MEMORY_BYTES" \
  --user "$UID_INSIDE:$UID_INSIDE" \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m \
  "$IMAGE" sleep 120 >/dev/null 2>/tmp/axiom-isolation-run.err; then
  echo "BLOCKED: podman run failed: $(head -c 400 /tmp/axiom-isolation-run.err 2>/dev/null)"
  exit 2
fi
pass "container started with isolation flags"

# Give the container a moment to start.
for _ in $(seq 1 30); do
  if podman exec "$CONTAINER_NAME" true >/dev/null 2>&1; then break; fi
  sleep 0.2
done

# Inspect-based verification (engine truth, not the command line).
INSPECT_JSON="$(podman inspect "$CONTAINER_NAME" 2>/dev/null || true)"
if [[ -z "$INSPECT_JSON" ]]; then
  fail "podman inspect produced no output"
else
  if python3 - "$INSPECT_JSON" "$MEMORY_BYTES" "$PIDS_LIMIT" "$UID_INSIDE" <<'PY'
import json, sys
raw, memory, pids, uid = sys.argv[1:5]
try:
    container = json.loads(raw)[0]
except Exception as exc:  # noqa: BLE001 - reporting only
    print(f"FAIL  inspect JSON is invalid: {exc}")
    raise SystemExit(1)
host = container.get("HostConfig", {})
config = container.get("Config", {})
failures = []

def _cap(name):
    value = str(name).strip().upper()
    return value[4:] if value.startswith("CAP_") else value

# Podman normalizes `--cap-drop ALL` into the concrete default-capability set
# in `podman inspect` (observed with Podman 4.9.3, rootless and rootful), while
# older/other engines may report the literal token `ALL`. Accept either form
# only when the full default set is dropped AND no capabilities are added; the
# in-container probe additionally requires CapEff=CapPrm=CapBnd=0.
DEFAULT_CAP_DROP = frozenset({
    "CHOWN", "DAC_OVERRIDE", "FOWNER", "FSETID", "KILL", "NET_BIND_SERVICE",
    "SETFCAP", "SETGID", "SETPCAP", "SETUID", "SYS_CHROOT",
})
_dropped = {_cap(c) for c in host.get("CapDrop") or []}
_added = {_cap(c) for c in host.get("CapAdd") or []}
_caps_ok = not _added and ("ALL" in _dropped or DEFAULT_CAP_DROP.issubset(_dropped))
checks = {
    "network mode none": host.get("NetworkMode") == "none",
    "read-only rootfs": host.get("ReadonlyRootfs") is True,
    "not privileged": host.get("Privileged") is False,
    "capabilities dropped": _caps_ok,
    "no capabilities added": not _added,
    "no-new-privileges": any("no-new-privileges" in str(o).lower() for o in host.get("SecurityOpt") or []),
    "seccomp applied": any(str(o).lower().startswith("seccomp=") for o in host.get("SecurityOpt") or []),
    "pids limit": host.get("PidsLimit") == int(pids),
    "memory limit": host.get("Memory") == int(memory),
    "memory swap limit": host.get("MemorySwap") == int(memory),
    "non-root user": str(config.get("User", "")).startswith(str(uid)),
    "no devices": not (host.get("Devices") or []),
}
for name, ok in checks.items():
    if not ok:
        failures.append(name)
for name in checks:
    print(("PASS  inspect: " if name not in failures else "FAIL  inspect: ") + name)
allowed = {"/etc/hosts", "/etc/hostname", "/etc/resolv.conf"}
bad_mounts = []
for mount in container.get("Mounts") or []:
    destination = str(mount.get("Destination", ""))
    source = str(mount.get("Source", "")).lower()
    if destination in allowed:
        continue
    if "docker.sock" in source or "podman.sock" in source or ".ssh" in source or ".aws" in source:
        bad_mounts.append(destination)
    else:
        bad_mounts.append(destination)
if bad_mounts:
    print("FAIL  inspect: unexpected mounts: " + ",".join(sorted(set(bad_mounts))))
    failures.append("mounts")
else:
    print("PASS  inspect: only allow-listed mounts")
raise SystemExit(1 if failures else 0)
PY
  then pass "engine inspection matches the isolation contract"; else fail "engine inspection mismatch"; fi
fi

# Runtime probes inside the container.
PROBE_SCRIPT='set -e
uid="$(id -u)"; [ "$uid" -ne 0 ] || { echo "uid-is-root"; exit 1; }
! touch /etc/axiom-ro-probe 2>/dev/null || { echo "rootfs-writable"; exit 1; }
[ "$(ls /sys/class/net | wc -l)" -eq 1 ] || { echo "network-interface-present"; exit 1; }
[ ! -e /dev/kvm ] && [ ! -e /dev/mem ] || { echo "device-present"; exit 1; }
if grep -qE "^Seccomp:.*[[:space:]]2$" /proc/self/status 2>/dev/null; then :; else [ "$(grep \"^Seccomp:\" /proc/self/status 2>/dev/null | awk \"{print \\$2}\")" = "2" ] || { echo "seccomp-not-active"; exit 1; }; fi
CAPEFF="$(grep "^CapEff:" /proc/self/status | awk "{print \$2}")"
CAPPRM="$(grep "^CapPrm:" /proc/self/status | awk "{print \$2}")"
CAPBND="$(grep "^CapBnd:" /proc/self/status | awk "{print \$2}")"
[ "$CAPEFF" = "0000000000000000" ] || { echo "capabilities-present"; exit 1; }
[ "$CAPPRM" = "0000000000000000" ] || { echo "capabilities-permitted-present"; exit 1; }
[ "$CAPBND" = "0000000000000000" ] || { echo "capabilities-bounding-present"; exit 1; }
echo "probes-ok"'
PROBE_OUT="$(podman exec "$CONTAINER_NAME" sh -c "$PROBE_SCRIPT" 2>&1 || true)"
if [[ "$PROBE_OUT" == *"probes-ok"* ]]; then
  pass "in-container probes (non-root, read-only, no network/devices/caps, seccomp)"
else
  fail "in-container probes failed: ${PROBE_OUT:0:400}"
fi

# Emergency cleanup + summary.
if [[ $FAIL -ne 0 ]]; then
  echo "AXIOM OS-ISOLATION TESTS FAILED"
  exit 1
fi
if [[ $BLOCKED -ne 0 ]]; then
  echo "AXIOM OS-ISOLATION TESTS BLOCKED"
  exit 2
fi
echo "AXIOM OS-ISOLATION TESTS PASSED"
exit 0
