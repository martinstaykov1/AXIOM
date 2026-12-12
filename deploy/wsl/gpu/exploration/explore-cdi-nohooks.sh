#!/usr/bin/env bash
# Exploratory probe 6: regenerate the WSL CDI spec without hooks (the
# create-symlinks hook needs a writable rootfs) and verify the full isolation
# contract + GPU works under rootless Podman.
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"
NVIDIA_SMI='$(ls /usr/lib/wsl/drivers/*/nvidia-smi 2>/dev/null | head -1)'
CMD='id -u; echo "smi-path='"$NVIDIA_SMI"'"; '"$NVIDIA_SMI"' -L 2>&1'

hdr() { printf '\n########## %s ##########\n' "$1"; }

hdr "regenerate CDI without hooks"
mkdir -p ~/axiom-gpu/cdi
nvidia-ctk cdi generate --output=$HOME/axiom-gpu/cdi/nvidia-nohooks.yaml --disable-hooks=all 2>&1 | tail -3
echo "GENERATE_RC=$?"
grep -c 'hooks:' ~/axiom-gpu/cdi/nvidia-nohooks.yaml || true
grep -E '^(cdiVersion|kind):' ~/axiom-gpu/cdi/nvidia-nohooks.yaml

hdr "install no-hooks spec system-wide (needs root; run via caller)"
ls -l /etc/cdi/ 2>&1

hdr "CDI nohooks + full isolation flags"
podman run --rm --device nvidia.com/gpu=all \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 4294967296 --memory-swap 4294967296 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  "$IMG" sh -c "$CMD" 2>&1
printf '[exit=%s]\n' "$?"

hdr "container device inventory under CDI+isolation"
podman run --rm --device nvidia.com/gpu=all \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges --user 65534:65534 --tmpfs /tmp \
  "$IMG" sh -c 'ls -l /dev/ | head -30; echo ---; ls /dev/nvidia* /dev/dri /dev/kvm /dev/mem 2>&1; echo ---; grep -E "^(CapEff|CapPrm|CapBnd|Seccomp):" /proc/self/status' 2>&1
printf '[exit=%s]\n' "$?"

hdr "full isolation flags on ORIGINAL spec (hook) with driver-store nvidia-smi, writable-rootfs root user"
podman run --rm --device nvidia.com/gpu=all \
  --network none --cap-drop ALL --security-opt no-new-privileges \
  --pids-limit 63 --memory 4294967296 --memory-swap 4294967296 \
  --user 65534:65534 --tmpfs /tmp \
  "$IMG" sh -c "$CMD" 2>&1
printf '[exit=%s]\n' "$?"

printf '\n########## nohooks probe done ##########\n'
