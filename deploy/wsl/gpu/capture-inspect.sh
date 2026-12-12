#!/usr/bin/env bash
# Capture podman inspect truth for the exact gate container configuration.
set -uo pipefail
IMG=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
WORK="$HOME/axiom-gpu"
NAME=axiom-gpu-inspect-probe-$$
L="$WORK/llama/llama-b13171"
C="$WORK/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64"
M="$WORK/models/Qwen3-4B-Q4_K_M.gguf"
SEC=/home/axiom/axiom-wsl/seccomp.json

podman run --detach --name "$NAME" \
  --device nvidia.com/gpu=all \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --mount type=bind,src="$L",dst=/opt/llama,ro \
  --mount type=bind,src="$C",dst=/opt/cudart,ro \
  --mount type=bind,src="$M",dst=/models/model.gguf,ro \
  --mount type=bind,src=/usr/lib/x86_64-linux-gnu/libgomp.so.1,dst=/lib/x86_64-linux-gnu/libgomp.so.1,ro \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --security-opt "seccomp=$SEC" \
  --pids-limit 63 --memory 8589934592 --memory-swap 8589934592 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  --env LD_LIBRARY_PATH=/opt/cudart:/opt/llama:/usr/lib/wsl/lib \
  --env HOME=/tmp \
  "$IMG" sleep 120 >/dev/null

podman inspect "$NAME" > "$WORK/evidence/inspect.json" 2>&1
echo "=== HostConfig keys of interest ==="
python3 - "$WORK/evidence/inspect.json" <<'PY'
import json, sys
c = json.load(open(sys.argv[1]))[0]
h = c["HostConfig"]
for k in ("NetworkMode","ReadonlyRootfs","Privileged","CapDrop","CapAdd","SecurityOpt",
          "PidsLimit","Memory","MemorySwap","Devices","DeviceCgroupRules","Mounts",
          "Binds","UsernsMode","GroupAdd","AutoRemove","IpcMode","PidMode"):
    print(k, "=", json.dumps(h.get(k))[:600])
print("Config.User =", repr(c["Config"].get("User")))
print("Config.Env =", json.dumps(c["Config"].get("Env")))
print("Config.CreateCommand =", json.dumps(c["Config"].get("CreateCommand"))[:300])
print("Annotations =", json.dumps(c.get("Annotations")))
print("Config.Annotations =", json.dumps(c["Config"].get("Annotations")))
print("Mounts =", json.dumps(c.get("Mounts"))[:1500])
PY
echo "=== inspect grep nvidia.com/gpu ==="
grep -o 'nvidia.com/gpu[^"]*' "$WORK/evidence/inspect.json" | sort | uniq -c
podman rm -f "$NAME" >/dev/null 2>&1 || true
echo "=== in-container mount table ==="
podman run --rm "$@" true 2>/dev/null || true
