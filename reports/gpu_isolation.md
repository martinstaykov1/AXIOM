# GPU device isolation: rootless Podman + NVIDIA CDI + in-container LLM inference (WSL2)

Generated: `2026-12-12T04:05:00Z`  
Host: M1 (Windows 11 `10.0.26300.10248`), WSL2 `Ubuntu-24.04.5 LTS`, kernel
`6.18.58.1-microsoft-standard-WSL2`  
Status: **PASS - GPU device isolation exercised and verified; real llama.cpp CUDA
inference ran inside the isolated rootless container.** Gate exit code `0`,
48/48 checks PASS, 0 FAIL, 0 BLOCKED, 3 NOTE.

Scope: one host, one GPU (RTX 4070 SUPER), one model (Qwen3-4B-Q4_K_M), one
llama.cpp build (b13171 Linux CUDA 12.8). This is an isolation test, not a
performance benchmark or a safety evaluation. Harness:
[`deploy/wsl/gpu/`](../deploy/wsl/gpu/README.md).

## Status table

| Item | Status |
|---|---|
| gpu_device_isolation (WSL2, rootless Podman, CDI `nvidia.com/gpu=all`) | **PASS** (48/48 checks) |
| gpu_in_container_inference (pinned llama.cpp CUDA + pinned Qwen GGUF) | **PASS** (37/37 layers on CUDA0) |
| vendor_cdi_hook_path_with_read_only_rootfs | NOT SUPPORTED (diagnosed; hook-free CDI spec + read-only driver dirs used) |
| bare_metal_ubuntu_gpu_isolation | UNVERIFIED (WSL2 paravirtual GPU, not bare metal) |
| cgroup_device_controller_filter | NOT AVAILABLE rootless (documented limitation) |
| axiom_runtime_manager_gpu_integration | NOT TESTED / NOT CLAIMED |
| multi_gpu / tensor_split | NOT TESTED / NOT CLAIMED |
| performance_benchmark | NOT A BENCHMARK (incidental tok/s only) |

Earlier, `reports/gpu.md` recorded `gpu_isolation: UNVERIFIED (not exercised or
claimed: Windows-native process, no container, no GPU device isolation)`. This
report closes that specific gap for the WSL2/rootless-Podman reference path and
records exactly what remains unproven.

## Provenance

- Gate: `wsl.exe -d Ubuntu-24.04 -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/run-gate-capture.sh`
- Gate output: `deploy/wsl/gpu/evidence/23-gate-run.log` (SHA-256 `604fd2bbfe352d364ced88bae3dad533b3d0cc91e7956ec07f33e1086491021e`), exit code captured in `evidence/23-gate-exit-code.txt` (`0`)
- Config: `deploy/wsl/gpu/run-gpu-isolation.sh` (exit 0 PASS / 1 FAIL / 2 BLOCKED)
- One-time setup: `deploy/wsl/gpu/setup-gpu.sh`; artifacts: `deploy/wsl/gpu/prepare-gpu-artifacts.sh`
- Machine-readable twin: [`reports/gpu_isolation.json`](gpu_isolation.json)

## Environment (captured facts)

| Fact | Value |
|---|---|
| Windows host / WSL | Windows 11 `10.0.26300.10248`; WSL `3.0.5.0`; kernel `6.18.58.1-microsoft-standard-WSL2` |
| Distro | `Ubuntu 24.04.5 LTS` (noble), systemd, cgroup v2 (`cgroup2fs`) |
| Podman | `4.9.3`, rootless=true, cgroup manager systemd, storage driver overlay |
| Rootless cgroup controllers | `cpu memory pids` (**no devices controller**) |
| GPU | `NVIDIA GeForce RTX 4070 SUPER`, UUID `GPU-5a40d305-3b4e-875c-f3b0-36a3b724e463`, bus `00000000:01:00.0`, 12282 MiB |
| Driver / CUDA UMD | `610.88` / `13.3` |
| GPU device model | WSL2 paravirt: `/dev/dxg` (char 10:258) + `/usr/lib/wsl/lib` + `/usr/lib/wsl/drivers`; **no `/dev/nvidia*` nodes** |
| NVIDIA Container Toolkit | `nvidia-container-toolkit` / `-base` / `libnvidia-container-tools` / `libnvidia-container1` all `1.20.2-1`; CLI commit `adbd28c39b60f8eb7e03115b5ac61e58703f0ce7` |
| CUDA toolkit / nvcc | absent; CUDA 12.8 user-space runtime comes from the official llama.cpp `cudart` bundle |
| OpenMP runtime | host `libgomp1 14.2.0-4ubuntu2~24.04.2` (`libgomp.so.1.0.0` SHA-256 `9764c1d108d206ca681320d9111fbba20797e85e021198354dbc75a256dd1402`), bind-mounted read-only |

