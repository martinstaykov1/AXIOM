#!/usr/bin/env bash
# Exploratory probe 4: register the nvidia-ctk WSL CDI spec and test rootless
# Podman --device nvidia.com/gpu=all. Read-only apart from /etc/cdi registration
# (done by root before this script runs).
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"
SPEC="${AXIOM_CDI_SPEC:-$HOME/axiom-gpu/cdi/nvidia.yaml}"

hdr() { printf '\n########## %s ##########\n' "$1"; }

hdr "cdi spec metadata"
grep -E '^(cdiVersion|kind):' "$SPEC"
grep -c 'hostPath:' "$SPEC"
ls -l /etc/cdi/ 2>&1
podman info --format '{{.Host.CDISpecDirs}}' 2>&1 || true

hdr "CDI-1: rootless --device nvidia.com/gpu=all (default flags)"
podman run --rm --device nvidia.com/gpu=all \
  "$IMG" sh -c 'command -v nvidia-smi || true; ls -l /dev/dxg 2>&1; /usr/lib/wsl/lib/nvidia-smi -L 2>&1 || nvidia-smi -L 2>&1' 2>&1
printf '[exit=%s]\n' "$?"

hdr "CDI-2: rootless --device nvidia.com/gpu=all + full isolation flags"
podman run --rm --device nvidia.com/gpu=all \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 4294967296 --memory-swap 4294967296 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  "$IMG" sh -c 'id -u; grep -E "^(CapEff|Seccomp):" /proc/self/status; ls -l /dev/dxg; /usr/lib/wsl/lib/nvidia-smi -L 2>&1' 2>&1
printf '[exit=%s]\n' "$?"

printf '\n########## cdi probe done ##########\n'
