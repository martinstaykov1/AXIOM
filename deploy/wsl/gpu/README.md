# WSL2 GPU device-isolation validation harness (rootless Podman + NVIDIA CDI)

Status: **executed 2026-12-12 on this host; the committed gate
`run-gpu-isolation.sh` exits `0` (PASS, 48 checks) on Ubuntu 24.04.5 WSL2 +
rootless Podman 4.9.3, with real llama.cpp CUDA inference inside the isolated
container.** Full adjudication: [`reports/gpu_isolation.md`](../../../reports/gpu_isolation.md)
and [`reports/gpu_isolation.json`](../../../reports/gpu_isolation.json).

This directory is a validation harness, not a product deployment. It closes the
"GPU device isolation NOT tested" gap recorded in `reports/gpu.md` by executing a
local LLM with an explicitly exposed NVIDIA GPU inside real rootless Podman and
checking the isolation contract on the result.

## What the PASS proves

* A rootless Podman container started from a **digest-pinned** Ubuntu 24.04 image
  with: read-only rootfs, `--network none`, `--cap-drop ALL`,
  `--security-opt no-new-privileges`, an explicit seccomp profile, PID and memory
  limits, non-root uid 65534, tmpfs `/tmp`, and only allow-listed read-only
  bind mounts (pinned model, llama.cpp binaries, cuBLAS/cudart bundle, WSL GPU
  driver libraries, one OpenMP runtime library).
* The only GPU device exposed is the **explicit CDI device
  `--device nvidia.com/gpu=all`**, which resolves to exactly one device node,
  `/dev/dxg` (10:258) - no `--privileged`, no host `/dev` wildcard, no
  `/dev/nvidia*`, no `/dev/dri`, no `/dev/kvm`, no `/dev/mem`.
* `nvidia-smi -L` inside the container reports exactly one GPU whose UUID equals
  the host GPU UUID.
* `CapEff = CapPrm = CapBnd = 0`, `Seccomp: 2`, `NoNewPrivs: 1`, one loopback
  interface, no routes, no host home/engine-socket mounts, and the container
  cannot create device nodes.
* The pinned llama.cpp b13171 Linux CUDA 12.8 build loads the pinned
  Qwen3-4B-Q4_K_M GGUF (read-only mount, SHA-256 re-verified inside the
  container) and runs inference with **all 37/37 layers offloaded to CUDA0**,
  observed on the host GPU (`memory.used` 1071 -> 3886 MiB during the run) and
  measured at ~146 generated tok/s inside the container.

## What it does NOT prove

* This is **WSL2**, not bare-metal Ubuntu: the GPU is paravirtualized through
  `/dev/dxg` and the driver libraries under `/usr/lib/wsl/`. Bare-metal
  `/dev/nvidia*` CDI behavior is not exercised and is not claimed.
* **Rootless cgroup v2 has no device controller filter** on this host
  (`cgroup.controllers = cpu memory pids`). Device isolation rests on: only
  allow-listed device nodes present, `CapEff=0` (cannot `mknod`), and seccomp -
  not on a cgroup device allowlist. This is a real limitation of rootless
  Podman, recorded in the report.
* The **vendor CDI spec cannot be used together with a read-only rootfs** on
  WSL2: `nvidia-ctk cdi generate` succeeds and rootless `--device
  nvidia.com/gpu=all` works with a writable rootfs, but the vendor
  `nvidia-cdi-hook create-symlinks` hook fails (`crun: error executing hook
  /usr/bin/nvidia-cdi-hook (exit code: 1)`) when the rootfs is read-only. The
  gate therefore installs a **hook-free CDI spec** and bind-mounts the same WSL
  driver directories read-only (exactly what the CDI spec would mount, same
  host paths, `ro`). See "CDI on WSL2" below.
* No AXIOM runtime-manager GPU integration is executed: the container is driven
  directly with Podman, not through `axiom-runtime`. No gateway `llama_local`
  GPU route is claimed for the isolated container path.
* One GPU, one model, one llama.cpp build, one host. No multi-GPU, tensor-split,
  performance, or safety claim.
* `nvidia-smi` memory accounting under the WDDM driver model is board-wide and
  process-type rows report `N/A`; the VRAM delta is corroborating evidence, not
  a per-process measurement.

## Environment actually used (captured facts)