## Pins

| Artifact | Pin |
|---|---|
| Base image | `docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391` (ID `c847a562cd51...`, 80,726,900 bytes) |
| llama.cpp release | `b13171` |
| Linux CUDA 12.8 binaries | `llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz`, 231,041,958 bytes, SHA-256 `cf3216ad10c759152cefae78fd99ed06c3463a0fbe0ca90d03acf237cf666742` (matches GitHub release asset digest) |
| cudart/cuBLAS bundle | `cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz`, 594,373,580 bytes, SHA-256 `ae71fc04fd352174d58f64280ffec8fef0b082e78abab54cf32b711581878699` |
| `llama-cli` | SHA-256 `f8ff1a440e49771e3f6457a746e5a1428ab8d879bd8b922acc8e0425f41ed818`; `build 13171 (88405c1af) with GNU 13.3.0 for Linux x86_64` |
| `libggml-cuda.so` | SHA-256 `ad52200485399d2a8f8bc293a865cd94dc20c141458d395835a34c300514d8b2` |
| Model | `Qwen/Qwen3-4B-GGUF` @ `bc640142c66e1fdd12af0bd68f40445458f3869b`, `Qwen3-4B-Q4_K_M.gguf`, 2,497,280,256 bytes, SHA-256 `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` (re-verified inside the container) |
| Seccomp | `/usr/share/containers/seccomp.json` copy, 16,401 bytes, SHA-256 `cc374cf23846ce1f62f4dc807a8e2b8673c783c6f56cb475467621035d281e6c` |
| CDI spec | `/etc/cdi/nvidia.yaml` + `/var/run/cdi/nvidia.yaml`, `nvidia.com/gpu` v0.3.0, 150 host paths, hook-free, SHA-256 `40d49d1f1be97289e1e62b75f559e346d905a043f5d264b64989e6712ee70a88` |
| CDI device | `nvidia.com/gpu=all` -> exactly one device node `/dev/dxg` (10:258) |

No fabricated values: every pin above was re-computed locally with `sha256sum`
and every environment fact comes from captured command output in
`deploy/wsl/gpu/evidence/`.

## Isolation contract executed

Rootless `podman run` with: `--device nvidia.com/gpu=all`, `--read-only`,
`--network none`, `--cap-drop ALL`, `--security-opt no-new-privileges`,
`--security-opt seccomp=<pinned>`, `--pids-limit 63`,
`--memory 8589934592 --memory-swap 8589934592`, `--user 65534:65534`,
`--tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m`, and only these read-only bind
mounts: pinned model file, llama.cpp dir, cudart dir, `/usr/lib/wsl/lib`,
`/usr/lib/wsl/drivers`, `libgomp.so.1`.

Engine truth (`podman inspect`, `evidence/gate-inspect.json`):

```text
NetworkMode = "none"
ReadonlyRootfs = true
Privileged = false
CapDrop = [CAP_CHOWN, CAP_DAC_OVERRIDE, CAP_FOWNER, CAP_FSETID, CAP_KILL,
           CAP_NET_BIND_SERVICE, CAP_SETFCAP, CAP_SETGID, CAP_SETPCAP,
           CAP_SETUID, CAP_SYS_CHROOT]          # normalised --cap-drop ALL
CapAdd = []
SecurityOpt = ["no-new-privileges", "seccomp=/home/axiom/axiom-gpu/seccomp.json"]
PidsLimit = 63
Memory = 8589934592, MemorySwap = 8589934592
Config.User = "65534:65534"
Devices = [{"PathOnHost": "/dev/dxg", "PathInContainer": "/dev/dxg", "CgroupPermissions": ""}]
Binds = model ro, /opt/llama ro, /opt/cudart ro, /usr/lib/wsl/lib ro,
        /usr/lib/wsl/drivers ro, libgomp.so.1 ro            # all rbind,rprivate,ro
Config.CreateCommand contains: --device nvidia.com/gpu=all
```

