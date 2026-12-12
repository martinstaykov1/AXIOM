#!/usr/bin/env bash
# Exploratory probe: which GPU device-exposure mechanisms work in ROOTLESS
# Podman under WSL2? Read-only diagnostics; no isolation claims.
#
# WSL2 has no /dev/nvidia* nodes: the paravirtualized GPU is reached through
# /dev/dxg plus the driver libraries in /usr/lib/wsl/lib. Standard
# nvidia-container-toolkit/CDI expects /dev/nvidiactl,/dev/nvidia0,/dev/nvidia-uvm.
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"

hdr() { printf '\n########## %s ##########\n' "$1"; }
run() { printf '\n--- %s ---\n' "$1"; shift; "$@" 2>&1; printf '[exit=%s]\n' "$?"; }

hdr "podman rootless"
podman --version
podman info --format '{{.Host.Security.Rootless}}'

hdr "A: bind-mount /dev/dxg + /usr/lib/wsl/lib (rootless)"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  --network none --cap-drop ALL --security-opt no-new-privileges \
  --user 65534:65534 --read-only --tmpfs /tmp \
  "$IMG" /usr/lib/wsl/lib/nvidia-smi -L 2>&1
printf '[exit=%s]\n' "$?"

hdr "B: --device /dev/dxg (rootless)"
podman run --rm --device /dev/dxg \
  --network none --cap-drop ALL --security-opt no-new-privileges \
  "$IMG" ls -l /dev/dxg 2>&1
printf '[exit=%s]\n' "$?"

hdr "C: default container: is any GPU device visible?"
podman run --rm "$IMG" sh -c 'ls -l /dev/dxg 2>&1; ls /dev | head -30' 2>&1
printf '[exit=%s]\n' "$?"

hdr "D: /dev/dxg open probe from a non-root container user (bind mount)"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --user 65534:65534 \
  "$IMG" sh -c 'ls -l /dev/dxg; head -c 8 /dev/dxg >/dev/null && echo DXG_READ_OK || echo DXG_READ_FAIL' 2>&1
printf '[exit=%s]\n' "$?"

hdr "E: device cgroup controller state (rootless host)"
cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/cgroup.controllers 2>&1
podman run --rm "$IMG" sh -c 'grep devices /proc/self/cgroup; cat /sys/fs/cgroup/cgroup.controllers 2>/dev/null' 2>&1

hdr "F: nvidia-smi from inside container without WSL libs"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "$IMG" sh -c 'nvidia-smi -L 2>&1 || true; /usr/lib/wsl/lib/nvidia-smi --version 2>&1 | head -2' 2>&1
printf '[exit=%s]\n' "$?"

printf '\n########## device probe done ##########\n'