| Fact | Value |
|---|---|
| Windows host | Windows 11 `10.0.26300.10248` (WSL `3.0.5.0`, WSLg `1.0.79`) |
| Distro | `Ubuntu 24.04.5 LTS` (noble), systemd running, cgroup v2 (`cgroup2fs`) |
| Kernel | `6.18.58.1-microsoft-standard-WSL2` (virtualized; not bare metal) |
| GPU | `NVIDIA GeForce RTX 4070 SUPER`, UUID `GPU-5a40d305-3b4e-875c-f3b0-36a3b724e463`, bus `00000000:01:00.0`, 12282 MiB |
| Driver / CUDA UMD | `610.88` / `13.3` (nvidia-smi reports; KMD 610.88) |
| GPU device model | WSL2 paravirt: `/dev/dxg` (char 10:258) plus `/usr/lib/wsl/lib` and `/usr/lib/wsl/drivers`; **no `/dev/nvidia*` nodes exist** |
| Podman | `4.9.3`, rootless=true, cgroup manager systemd, storage driver overlay; user `axiom` (uid 1000) with linger + subuid/subgid `100000:65536` |
| NVIDIA Container Toolkit | `nvidia-container-toolkit`, `nvidia-container-toolkit-base`, `libnvidia-container-tools`, `libnvidia-container1` all `1.20.2-1` |
| CDI | `nvidia-ctk cdi generate` auto-detects `mode 'wsl'`, selects `/dev/dxg`, generates `nvidia.com/gpu` spec v0.3.0 (150 host paths) |
| OpenMP runtime | host `libgomp1 14.2.0-4ubuntu2~24.04.2` (`libgomp.so.1.0.0` SHA-256 `9764c1d108d206ca681320d9111fbba20797e85e021198354dbc75a256dd1402`), bind-mounted read-only because the minimal Ubuntu base image does not ship it |
| GPU isolation property | **PASS** (executed 2026-12-12T04:02Z-04:03Z, gate exit `0`) |

## Pins used by the gate

| Artifact | Pin |
|---|---|
| Base image | `docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391` (image ID `c847a562cd51...`, 80,726,900 bytes, created 2026-11-23) |
| llama.cpp release | tag `b13171` (`https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/b13171`) |
| llama.cpp CUDA asset | `llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz`, 231,041,958 bytes, SHA-256 `cf3216ad10c759152cefae78fd99ed06c3463a0fbe0ca90d03acf237cf666742` (matches the GitHub release asset digest) |
| cudart/cuBLAS asset | `cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz`, 594,373,580 bytes, SHA-256 `ae71fc04fd352174d58f64280ffec8fef0b082e78abab54cf32b711581878699` |
| `llama-cli` | SHA-256 `f8ff1a440e49771e3f6457a746e5a1428ab8d879bd8b922acc8e0425f41ed818` (`version: build 13171, commit 88405c1af`, GNU 13.3.0 Linux x86_64) |
| `libggml-cuda.so` | SHA-256 `ad52200485399d2a8f8bc293a865cd94dc20c141458d395835a34c300514d8b2` |
| Model | `Qwen/Qwen3-4B-GGUF` revision `bc640142c66e1fdd12af0bd68f40445458f3869b`, file `Qwen3-4B-Q4_K_M.gguf`, 2,497,280,256 bytes, SHA-256 `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` (re-verified before and inside the container) |
| Seccomp profile | `/usr/share/containers/seccomp.json` from the Ubuntu packages, 16,401 bytes, SHA-256 `cc374cf23846ce1f62f4dc807a8e2b8673c783c6f56cb475467621035d281e6c` |
| CDI spec (installed) | `/etc/cdi/nvidia.yaml` + `/var/run/cdi/nvidia.yaml`, hook-free, 0.3.0, 150 host paths, SHA-256 `40d49d1f1be97289e1e62b75f559e346d905a043f5d264b64989e6712ee70a88` |
| CUDA runtime | official llama.cpp b13171 `cudart` bundle (CUDA 12.8 user-space runtime + cuBLAS); no CUDA toolkit/nvcc installed or needed |

Pins are written to `~/axiom-gpu/pins.env` by `prepare-gpu-artifacts.sh`; the
gate refuses to run (BLOCKED) if a pinned artifact is missing and FAILs if a
SHA-256 does not match.

## Rootless CDI on WSL2: what happens (diagnosed, captured)

1. `nvidia-ctk cdi generate --output=...` **succeeds** on WSL2 and auto-detects
   `mode 'wsl'`. It selects `/dev/dxg` as the only device node and the WSL
   driver-store libraries from `/usr/lib/wsl/drivers/nv_dispig.inf_amd64_*`.
   Evidence: `evidence/03b-toolkit-install-retry.log`, `evidence/20-setup-gpu.log`,
   `evidence/gate-cdi-generate.log`.
2. Rootless `podman run --device nvidia.com/gpu=all ... nvidia-smi -L` **works**
   with a writable rootfs and reports the single host GPU. Evidence:
   `evidence/07-cdi-run.txt`.