In-container probes (`evidence/gate-probes.txt`):

```text
PASS  probe: non-root user (uid=65534)          PASS  probe: root mount is ro
PASS  probe: rootfs is read-only                PASS  probe: CapEff=CapPrm=CapBnd=0
PASS  probe: seccomp filter active              PASS  probe: no_new_privs set
PASS  probe: network none: only loopback        PASS  probe: no network routes
PASS  probe: explicit GPU device /dev/dxg       PASS  probe: no /dev/nvidia* nodes
PASS  probe: no /dev/dri wildcard exposure      PASS  probe: no kvm/mem devices
PASS  probe: no host home directory mounted     PASS  probe: no engine/socket mounts
PASS  probe: cannot create device nodes         PASS  probe: model mount is read-only
```

GPU identity inside the container:

```text
$ podman exec <container> /usr/lib/wsl/lib/nvidia-smi -L
GPU 0: NVIDIA GeForce RTX 4070 SUPER (UUID: GPU-5a40d305-3b4e-875c-f3b0-36a3b724e463)
```

Exactly one GPU, UUID equal to the host GPU; the container sees no other GPU
device (no `/dev/dri`, no `/dev/nvidia*`).

## In-container GPU inference (pinned llama.cpp CUDA + pinned model)

Command inside the isolated container (read-only rootfs, uid 65534, CapEff=0,
network none, model mounted read-only):

```text
/opt/llama/llama-cli -m /models/model.gguf -ngl 99 -c 1024 -t 8 -n 32 \
  -p "The capital of France is" --no-display-prompt -lv 4
```

Captured CUDA evidence (`deploy/wsl/gpu/evidence/gate-llama.log`):

```text
0.00.129.815 I cmn  common_param: common_params_print_info: build 13171 (88405c1af) with GNU 13.3.0 for Linux x86_64
0.00.235.300 I cmn  common_param:   - CUDA0   : NVIDIA GeForce RTX 4070 SUPER (12281 MiB, 11051 MiB free)
0.00.362.055 I llama_prepare_model_devices: using device CUDA0 (NVIDIA GeForce RTX 4070 SUPER) (0000:01:00.0) - 11051 MiB free
0.00.420.164 I load_tensors: offloading output layer to GPU
0.00.420.173 I load_tensors: offloading 35 repeating layers to GPU
0.00.420.174 I load_tensors: offloaded 37/37 layers to GPU
0.00.420.176 I load_tensors:        CUDA0 model buffer size =  2375.91 MiB
0.00.638.148 I llama_kv_cache:      CUDA0 KV buffer size =   144.00 MiB
0.00.648.843 I sched_reserve:      CUDA0 compute buffer size =    83.01 MiB
```

Generation timing printed by llama-cli inside the container
(`evidence/gate-llama.out`):

```text
[ Prompt: 733.1 t/s | Generation: 146.9 t/s ]
```

Host-side GPU observation during the same container inference window
(`evidence/gate-nvidia-smi-samples.csv`): `memory.used` 1066 MiB before ->
2975 MiB peak during (delta 1909 MiB, utilization up to 95% observed). In-container
`nvidia-smi` sampled during the window returned `1066 MiB, 0 %` (that sample
landed early, before the model load completed). WDDM memory accounting is
board-wide; the delta is corroborating evidence, not per-process measurement.

Interpretation: this is a **real GPU-backed local LLM inference inside the
isolated container**, not a CPU fallback. The model was the pinned Q4_K_M GGUF,
read read-only inside the container, with its SHA-256 re-verified there.

## CDI on WSL2: what works, what fails (exact errors)

