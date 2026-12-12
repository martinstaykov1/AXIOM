#!/usr/bin/env bash
# Exploratory probe 5: diagnose the nvidia-cdi-hook failure under the strict
# isolation flags and look for a way to drop hooks from the CDI spec.
set -uo pipefail

IMG="${AXIOM_BASE_IMAGE:?set AXIOM_BASE_IMAGE to a digest-pinned image ref}"
SPEC="${AXIOM_CDI_SPEC:-$HOME/axiom-gpu/cdi/nvidia.yaml}"
CMD='id -u; /usr/bin/nvidia-smi -L 2>&1 || /usr/lib/wsl/lib/nvidia-smi -L 2>&1 || true'

hdr() { printf '\n########## %s ##########\n' "$1"; }
try() { local label="$1"; shift; printf '\n--- %s ---\n' "$label"; podman run --rm --device nvidia.com/gpu=all "$@" "$IMG" sh -c "$CMD" 2>&1; printf '[exit=%s]\n' "$?"; }

hdr "spec hooks section"
grep -n -A8 'hooks:' "$SPEC" | head -40
echo "--- hook references ---"
grep -n 'nvidia-cdi-hook\|create-symlinks\|enable-cuda-compat' "$SPEC" | head -10

hdr "nvidia-ctk cdi generate hook flags"
nvidia-ctk cdi generate --help 2>&1 | grep -i -E 'hook|symlink' | head -20

hdr "CDI hook failure isolation"
try "RO only" --read-only
try "user 65534 only" --user 65534:65534
try "cap-drop ALL only" --cap-drop ALL
try "RO + user + tmpfs" --read-only --user 65534:65534 --tmpfs /tmp
try "RO + tmpfs + noexec + user + capdrop + no-new-privs + seccomp default" \
  --read-only --user 65534:65534 --cap-drop ALL --security-opt no-new-privileges --tmpfs /tmp
try "cap-add CHOWN for hook?" --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER
try "RO but root user" --read-only

hdr "hook binary behavior"
ls -l /usr/bin/nvidia-cdi-hook 2>&1
/usr/bin/nvidia-cdi-hook 2>&1 | head -5
/usr/bin/nvidia-cdi-hook create-symlinks --help 2>&1 | head -15

printf '\n########## hook probe done ##########\n'