3. The vendor spec's `createContainer` hook `nvidia-cdi-hook create-symlinks`
   **fails whenever the rootfs is read-only** (it must create `/usr/bin/nvidia-smi`):
   `Error: OCI runtime error: crun: {"msg":"error executing hook
   \`/usr/bin/nvidia-cdi-hook\` (exit code: 1)",...}`. Evidence:
   `evidence/08-cdi-hook.txt`, `evidence/10-cdi-nohooks-isolation.txt`.
   Without the hook, only `libdxcore.so` is mounted under `/usr/lib/wsl/lib`, so
   `nvidia-smi` cannot resolve `libnvidia-ml.so` (evidence `11-cdi-ro-debug.txt`).
4. The workaround that the gate uses: regenerate the CDI spec with
   `--disable-hooks=all` (still the official `nvidia.com/gpu` CDI device, still
   `--device nvidia.com/gpu=all`, still only `/dev/dxg` exposed) and bind-mount
   `/usr/lib/wsl/lib` and `/usr/lib/wsl/drivers` read-only, which is exactly the
   driver-library content the hook-enabled spec would expose. Evidence:
   `evidence/12-cdi-combined.txt`, `evidence/14-inference.txt`,
   `evidence/23-gate-run.log`. The gate checks the installed spec is hook-free
   and prints a NOTE explaining why.

This is a platform-specific deviation, not a weakened check: the isolation
contract checks (device allow-list, capabilities, rootfs, network, mounts) are
strictly stronger than the hook-enabled CDI run, which needs a writable rootfs.

## Reproduce

All commands are non-interactive. `$REPO` is `/mnt/c/Users/marti/Downloads/dfg`.

1. Provision rootless Podman in Ubuntu 24.04 WSL2 (already done on this host by
   `deploy/wsl/setup-ubuntu2404.sh`; skip if present):

   ```powershell
   wsl.exe -d Ubuntu-24.04 -u root -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/setup-ubuntu2404.sh
   wsl.exe --terminate Ubuntu-24.04
   ```

2. One-time root setup: NVIDIA container toolkit 1.20.2, hook-free CDI spec,
   libgomp1. Records versions:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -u root -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/setup-gpu.sh
   ```

3. Prepare pinned artifacts (downloads ~825 MB, verified by SHA-256; copies the
   pinned model to ext4 for container mmap; pulls the digest-pinned image;
   writes `~/axiom-gpu/pins.env`):

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/prepare-gpu-artifacts.sh
   ```

4. Run the gate (exit `0` PASS / `1` FAIL / `2` BLOCKED) and capture evidence:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/run-gate-capture.sh
   ```

   Direct run without capture: `run-gpu-isolation.sh`.

5. Token scan of all artifacts:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/scan-tokens.sh
   ```

