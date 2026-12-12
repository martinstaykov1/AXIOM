#!/usr/bin/env bash
# Debug: why nvidia-smi under CDI no-hooks + read-only rootfs cannot find libnvidia-ml.so.
set -uo pipefail
IMG=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
PROBE='echo "LD_LIBRARY_PATH=$LD_LIBRARY_PATH"; env | grep -i -E "nvidia|cuda|ld_library" ; echo ---; ls -l /usr/lib/wsl/lib | head -20; echo ---; SMI=$(ls /usr/lib/wsl/drivers/*/nvidia-smi | head -1); echo "SMI=$SMI"; ldd "$SMI" | head; echo ---; "$SMI" -L 2>&1'

echo '=== RO + user + capdrop ==='
podman run --rm --device nvidia.com/gpu=all --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges --user 65534:65534 --tmpfs /tmp "$IMG" sh -c "$PROBE" 2>&1
echo "[exit=$?]"

echo '=== rw + user + capdrop (control) ==='
podman run --rm --device nvidia.com/gpu=all --network none --cap-drop ALL \
  --security-opt no-new-privileges --user 65534:65534 --tmpfs /tmp "$IMG" sh -c "$PROBE" 2>&1
echo "[exit=$?]"

echo '=== RO + root ==='
podman run --rm --device nvidia.com/gpu=all --read-only --tmpfs /tmp "$IMG" sh -c "$PROBE" 2>&1
echo "[exit=$?]"