1. **Vendor CDI generation works on WSL2.** `nvidia-ctk cdi generate` logs
   `Auto-detected mode as 'wsl'`, selects `/dev/dxg` as the device node and the
   WSL driver store `/usr/lib/wsl/drivers/nv_dispig.inf_amd64_cc526ccc3287f5cd`;
   spec v0.3.0 with 150 host paths. Evidence: `evidence/20-setup-gpu.log`,
   `evidence/gate-cdi-generate.log`.
2. **Rootless CDI device injection works with a writable rootfs.**
   `podman run --rm --device nvidia.com/gpu=all ubuntu@sha256:168a... nvidia-smi -L`
   prints the expected GPU. Evidence: `evidence/07-cdi-run.txt`.
3. **The vendor spec cannot run with a read-only rootfs on WSL2.** The
   `createContainer` hook tries to create `/usr/bin/nvidia-smi`:

   ```text
   Error: OCI runtime error: crun: {"msg":"error executing hook `/usr/bin/nvidia-cdi-hook` (exit code: 1)","level":"error","time":"..."}
   ```

   This is deterministic: it fails with `--read-only` alone, regardless of user
   or capabilities. Evidence: `evidence/08-cdi-hook.txt`,
   `evidence/10-cdi-nohooks-isolation.txt`.
4. **Hook-free spec alone is insufficient**: it mounts only `libdxcore.so` under
   `/usr/lib/wsl/lib`, so NVML cannot be loaded
   (`NVIDIA-SMI couldn't find libnvidia-ml.so library in your system`). Evidence:
   `evidence/11-cdi-ro-debug.txt`.
5. **Resolution used by the gate:** regenerate the official spec with
   `--disable-hooks=all` (same `nvidia.com/gpu` kind, same `/dev/dxg` device node,
   same 150 driver host paths, only hooks omitted) and bind-mount
   `/usr/lib/wsl/lib` and `/usr/lib/wsl/drivers` read-only. The resulting
   container is strictly more restricted than the hook-enabled CDI container
   (read-only rootfs, CapEff=0), so no isolation check was weakened. Evidence:
   `evidence/12-cdi-combined.txt`, `evidence/14-inference.txt`,
   `evidence/23-gate-run.log`.

This deviation is WSL2-specific. It is not claimed that the vendor CDI install
path works on WSL2 with the AXIOM read-only-rootfs contract.

## All 48 gate checks (PASS, from `evidence/23-gate-run.log`)

