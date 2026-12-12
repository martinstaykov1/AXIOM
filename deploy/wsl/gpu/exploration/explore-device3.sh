#!/usr/bin/env bash
# Exploratory probe 3: narrow which mounts are required for GPU access in a
# ROOTLESS Podman container under WSL2 (/dev/dxg + which WSL driver paths).
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"
N="--network none --cap-drop ALL --security-opt no-new-privileges"

t() {
  local label="$1"; shift
  printf '\n--- %s ---\n' "$label"
  podman run --rm \
    --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
    "$@" \
    --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
    "$IMG" sh -c '/usr/lib/wsl/lib/nvidia-smi -L 2>&1 | head -3; echo "nvidia-smi-rc=${PIPESTATUS[0]:-$?}"' 2>&1
  printf '[podman-exit=%s]\n' "$?"
}

printf '########## mount-matrix start ##########\n'

t "M1 root: dxg+lib only" \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro

t "M2 root: dxg+lib+dri" \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/dev/dri,dst=/dev/dri

t "M3 root: dxg+whole /usr/lib/wsl" \
  --mount type=bind,src=/usr/lib/wsl,dst=/usr/lib/wsl,ro

t "M4 65534: dxg+whole /usr/lib/wsl" \
  --user 65534:65534 \
  --mount type=bind,src=/usr/lib/wsl,dst=/usr/lib/wsl,ro

t "M5 65534: dxg+whole /usr/lib/wsl+dri" \
  --user 65534:65534 \
  --mount type=bind,src=/usr/lib/wsl,dst=/usr/lib/wsl,ro \
  --mount type=bind,src=/dev/dri,dst=/dev/dri

t "M6 root: dxg+lib+drivers" \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro

t "M7 root: dxg+lib+dri+drivers + read-only rootfs + tmpfs" \
  --read-only --tmpfs /tmp \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --mount type=bind,src=/dev/dri,dst=/dev/dri

printf '\n########## mount-matrix done ##########\n'
