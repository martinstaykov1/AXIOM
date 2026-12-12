#!/usr/bin/env bash
# Exploratory probe 2: why does nvidia-smi fail inside a rootless container that
# has /dev/dxg and /usr/lib/wsl/lib bind-mounted? Read-only diagnostics.
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"

hdr() { printf '\n########## %s ##########\n' "$1"; }
run() { printf '\n--- %s ---\n' "$1"; shift; "$@" 2>&1; printf '[exit=%s]\n' "$?"; }

hdr "host: nvidia /dev + wsl lib layout"
ls -la /dev/dxg /dev/dri 2>&1
ls -la /usr/lib/wsl/ 2>&1
file /usr/lib/wsl/lib/nvidia-smi 2>&1 || true
ldd /usr/lib/wsl/lib/nvidia-smi 2>&1 | head -20

hdr "G: whole /usr/lib/wsl + /dev/dxg + /dev/dri, as root in container"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --mount type=bind,src=/dev/dri,dst=/dev/dri \
  --mount type=bind,src=/usr/lib/wsl,dst=/usr/lib/wsl,ro \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "$IMG" /usr/lib/wsl/lib/nvidia-smi -L 2>&1
printf '[exit=%s]\n' "$?"

hdr "H: minimal: /dev/dxg only + lib dir, as container root, default caps"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "$IMG" sh -c 'ls -l /dev/dxg; ldd /usr/lib/wsl/lib/nvidia-smi | head; LD_DEBUG=libs /usr/lib/wsl/lib/nvidia-smi -L 2>&1 | head -40' 2>&1
printf '[exit=%s]\n' "$?"

hdr "I: sanitized binary access check (libcuda load)"
podman run --rm \
  --mount type=bind,src=/dev/dxg,dst=/dev/dxg \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "$IMG" sh -c 'python3 -c "print(1)" 2>/dev/null || true; ls /usr/lib/x86_64-linux-gnu/libc.so.6; /usr/lib/wsl/lib/nvidia-smi 2>&1 | head -5' 2>&1
printf '[exit=%s]\n' "$?"

hdr "J: does the container see the dxg char device major/minor expected?"
podman run --rm --mount type=bind,src=/dev/dxg,dst=/dev/dxg "$IMG" stat -c '%t:%T %a %u:%g' /dev/dxg 2>&1
printf '[exit=%s]\n' "$?"

hdr "K: host namespace sanity: /proc/driver/nvidia and sysfs nvidia"
ls /proc/driver 2>&1
ls /sys/module/nvidia 2>&1 || echo "no /sys/module/nvidia (expected on WSL)"
ls /sys/bus/misc/devices 2>&1 | head

printf '\n########## probe2 done ##########\n'