| # | Check | Status |
|---|---|---|
| 1 | podman is rootless (podman version 4.9.3) | PASS |
| 2 | container image is digest-pinned (`ubuntu@sha256:168a88...`) | PASS |
| 3 | model SHA-256 matches pin | PASS |
| 4 | seccomp profile SHA-256 matches pin | PASS |
| 5 | CDI spec SHA-256 matches pin | PASS |
| 6 | CDI spec is hook-free (required for a read-only rootfs) | PASS |
| 7 | host exposes exactly 1 GPU (`nvidia-smi -L` count=1) | PASS |
| 8 | host GPU UUID captured: `GPU-5a40d305-...` | PASS |
| 9 | host GPU proxy device `/dev/dxg` exists | PASS |
| 10 | host has no `/dev/nvidia*` nodes (WSL2 exposes GPU only via `/dev/dxg`) | PASS |
| 11 | nvidia-container-toolkit present 1.20.2 | PASS |
| 12 | `nvidia-ctk cdi generate` succeeds on WSL2 | PASS |
| 13 | rootless container started with isolation flags + CDI GPU device | PASS |
| 14 | inspect: network mode none | PASS |
| 15 | inspect: read-only rootfs | PASS |
| 16 | inspect: not privileged | PASS |
| 17 | inspect: capabilities dropped (cap-drop ALL) | PASS |
| 18 | inspect: no capabilities added | PASS |
| 19 | inspect: no-new-privileges | PASS |
| 20 | inspect: seccomp profile applied | PASS |
| 21 | inspect: pids limit 63 | PASS |
| 22 | inspect: memory limit | PASS |
| 23 | inspect: memory swap limit | PASS |
| 24 | inspect: non-root user 65534 | PASS |
| 25 | inspect: only the explicit GPU device `/dev/dxg` exposed | PASS |
| 26 | inspect: CDI device requested in create command | PASS |
| 27 | inspect: no `--privileged` in create command | PASS |
| 28 | inspect: only allow-listed mounts | PASS |
| 29 | inspect: all inference/driver mounts read-only | PASS |
| 30 | inspect: no host `/dev` wildcard mount | PASS |
| 31 | inspect: pinned model mounted read-only | PASS |
| 32 | engine inspection matches the isolation contract | PASS |
| 33 | in-container runtime probes (non-root, read-only, no network/caps/devices/sockets) | PASS |
| 34 | container sees exactly 1 GPU | PASS |
| 35 | container GPU UUID matches host GPU | PASS |
| 36 | pinned model read read-only inside container (SHA-256 match) | PASS |
| 37 | llama-cli exited 0 inside the isolated container | PASS |
| 38 | pinned llama.cpp build 13171 executed in container | PASS |
| 39 | llama.cpp enumerates the exposed GPU as CUDA0 | PASS |
| 40 | llama.cpp selected CUDA0 device | PASS |
| 41 | all 37/37 model layers offloaded to the GPU | PASS |
| 42 | CUDA0 model buffer allocated (2375.91 MiB) | PASS |
| 43 | CUDA0 KV cache allocated (144.00 MiB) | PASS |
| 44 | GPU generation measured in container (146.9 tok/s) | PASS |
| 45 | model produced text containing the expected answer | PASS |
| 46 | host nvidia-smi observed GPU memory delta of 1909 MiB | PASS |
| 47 | no CUDA error text in container inference log | PASS |
| 48 | no credential/token patterns in captured evidence | PASS |

Notes printed by the gate (not failures): nvidia-ctk auto-detected WSL mode;
vendor CDI hooks are incompatible with a read-only rootfs; rootless cgroup v2 has
no device controller filter.

## Harness history (failures kept, not hidden)

- First gate run (`evidence/22-gate-run.log`) exited 1: the only failure was
  `no GPU generation throughput found`, because the harness parsed the timing
  line from llama-cli's stderr while llama-cli prints it on stdout. The parser
  was corrected to read both streams; no check was weakened or removed. Final
  run (`evidence/23-gate-run.log`) passes 48/48.

## What is proven vs. not proven

Proven on this host, from captured output:

- Rootless Podman on WSL2 enforces the AXIOM isolation contract on a container
  that has exactly one explicitly exposed GPU device (`nvidia.com/gpu=all` ->
  `/dev/dxg`), with no `--privileged`, no host `/dev` wildcard, no other GPU
  devices, CapEff=CapPrm=CapBnd=0, seccomp, no-new-privileges, read-only rootfs,
  no network, PID/memory limits, non-root user, allow-listed read-only mounts.
- Pinned llama.cpp b13171 Linux CUDA 12.8 + pinned Qwen3-4B-Q4_K_M runs real
  inference inside that container with 37/37 layers on CUDA0, and the host GPU
  shows the corresponding memory/utilization during the run.
- The pinned model bytes are read read-only inside the container and match the
  pinned SHA-256.

Not proven / not claimed:

- Bare-metal Ubuntu GPU isolation (WSL2 paravirtual GPU model, no
  `/dev/nvidia*`; vendor CDI hook path with read-only rootfs fails and is not
  exercised in its supported form).
- A cgroup v2 device-controller allowlist under rootless Podman; there is none
  on this host (`cpu memory pids`). Device isolation here = explicit device
  allow-list + no capability to `mknod` + seccomp, which is weaker than a cgroup
  device filter and must not be described as such.
- Any AXIOM runtime-manager or gateway integration with the GPU-isolated
  container: not executed, not claimed. (`reports/gpu.md` covers the
  Windows-native gateway GPU path, which has no isolation.)
- Multi-GPU, tensor-split, other GPU/driver/model/quantization/build, parallel or
  continuous batching, larger contexts, performance, or safety.
- Per-process GPU memory accounting under WDDM (board-wide readings only).

## Exact commands used

