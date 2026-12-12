set -uo pipefail
IMG=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
echo "=== nohooks spec + full isolation flags ==="
podman run --rm --device nvidia.com/gpu=all \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 4294967296 --memory-swap 4294967296 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  "$IMG" sh -c 'id -u; grep -E "^(CapEff|CapPrm|CapBnd|Seccomp):" /proc/self/status; ls -l /dev/dxg; SMI=$(ls /usr/lib/wsl/drivers/*/nvidia-smi 2>/dev/null | head -1); $SMI -L 2>&1' 2>&1
echo "[exit=$?]"
echo "=== device inventory RO+user+capdrop ==="
podman run --rm --device nvidia.com/gpu=all \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges --user 65534:65534 --tmpfs /tmp \
  "$IMG" sh -c 'ls -l /dev/; echo ---; ls /dev/nvidia* /dev/dri /dev/kvm /dev/mem 2>&1; echo ---; ls /sys/class/net; echo ---; cat /proc/net/route' 2>&1
echo "[exit=$?]"