6. Cleanup (containers are removed by the gate's trap; images and pinned
   binaries are intentionally retained; the distro is left registered):

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash -c 'podman ps -a; podman rm -f $(podman ps -aq) 2>/dev/null; true'
   wsl.exe --terminate Ubuntu-24.04
   wsl.exe -l --running   # must list no running distros
   ```

## Gate checks (all PASS in the captured run)

Environment / pins: rootless Podman; digest-pinned image; model, seccomp and CDI
SHA-256 match pins; CDI spec hook-free; exactly 1 host GPU and its UUID;
`/dev/dxg` present; no host `/dev/nvidia*`; toolkit present; `nvidia-ctk cdi
generate` succeeds.

Inspect (engine truth from `podman inspect`): network none; read-only rootfs;
not privileged; cap-drop ALL (normalised default set) and no added caps;
no-new-privileges; seccomp profile applied; pids limit 63; memory and
memory-swap limits; non-root user 65534; devices == exactly
`/dev/dxg -> /dev/dxg`; CDI device in the recorded create command; no
`--privileged`; only allow-listed mounts; all inference/driver mounts
read-only; no host `/dev` wildcard; pinned model mounted read-only.

In-container probes: non-root; read-only rootfs and `ro` root mount;
`CapEff=CapPrm=CapBnd=0`; seccomp active; `no_new_privs`; only `lo` interface
and no routes; explicit `/dev/dxg` present; no `/dev/nvidia*`, `/dev/dri`,
`/dev/kvm`, `/dev/mem`; no host home; no engine sockets; cannot `mknod`; model
mount read-only.

GPU: exactly 1 GPU in container and UUID matches host; pinned model SHA-256
re-verified inside the container; llama.cpp build 13171; enumerates CUDA0;
`using device CUDA0`; `offloaded 37/37 layers to GPU`; non-zero CUDA0 model and
KV buffers; measured GPU generation tok/s; no CUDA error text; host VRAM delta
during inference.

Note: `evidence/22-gate-run.log` is the first gate run. It failed only because
the harness parsed the generation-t/s line from llama-cli's *stderr* while
llama-cli prints it on *stdout*; the parsing was fixed to read both streams and
the gate re-run (`evidence/23-gate-run.log`) passes. No check was weakened or
removed.

## Files

| File | Purpose |
|---|---|
| `setup-gpu.sh` | one-time root setup: NVIDIA toolkit 1.20.2, hook-free CDI spec install, libgomp1 |
| `prepare-gpu-artifacts.sh` | download + SHA-256 verify llama.cpp/cudart assets, copy + verify model, digest-pin image, copy seccomp, write `pins.env` |
| `run-gpu-isolation.sh` | the deterministic gate (exit 0 PASS / 1 FAIL / 2 BLOCKED) |
| `run-gate-capture.sh` | runs the gate, captures output + exact exit code into `evidence/` |
| `probe-env.sh` | read-only pre-setup environment facts (GPU, `/dev/dxg`, Podman, cgroup) |
| `capture-pins.sh` | captures every pin/hash used in the report |
| `capture-inspect.sh` | captures `podman inspect` truth for the gate container configuration |
| `inventory.sh` | post-gate container/image/artifact inventory (cleanup evidence) |
| `syntax-check.sh` | `bash -n` syntax check over every harness script |
| `scan-tokens.sh` | token/credential scan over the validation artifacts |
| `exploration/` | one-off probes that diagnosed the WSL2 device/CUDA/CDI behavior; their outputs are `evidence/02`-`evidence/16` |
| `evidence/` | captured command outputs (plain text / JSON / CSV) backing `reports/gpu_isolation.*` |

## Limitations (also in reports/gpu_isolation.md)

* WSL2 virtualized kernel and WSL2 paravirtualized GPU (`/dev/dxg`); not
  bare-metal Ubuntu, not a bare-metal `/dev/nvidia*` CDI test.
* Rootless Podman cannot delegate the cgroup v2 device controller; there is no
  per-device cgroup allowlist. Enforcement surface is: only allow-listed device
  nodes present, `CapEff=0` (no `mknod`), seccomp. Documented as a NOTE.
* The vendor CDI spec requires a writable rootfs because of its
  `nvidia-cdi-hook create-symlinks` hook; the gate uses a hook-free CDI spec
  plus read-only WSL driver-directory mounts. This is a deviation from the
  vendor install path, required by the read-only-rootfs contract.
* Boot-time/kernel-config differences vs. bare metal are not characterised.
* Single GPU / single model / single llama.cpp build / single host; no
  multi-GPU or tensor-split claim.
* `nvidia-smi` under WDDM reports board-wide memory and `N/A` per-process rows;
  the VRAM delta is corroborating, not per-process accounting.
* No AXIOM runtime-manager or gateway GPU path is executed in this harness; that
  remains out of scope (see `reports/gpu.md` for the Windows-native gateway GPU
  path, which has no isolation).
* Files under `/home/axiom/axiom-gpu` (~4.3 GB: 788 MB downloads, 282 MB
  llama.cpp, 829 MB cudart, 2.4 GB model) and the docker image are retained for
  reproducibility.

## Known WSL2/CDI caveat (added after the gate first re-run)

`/var/run/cdi/nvidia.yaml` may be (re)generated by a **rootful** `nvidia-ctk`
invocation (or by exploration). Podman merges this with `/etc/cdi`; its
`nvidia-cdi-hook create-symlinks` hook then fails on a **read-only rootfs**
with `OCI runtime error: crun: ... executing hook /usr/bin/nvidia-cdi-hook
(exit code: 1)`. This is not an isolation violation, but it makes the gate
unable to start the intended container. Check for it and remove the stale
hookful file as root before running the gate:

```bash
wsl.exe -d Ubuntu-24.04 -u root -- bash -lc 'rm -f /var/run/cdi/nvidia.yaml'
```

The gate detects this condition up front and exits 2 (BLOCKED) with the same
remediation message instead of failing mid-run. `scripts/verify.ps1` runs the
committed `clean-stale-cdi.sh` helper as WSL root before the gate to remove only
a hookful `/var/run/cdi/nvidia.yaml` automatically (noting when it does so in
the gate output is not required for correctness). `/etc/cdi/nvidia.yaml` (the
pinned hook-free spec used by the gate, SHA-256 in `pins.env`) is the source of
truth; `/run` is tmpfs and may reset on distro restart.

