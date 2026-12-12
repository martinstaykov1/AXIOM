#!/usr/bin/env bash
# Diagnose the `inspect: capabilities dropped` failure seen on Podman 4.9.3.
# Reproduces the exact gate container, dumps the inspect truth and cleans up.
set -uo pipefail
WORK="${AXIOM_WSL_WORKDIR:-$HOME/axiom-wsl}"
source "$WORK/pins.env"

NAME="axiom-capdiag-$$"
cleanup() { podman rm -f "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT

echo "=== cap-drop diagnosis $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
podman run --detach --name "$NAME" \
  --read-only \
  --network none \
  --cap-drop ALL \
  --security-opt no-new-privileges \
  --security-opt "seccomp=$AXIOM_SECCOMP_PROFILE" \
  --pids-limit 63 \
  --memory 268435456 \
  --memory-swap 268435456 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m \
  "$AXIOM_ISOLATION_TEST_IMAGE" sleep 120 >/dev/null
echo "container started: $NAME"

podman inspect "$NAME" > /tmp/axiom-inspect.json
echo "--- create command recorded by the engine ---"
jq -r '.[0].Config.CreateCommand | join(" ")' /tmp/axiom-inspect.json
echo "--- relevant HostConfig/Config fields ---"
jq '{cap_add: .[0].HostConfig.CapAdd,
     cap_drop: .[0].HostConfig.CapDrop,
     privileged: .[0].HostConfig.Privileged,
     security_opt: .[0].HostConfig.SecurityOpt,
     user: .[0].Config.User,
     network_mode: .[0].HostConfig.NetworkMode,
     readonly_rootfs: .[0].HostConfig.ReadonlyRootfs,
     pids_limit: .[0].HostConfig.PidsLimit,
     memory: .[0].HostConfig.Memory,
     memory_swap: .[0].HostConfig.MemorySwap,
     devices: .[0].HostConfig.Devices}' /tmp/axiom-inspect.json
echo "--- HostConfig keys (podman 4.9.3 compat surface) ---"
jq -r '.[0].HostConfig | keys | join(",")' /tmp/axiom-inspect.json
echo "--- engine effective/permitted capabilities (OCI spec + process status) ---"
echo "process CapEff: $(podman exec "$NAME" grep '^CapEff' /proc/self/status 2>&1)"
echo "process CapPrm: $(podman exec "$NAME" grep '^CapPrm' /proc/self/status 2>&1)"
echo "process CapBnd: $(podman exec "$NAME" grep '^CapBnd' /proc/self/status 2>&1)"
echo "--- podman inspect EffectiveCaps (if exposed) ---"
podman inspect "$NAME" --format '{{json .EffectiveCaps}}' 2>&1 || echo "(not exposed by this podman version)"
echo "--- podman version / build ---"
podman version
echo "=== cap-drop diagnosis done ==="