```text
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'nvidia-smi -L; ...'                      # probes (evidence/00)
wsl.exe -d Ubuntu-24.04 -u root  -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/setup-gpu.sh        # evidence/20
wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/prepare-gpu-artifacts.sh  # evidence/21
wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/run-gate-capture.sh       # evidence/23 (exit 0)
wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/scan-tokens.sh            # evidence/26
wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/inventory.sh              # evidence/24
```

Container command (inside the gate):

```text
podman run --detach --device nvidia.com/gpu=all \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --mount type=bind,src=$HOME/axiom-gpu/llama/llama-b13171,dst=/opt/llama,ro \
  --mount type=bind,src=$HOME/axiom-gpu/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64,dst=/opt/cudart,ro \
  --mount type=bind,src=$HOME/axiom-gpu/models/Qwen3-4B-Q4_K_M.gguf,dst=/models/model.gguf,ro \
  --mount type=bind,src=/usr/lib/x86_64-linux-gnu/libgomp.so.1,dst=/lib/x86_64-linux-gnu/libgomp.so.1,ro \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges --security-opt seccomp=$HOME/axiom-gpu/seccomp.json \
  --pids-limit 63 --memory 8589934592 --memory-swap 8589934592 --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  --env LD_LIBRARY_PATH=/opt/cudart:/opt/llama:/usr/lib/wsl/lib --env HOME=/tmp \
  docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391 sleep 900
```

## Cleanup and token scan

- Containers: none remaining (`evidence/24-post-gate-inventory.log`). The gate
  removes its container via an EXIT trap.
- Retained for reproducibility: pinned Ubuntu image, llama.cpp/cudart binaries,
  pinned model, CDI spec, seccomp copy (~4.3 GB under `/home/axiom/axiom-gpu`).
- Token scan: `deploy/wsl/gpu/scan-tokens.sh` over all harness/report/evidence
  artifacts -> `files_with_hits=0`, `TOKEN_SCAN_CLEAN`
  (`evidence/26-token-scan.log`). No provider credentials, admin keys, or API
  tokens were used or captured by this validation.

## Evidence files

All captured command output is under `deploy/wsl/gpu/evidence/`. Key files:

| File | Content |
|---|---|
| `23-gate-run.log`, `23-gate-exit-code.txt` | final gate run, 48/48 PASS, exit code 0 |
| `22-gate-run.log` | first gate run (harness parsing bug, kept as evidence) |
| `gate-inspect.json` | `podman inspect` truth for the gate container |
| `gate-probes.txt` | in-container isolation probes |
| `gate-llama.log`, `gate-llama.out` | CUDA offload log + generation output |
| `gate-nvidia-smi-samples.csv` | host GPU samples during container inference |
| `gate-cdi-generate.log` | vendor CDI generation log (WSL mode) |
| `20-setup-gpu.log`, `21-prepare-artifacts.log` | setup + pinned artifact preparation |
| `15-pins.txt` | every pin/hash re-captured |
| `00-env-probe.txt` | pre-setup environment facts |
| `07`, `08`, `10`, `11`, `12`, `14` | CDI/device/inference diagnosis sequence |
| `24-post-gate-inventory.log` | cleanup/inventory proof |
| `26-token-scan.log` | token scan result |

## UNVERIFIED / limitations

- WSL2 virtualized kernel and paravirtualized GPU only; bare-metal Ubuntu 24.04
  GPU container isolation is not tested.
- Vendor CDI hooks are incompatible with the read-only rootfs contract on WSL2;
  the tested configuration uses the official hook-free CDI spec plus read-only
  WSL driver-directory mounts.
- Rootless cgroup v2 has no device controller filter on this host; device
  isolation is enforced by the device allow-list, absent capabilities and
  seccomp, not by a cgroup device allowlist.
- Single GPU / model / llama.cpp build / host; n=1 inference invocation; the
  reported tok/s values are incidental observations, not a benchmark.
- `nvidia-smi` under WDDM reports board-wide memory; no per-process accounting.
- No AXIOM runtime-manager or gateway GPU integration was executed; that path
  remains untested and is not claimed.
