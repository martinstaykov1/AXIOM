# AXIOM — Host Environment Probe

> **Status:** verified snapshot of the development host. Everything below was
> gathered by read-only probes on 2026-12-11. Where a fact could not be
> verified, it is labelled `UNVERIFIED` or `BLOCKED` — never assumed.
>
> **Probe:** delegated subagent `runtime-env-probe`; workspace
> `C:\Users\marti\Downloads\dfg`; host `M1`; user `marti`; workgroup
> `WORKGROUP`.
>
> **Probe window:** 2026-12-11 22:20–22:25 +03:00 (19:20–19:25 UTC).
> The repository was being initialised concurrently, so repo-local tooling
> changed *during* the probe (noted below where relevant).
>
> **Scope restrictions honoured:** this probe created exactly this file. It ran
> no `git` or `cargo` commands, installed nothing, changed no system settings,
> started no Docker engine/WSL distro, downloaded no model weights or large
> files, and inspected no credentials. A handful of local HTTP GETs against the
> already-running Ollama API were performed; they are read-only.

Status legend used throughout:

| Status | Meaning |
|---|---|
| `VERIFIED AVAILABLE` | A read-only check executed and succeeded on this host. |
| `ABSENT` | A check executed and the capability is not present. |
| `BLOCKED` | Cannot be executed here for OS/hardware/authorisation reasons (not "missing"), so no pass/fail claim is possible. |
| `UNVERIFIED` | Not executed or evidence insufficient; no claim made. |

---

## 1. Host facts (verified)

| Property | Observed value |
|---|---|
| Hostname / user | `M1` / `marti` (local account, workgroup `WORKGROUP`) |
| OS caption | Microsoft Windows 11 Pro (64-bit), build **10.0.26300.10248**, `DisplayVersion` **26H2**, `EditionID` Professional |
| OS install / last boot | 2026-09-11 / 2026-12-11 21:38 local |
| Model / firmware | Gigabyte **B760 DS3H**; American Megatrends BIOS **F7** (2023-10-16); **UEFI** boot |
| CPU | **Intel Core i7-14700F** (Raptor Lake), **20 cores / 28 logical processors**; WMI nominal `MaxClockSpeed` 2100 MHz (base, not boost) |
| RAM | **32 GiB** (34,187,214,848 B; 31.84 GiB visible): 2 × 16 GiB Kingston `KF560C30-16`, DDR5 **6000 MT/s** (2 DIMMs, both populated) |
| Page file | `C:\pagefile.sys`, 3,756 MB allocated, auto-managed; peak usage 39 MB |
| GPU | **NVIDIA GeForce RTX 4070 SUPER**, 12,282 MiB VRAM (12 GiB), driver **610.88**, `CUDA UMD Version: 13.3`, compute capability **8.9**, PCIe max gen 4 ×16, power cap 220 W, WDDM mode |
| Storage | C: (NTFS) 930.3 GB, **554.6 GB free** at first probe (553.9 GB at end — other agents were writing); D: (NTFS) 953.9 GB, **701.9 GB free** |
| Physical disks | KINGSTON `SNV3S1000G` 931.5 GB + SPCC M.2 PCIe SSD 953.9 GB (WMI shows `InterfaceType SCSI`; both are M.2/NVMe-class devices) |
| Hypervisor | `HypervisorPresent = True`; Hyper-V hypervisor components are *running* (see §2/§4) |
| Virtualisation-based security | **VBS running** (`VirtualizationBasedSecurityStatus = 2`); **HVCI / memory integrity running** (`SecurityServicesRunning = {2}`); code-integrity policy enforced (`= 2`) |
| Display | 1920 × 1080 at probe |
| Time zone | `Russian Standard Time` (UTC+03:00) |
| Windows Time service | **not started**; `w32tm /query /status` failed `0x80070426` ⇒ host clock not verifiably synchronised (`UNVERIFIED` accuracy) |
| Secure Boot | `Confirm-SecureBootUEFI` → *access denied* (requires admin) ⇒ `UNVERIFIED` |

GPU at probe time: 38 % utilisation, 1,457 MiB VRAM in use (Steam, Chrome,
Epic, Explorer — desktop apps, not AXIOM), 42 °C, 35.6 W. Remaining VRAM
headroom ≈ **10.7 GiB** for AXIOM inference work.

RAM headroom at probe: ~18.6 GiB free physical.

---

## 2. Caveats: misleading values and WMI quirks observed

These matter because a naive reading of `Get-CimInstance` output would produce
**wrong** conclusions.

1. **`Win32_VideoController.AdapterRAM` reports 4 GB for this 12 GB card.**
   WMI `AdapterRAM` is a 32-bit field; 12,282 MiB overflows and is truncated.
   `nvidia-smi` reports `12282 MiB` correctly. Do not use WMI `AdapterRAM`.
2. **`Win32_Processor` says virtualisation is disabled, but the hypervisor is
   running.** `VirtualizationFirmwareEnabled`, `VMMonitorModeExtensions` and
   `SecondLevelAddressTranslationExtensions` are all `False`, while
   `Win32_ComputerSystem.HypervisorPresent = True`, VBS/HVCI are running and
   WSL2 works. When a Hyper-V-based hypervisor (VBS/WSL2/VMP) owns VT-x, WMI
   reports these flags as `False`. **Positive evidence of virtualisation here
   is `HypervisorPresent=True` + WSL2/VBS functioning**, not the WMI flags.
   BIOS-level VT-x/VMX state was therefore not readable non-elevated
   (`UNVERIFIED` at firmware level).
3. **Windows edition strings disagree.** `Win32_OperatingSystem.Caption` and
   `Get-ComputerInfo.OsName` say *Microsoft Windows 11 Pro*, while the
   registry `ProductName` and `Get-ComputerInfo.WindowsProductName` say
   *Windows 10 Pro* (`WindowsVersion: 2009`). The legacy registry
   `ProductName` value is misleading on Windows 11. Treat the host as
   **Windows 11 Pro 26H2, build 26300.10248**.
4. **`Get-ComputerInfo` HAL version (10.0.26100.1) lags the OS build** — normal,
   not a mismatch to act on.
5. **WSL CLI writes UTF-16LE.** Piped through PowerShell the output looks
   NUL-spaced; meanings were decoded from the observed content.
6. **`MaxClockSpeed` is the nominal/base clock**, not the boost clock.
7. **Ordering/exit-code noise:** `cmake --version` printed `4.4.2` correctly but
   the pipeline reported `$LASTEXITCODE = -1`; native-command exit codes after
   `| Out-String` should be treated as unreliable. `Get-WindowsOptionalFeature`
   (`-Online` needs elevation) returned a parameter-conversion error when given
   multiple feature names, so the non-elevated `Win32_OptionalFeature` query was
   used instead for optional-feature state.
8. **`Get-ComputerInfo` is slow** (tens of seconds); targeted CIM queries were
   used for most facts.

---

## 3. Toolchain snapshot

### 3.1 Rust / build tooling

| Item | Observed |
|---|---|
| rustc / cargo | **1.99.0** (2026-09-28); GNU host `x86_64-pc-windows-gnu`, LLVM 23.1.1 (verified with `rustc --version -v`) |
| Rust toolchains installed | `stable-x86_64-pc-windows-gnu` (default), `stable-x86_64-pc-windows-msvc`, **`1.99.0-x86_64-pc-windows-gnu`**, `1.99.0-x86_64-pc-windows-msvc` |
| Active toolchain *in the repo* | **`1.99.0-x86_64-pc-windows-gnu`**, via rustup **directory override** for `C:\Users\marti\Downloads\dfg` (set by the lead during this probe; at probe start the repo resolved to `1.99.0-x86_64-pc-windows-msvc` via `rust-toolchain.toml`) |
| Components (GNU 1.99.0) | cargo, clippy, rustc, rustfmt, rust-std gnu, **rust-mingw** (self-contained linker libs), rust-docs, rust-std-unknown-none |
| MSVC build tools | **ABSENT** — no Visual Studio, no Windows SDK, no `vswhere.exe`, no `link.exe`/`lib.exe`/`cl.exe`/`rc.exe`/`clang-cl.exe` anywhere in PATH or `Program Files`; `C:\Program Files (x86)\Microsoft Visual Studio` and `C:\Program Files (x86)\Windows Kits\10` do not exist |
| Other compilers | `gcc`/`g++` **16.2.0** (MinGW-W64 UCRT POSIX SEH, WinLibs), `ld.exe`, `cmake` **4.4.2**, `ninja` **1.13.2** |
| Cargo subcommands | `cargo-audit` **0.22.2** present; **`cargo-deny` absent** (exit 101 "no such command"); **`cargo-fuzz` absent** (exit 101); `cargo miri` listed; `cargo fmt`/`clippy` available for the GNU toolchain |
| `rust-toolchain.toml` (repo) | pins `channel = "1.99.0"`, profile minimal, components rustfmt+clippy — **resolves to the MSVC host on this machine unless the local directory override exists**, and MSVC linking is impossible here. Reproducibility risk, see §8. |

> The lead's own bootstrap evidence (`EVIDENCE.md` E0.3) reports that the GNU
> toolchain compiles and runs a hello-world binary and that the MSVC toolchain
> fails with `linker link.exe not found`. This probe did not run `cargo` or
> compile anything (out of scope); it verified the toolchain/target/linker
> facts above only.

### 3.2 Python

| Item | Observed |
|---|---|
| Interpreter | **Python 3.12.10** (CPython, MSC v.1943 64-bit) at `C:\Users\marti\AppData\Local\Programs\Python\Python312\python.exe` |
| Other interpreters | `py -0p`: 3.12 (default), 3.10, 3.8; uv-managed CPython 3.12.14 and 3.11.16 |
| pip | **25.0.1**; no pip config overrides (default PyPI index) |
| venv | `python -m venv --help` exit 0 (creatable; no venv was created by this probe) |
| uv | **0.12.13** (`uv.exe`, `uvx.exe` on PATH) |
| HF CLI | `hf` and `huggingface-cli` on PATH |
| Packages (verified importable) | `torch 2.14.1+cpu` (**CPU-only** build), `transformers 5.20.1`, `httpx 0.28.1`, `pytest 9.1.1`, `numpy 2.5.4`, `huggingface_hub 1.33.0`, `tokenizers 0.23.3`, `uvicorn 0.54.0`, `pydantic 2.14.1`, `psutil 7.2.2`; also `datasets 5.1.0`, `diffusers 0.41.0`, `accelerate 1.15.0`, `bitsandbytes 0.50.2` |
| PyTorch CUDA | `torch.version.cuda = None`, `torch.cuda.is_available() = False`, device count 0; MKL-DNN available; `torch.compile` available |

### 3.3 Node / frontend

| Item | Observed |
|---|---|
| Node | **v24.19.0** (winget LTS install) |
| npm | **11.17.0** |
| pnpm | **ABSENT** (`pnpm` not on PATH); `corepack` 0.35.0 present but not enabled — `corepack enable pnpm` would write shims and was not done |
| npx | available |

### 3.4 Java / TLA+ / TLC (Phase 1 formal tooling)

| Item | Observed |
|---|---|
| System Java | **ABSENT** — no `java` on PATH; no `C:\Program Files\Java`, Eclipse Adoptium, Zulu, Corretto, `~/.jdks`, JetBrains dirs; no `java.exe` under `Program Files`/`LocalPrograms` (depth 4) |
| Project-local JDK | **Present**: `C:\Users\marti\Downloads\dfg\.tools\jdk-21.0.13.1+2\` — Eclipse Temurin **OpenJDK 21.0.13.1+2 LTS**; `java.exe -version` exit 0 |
| TLA+ tools | **Present**: `.tools\tla2tools.jar` (downloaded as `tla2tools-v1.7.4.jar`, 2.17 MB); `java -cp .tools\tla2tools.jar tlc2.TLC -help` printed **"TLC … Version 2.19 of 08 August 2024"** (exit 1 is TLC's normal usage exit, not a failure) |
| Setup mechanism | `scripts/setup_formal.ps1` (11,253 B) provisions the pinned JDK + tla2tools into git-ignored `.tools/` with SHA-256 pins (tla2tools additionally checked against published SHA-1); no system-wide changes |
| Formal specs | `formal/smoke/Smoke.tla`, `formal/smoke/Smoke.cfg` exist |
| TLC model-check run | **`UNVERIFIED` at probe time** — owned by the concurrent `formal-tooling` agent; this probe only proved the JVM/jar execute (help banner) and did not write TLC state directories |

Note: `.tools/` is git-ignored, so a clean checkout requires network access to
re-provision JDK+TLA+ tools via the setup script (network verified, §6).

### 3.5 Everything else on PATH

| Tool | Version / status |
|---|---|
| git | 2.55.0.windows.3 |
| git-lfs | **3.7.1** available (relevant for model weights later) |
| curl | 8.23.0 (Schannel TLS, HTTP/2 capable) |
| tar | bsdtar 3.8.9 |
| 7-Zip | not on PATH (Docker Desktop bundles a private `7zr.exe`) |
| Java | absent system-wide (project-local `.tools` JDK only, §3.4) |
| Ollama | **0.40.21**, installed per-user and currently **running** (see §5.2) |

---

## 4. Linux / OS-isolation environment

This is the critical area for AXIOM Phase 4: the reference deployment is
**Linux + rootless Podman**, and this is a Windows host.

### 4.1 WSL2

| Item | Observed |
|---|---|
| WSL platform | **VERIFIED AVAILABLE** — `wsl --version` exit 0: WSL **3.0.5.0**, kernel **6.18.58.1-1**, WSLg 1.0.79, MSRDC 1.2.7391, Direct3D 1.611.1, DXCore 10.0.26100.1, Windows 10.0.26300.10248 |
| WSL app provenance | Store app `MicrosoftCorporationII.WindowsSubsystemForLinux` 3.0.5.0, `C:\Program Files\WSL` |
| `wsl --status` | exit 0; default distribution `docker-desktop`, default version 2; WSL1 unsupported message (WSL1 optional component not installed) |
| `wsl -l -v` | exit 0; **only** `docker-desktop` (State `Stopped`, Version 2) |
| Ubuntu distro | **ABSENT** — no Ubuntu (or any general-purpose) distribution installed |
| `wsl --list --online` | exit 0; catalogue reachable, includes **Ubuntu-24.04**, Ubuntu-26.04, Ubuntu-22.04, Debian, etc. (not installed) |
| VirtualMachinePlatform | **Installed** (Win32_OptionalFeature state 1) |
| `Microsoft-Windows-Subsystem-Linux` optional feature | Absent — expected: WSL comes from the Store package here |
| `.wslconfig` | absent (WSL defaults apply; resource limits not configured here) |
| VHDXs | `C:\Users\marti\AppData\Local\Docker\wsl\disk\docker_data.vhdx` 77.67 GB; `...\wsl\main\ext4.vhdx` 0.09 GB (Docker Desktop's distro storage) |

**Not tested by this probe:** booting the `docker-desktop` distro (`wsl -d
docker-desktop -- uname -a`). It is a special minimal distro managed by Docker
Desktop, not a suitable general-purpose Linux environment, and starting it is a
state change outside this read-only scope. Therefore **Linux namespaces,
cgroups v2 and seccomp were not executed and remain `UNVERIFIED`** on this
host — no namespace/isolation claim can be made.

### 4.2 Docker Desktop / engine

| Item | Observed |
|---|---|
| Docker CLI | **installed** — `C:\Users\marti\AppData\Local\Programs\DockerDesktop\resources\bin\docker.exe`, **Docker version 29.9.2** (build a82e528), client API 1.56, Go 1.26.10, windows/amd64 |
| Engine daemon | **NOT running** — `docker version` fails: `failed to connect to the docker API at npipe:////./pipe/dockerDesktopLinuxEngine … The system cannot find the file specified.` (exit 1); `docker info --format json` returns stub JSON with empty fields (`ServerVersion: ""`, `OperatingSystem: ""`, `NCPU: 0`, etc.) and exit 1 |
| Contexts | `default` (npipe docker_engine) and `desktop-linux *` (npipe dockerDesktopLinuxEngine); current context in `~/.docker/config.json` = `desktop-linux` |
| Docker Desktop app | installed per-user (`Docker Desktop.exe`, `DockerCli.exe`, `com.docker.service` file bundled); an **autostart Run entry exists**, but no Docker Windows service is registered and no Docker processes were running at probe — the engine appears never initialised / not started |
| WSL integration | backend distro `docker-desktop` is **Stopped** (see §4.1) |

Conclusions: the *client* is present, but **the Docker engine capability is not
available on this host right now** (starting Docker Desktop is a GUI/state
change and was not attempted). More importantly, **Docker is not Podman**: even
a running Docker Desktop engine would not satisfy AXIOM's rootless-Podman
requirement.

### 4.3 Podman

| Check | Result |
|---|---|
| `Get-Command podman` / `podman --version` | **ABSENT** (not on PATH) |
| Common paths | absent: `C:\Program Files\RedHat\Podman\podman.exe`, `C:\Program Files (x86)\RedHat\Podman\podman.exe`, `C:\Users\marti\AppData\Local\Programs\Podman\podman.exe`, `C:\Program Files\Podman\podman.exe` |
| `winget list --name Podman` (read-only) | "No installed package found matching input criteria." (exit `-1978335212`) |
| Podman Desktop | not detected |

**Rootless Podman on Windows is not a real capability.** Podman needs Linux
user namespaces + a Linux user identity; on Windows it would have to run inside
WSL2/a Linux VM. The project's reference target (Linux + rootless Podman) is
therefore **`BLOCKED` on this host** until a Linux userspace is installed and
verified.

### 4.4 Windows isolation primitives (for completeness — not substitutes)

| Feature | State |
|---|---|
| Hypervisor / VBS / HVCI | **running** (`HypervisorPresent=True`, VBS status 2, HVCI service 2) even though the full Hyper-V feature set is absent |
| `Microsoft-Hyper-V*` optional features | **Absent** (all variants) |
| `VirtualMachinePlatform` | Installed |
| `Containers*` features (incl. `Containers-DisposableClientVM` = Windows Sandbox) | **Absent** — `WindowsSandbox.exe` / `WindowsSandboxClient.exe` do not exist |
| `vmcompute` / `HvHost` / `WSLService` services | Running (VMP/WSL plumbing) |
| Windows Sandbox | **ABSENT** |
| AppContainer / job-object containment | not probed ⇒ `UNVERIFIED` |

Windows-native containment (job objects, AppContainer, restricted tokens) does
**not** provide Linux namespace/cgroup/seccomp semantics or a Linux UID
boundary, so it cannot be substituted for the Phase 4 isolation gates. The
project's fail-closed `BLOCKED` behaviour on Windows is the correct path.

---

## 5. GPU, CUDA and local inference

### 5.1 GPU / CUDA toolchain

| Item | Observed |
|---|---|
| GPU | RTX 4070 SUPER, 12,282 MiB, compute capability 8.9, driver **610.88**, `nvidia-smi` reports **CUDA UMD Version 13.3** |
| `nvidia-smi` | available at `C:\Windows\System32\nvidia-smi.exe` (exit 0) |
| `nvcc` | **ABSENT** (not on PATH) |
| CUDA Toolkit | **ABSENT** — no `C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA`, no `C:\Program Files\NVIDIA Corporation\CUDA` |
| CUDA SDK headers/libraries for building | **ABSENT** |
| Driver-provided CUDA runtime | Present via the display driver (UMD 13.3); driver supports CUDA 12.x/13.x runtime DLLs that ship with applications |
| PyTorch CUDA | **ABSENT** — installed torch is CPU-only (`2.14.1+cpu`) |
| MSVC (needed for Windows CUDA compilation) | **ABSENT** (§3.1) |

⇒ A **CUDA build from source is `BLOCKED`** on this host (no toolkit, no MSVC),
but **prebuilt CUDA-enabled binaries can run** (driver runtime present). This
was evidenced indirectly, see §5.2.

### 5.2 llama.cpp / Ollama

| Item | Observed |
|---|---|
| Standalone `llama-server.exe` / `llama-cli.exe` | **ABSENT** — none on PATH, none in common dirs (`C:\llama.cpp`, `~\llama.cpp`, `~\Downloads\llama.cpp`, `C:\Program Files\llama.cpp`, `C:\tools\llama.cpp`, `~\src\llama.cpp`); recursive search found no standalone build |
| GGUF model weights | **ABSENT** — no `.gguf` under scanned model dirs; no blobs in Ollama store |
| Ollama | **0.40.21 installed and running**: processes `ollama` (PID 25572) + `ollama app`; API listens on **127.0.0.1:11434**; `GET /api/version` → `{"version":"0.40.21"}`; `GET /api/tags` → `{"models":[]}`; `ollama ps` empty |
| Bundled llama.cpp | `C:\Users\marti\AppData\Local\Programs\Ollama\lib\ollama\llama-server.exe` — **version 1.1.0-dev (build 1, commit 59b716523)**, built with Clang 18.1.8 for Windows AMD64. This is an internal Ollama component, not a pinned/standalone llama.cpp release |
| Bundled GPU backends | `cuda_v12\ggml-cuda.dll` (451 MB, cuBLAS-12), `cuda_v13\ggml-cuda.dll` (172 MB, cuBLAS-13 + nvrtc 13), `vulkan\ggml-vulkan.dll` (39.6 MB), `rocm_v7_1\ggml-hip.dll` (648 MB). CPU backends include `ggml-cpu-alderlake.dll` etc. |
| Evidence CUDA works on this GPU | Ollama `server.log` contains a past run on this host (2026-12-11T21:42:23+03:00): `load_tensors: offloading 16 repeating layers to GPU`, `CUDA0 model buffer size = 2803.99 MiB`, `CUDA0 KV buffer size = 4096.00 MiB`, `mtmd_backends: using CUDA0 backend`, `model=…/mimo-v2.6`. So a **prebuilt CUDA llama.cpp backend has executed on this RTX 4070 SUPER** — but not via AXIOM, and the model is no longer in the local store |
| Model weights present | **ABSENT** (no GGUF, Ollama list empty) |

For planning: a **CPU-only reference path is the safe default**. A GPU path is
feasible with prebuilt CUDA binaries (no toolkit/MSVC required), but it is not
a locally-built, pinned AXIOM artifact yet. VRAM headroom at probe ≈ 10.7 GiB
(1,457 MiB already used by desktop apps).

---

## 6. Network egress (read-only HEAD/GET probes, no downloads)

No proxy environment variables were set. TLS via Windows Schannel worked with
no certificate errors. All probes used `curl.exe … --max-time 20-25`.

| Target | Result | Latency / notes |
|---|---|---|
| `https://github.com` | **HTTP 200** | 0.43 s; DNS 140.82.121.3 |
| `https://index.crates.io/config.json` | **HTTP 200** | 0.26 s; body `{"dl":"https://static.crates.io/crates","api":"https://crates.io"}`; DNS 146.75.2.137 |
| `https://static.crates.io/crates/serde/serde-1.0.219.crate` | **HTTP 206** | Range request returned 78,983 B (the whole small crate) in 0.21 s — actual crate downloads work |
| `https://huggingface.co` | **HTTP 200** | 0.25 s; DNS 18.165.72.124 |
| `https://huggingface.co/api/models?limit=1` | **HTTP 200** | 0.27 s |
| `https://registry-1.docker.io/v2/` | **HTTP 401** | 0.72 s — expected for unauthenticated `/v2/`; Docker Hub **reachable** |
| `https://pypi.org/simple/` | **HTTP 200** | 2.96 s first request; `https://pypi.org/pypi/pip/json` also 200 |
| `https://registry.ollama.ai/v2/` | HTTP 404 | 0.51 s — host reachable (404 for that path is expected) |
| `https://objects.githubusercontent.com/` | HTTP 404 | 0.19 s — reachable (GitHub release asset CDN) |

Caveat: no large download was performed (out of scope), so **throughput was not
measured**; only small-object latency and reachability are verified. Crate
downloads, Hugging Face model downloads, PyPI installs and GitHub releases all
appear reachable.

---

## 7. Commands executed (verbatim, read-only)

Representative command set (all read-only; no installs, no `cargo`/`git`, no
engine start, no WSL distro boot). Outputs are summarised in the tables above;
huge outputs were truncated deliberately.

```powershell
# OS / hardware
Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber,OSArchitecture,InstallDate,LastBootUpTime,TotalVisibleMemorySize,FreePhysicalMemory | Format-List
Get-CimInstance Win32_ComputerSystem | Select-Object Manufacturer,Model,HypervisorPresent,NumberOfLogicalProcessors,TotalPhysicalMemory | Format-List
Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,VirtualizationFirmwareEnabled,VMMonitorModeExtensions,SecondLevelAddressTranslationExtensions | Format-List
Get-CimInstance Win32_PhysicalMemory | Select-Object DeviceLocator,PartNumber,Capacity,Speed,ConfiguredClockSpeed
Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,AdapterRAM
Get-CimInstance Win32_LogicalDisk | Select-Object DeviceID,@{n='SizeGB';e={[math]::Round($_.Size/1GB,1)}},@{n='FreeGB';e={[math]::Round($_.FreeSpace/1GB,1)}}
Get-CimInstance Win32_PageFileUsage | Select-Object Name,AllocatedBaseSize,CurrentUsage,PeakUsage
Get-CimInstance -ClassName Win32_DeviceGuard -Namespace root\Microsoft\Windows\DeviceGuard | Select-Object VirtualizationBasedSecurityStatus,SecurityServicesConfigured,SecurityServicesRunning
Get-CimInstance Win32_OptionalFeature | Where-Object { $_.Name -match 'Sandbox|Hyper-V|Containers|VirtualMachinePlatform|Subsystem' } | Select-Object Name,InstallState
Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' | Select-Object ProductName,EditionID,DisplayVersion,CurrentBuild,UBR
Confirm-SecureBootUEFI            # access denied (needs admin)
w32tm /query /status              # 0x80070426 service not started

# GPU / CUDA
nvidia-smi --query-gpu=name,driver_version,memory.total,memory.used,utilization.gpu,temperature.gpu,power.draw,compute_cap --format=csv
nvcc --version                    # not found
Get-Command nvidia-smi, nvcc

# WSL
wsl --status; wsl -l -v; wsl --version; wsl --list --online
Get-AppxPackage -Name '*WindowsSubsystemForLinux*'
Test-Path C:\Users\marti\.wslconfig
Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss

# Containers
docker --version; docker version; docker info --format json; docker context ls
Get-Command podman; Test-Path 'C:\Program Files\RedHat\Podman\podman.exe'
winget list --name Podman
Get-Command 7z

# Python
python -c "import sys; print(sys.version); print(sys.executable)"
python -c "import importlib; [print(m, getattr(importlib.import_module(m),'__version__','?')) for m in ['torch','transformers','httpx','pytest','numpy']]"
python -c "import torch; print(torch.__version__, torch.version.cuda, torch.cuda.is_available())"
python -m pip --version; python -m venv --help; py -0p

# Rust / native build tooling
rustup show; rustup toolchain list -v; rustup override list
rustc --version -v; cargo --version
rustup component list --toolchain 1.99.0-x86_64-pc-windows-gnu --installed
Get-Command cmake,ninja,gcc,g++,cl,link.exe,msbuild,vswhere
Test-Path 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
cargo audit --version; cargo deny --version; cargo fuzz --version

# Java / TLA+
Get-Command java; Get-Command tlc
& 'C:\Users\marti\Downloads\dfg\.tools\jdk-21.0.13.1+2\bin\java.exe' -version
& '…\jdk-21.0.13.1+2\bin\java.exe' -cp 'C:\Users\marti\Downloads\dfg\.tools\tla2tools.jar' tlc2.TLC -help

# llama.cpp / Ollama
Get-Command llama-server, llama-cli
Get-ChildItem C:\Users\marti\AppData\Local\Programs\Ollama\lib\ollama
& '…\Ollama\lib\ollama\llama-server.exe' --version
ollama --version; ollama ps
curl.exe -sS --max-time 10 http://127.0.0.1:11434/api/version
curl.exe -sS --max-time 10 http://127.0.0.1:11434/api/tags
Get-Content C:\Users\marti\AppData\Local\Ollama\server.log -Tail 400   # filtered for GPU lines

# Network egress
curl.exe -sS -o NUL -w 'http=%{http_code} time=%{time_total}s' --max-time 25 -L https://github.com
curl.exe -sS -o NUL -w 'http=%{http_code} time=%{time_total}s' --max-time 25 -L https://index.crates.io/config.json
curl.exe -sS -o NUL -w 'http=%{http_code} time=%{time_total}s' --max-time 25 -L https://huggingface.co
curl.exe -sS -o NUL -w 'http=%{http_code} time=%{time_total}s' --max-time 25 -L https://registry-1.docker.io/v2/
curl.exe -sS -o NUL -w 'http=%{http_code} time=%{time_total}s' --max-time 25 -L https://pypi.org/simple/
curl.exe -sS -o NUL -r 0-1048575 -w 'http=%{http_code} bytes=%{size_download}' --max-time 30 https://static.crates.io/crates/serde/serde-1.0.219.crate

# Misc tooling / time
git --version; git lfs version; curl.exe --version; tar --version
node --version; npm --version; pnpm --version; corepack --version
Get-Date -Format o; (Get-Date).ToUniversalTime().ToString('o'); Get-TimeZone
```

Semantics note: several checks are **negative findings** and are recorded as
such, with their exit codes: Docker engine connection failure (exit 1),
`cargo deny`/`fuzz` "no such command" (exit 101), `winget list --name Podman`
"not found" (exit `-1978335212`), `w32tm` service-not-started
(`0x80070426`), `Confirm-SecureBootUEFI` access denied.

---

## 8. Capability matrix (this host, this snapshot)

### 8.1 Required project capabilities

| Capability | Status | Evidence / notes |
|---|---|---|
| **Rootless Podman** | **ABSENT** | Not on PATH / not in common install paths; `winget list` finds no package. On Windows Podman requires a Linux VM/WSL2 user namespace; reference target unavailable. |
| **Docker engine** | **ABSENT** (CLI installed, daemon not running) | Docker CLI 29.9.2 installed; daemon pipe `dockerDesktopLinuxEngine` missing; `docker version` exit 1; WSL `docker-desktop` distro stopped; Docker Desktop engine never initialised. Even if started, Docker ≠ Podman. |
| **WSL2** | **VERIFIED AVAILABLE** | WSL 3.0.5.0, kernel 6.18.58.1-1, `VirtualMachinePlatform` installed; `wsl --status/-l -v/--version` all exit 0; only the special `docker-desktop` distro exists (stopped). No general-purpose distro booted. |
| **Ubuntu distro (24.04)** | **ABSENT** | `wsl -l -v` lists only `docker-desktop`; `wsl --list --online` shows Ubuntu-24.04 is available but not installed. Nothing was installed by this probe. |
| **Java / TLC toolchain** | **VERIFIED AVAILABLE (project-local); system Java ABSENT** | `.tools/jdk-21.0.13.1+2` (Temurin 21.0.13.1+2 LTS) + `.tools/tla2tools.jar` v1.7.4; `java -version` exit 0; TLC 2.19 (2024-08-08) banner printed. System-wide Java absent by design. TLC smoke **run** still `UNVERIFIED` (other agent). |
| **CUDA toolchain (nvcc / SDK)** | **ABSENT** | No `nvcc`; no CUDA Toolkit directories; no MSVC to compile CUDA even if toolkit were added. Driver 610.88 / CUDA UMD 13.3 runtime only. |
| **llama.cpp binaries** | **ABSENT** (standalone) | No `llama-server.exe`/`llama-cli.exe` on PATH or common dirs; no GGUF weights. Ollama's bundled `llama-server` 1.1.0-dev does exist but is an internal component, not a pinned standalone build. |
| **PyTorch** | **VERIFIED AVAILABLE (CPU-only)** | `torch 2.14.1+cpu` importable; `torch.version.cuda=None`, `torch.cuda.is_available()=False`. CUDA PyTorch wheels absent. |
| **Network egress — GitHub / Hugging Face / crates.io** | **VERIFIED AVAILABLE** | GitHub 200; HF 200 (+API 200); crates.io index 200 and static crate download 206; PyPI 200; Docker Hub 401 (reachable); no proxy; TLS clean. No large-download throughput measured. |

### 8.2 Additional environment capabilities relevant to the phase plan

| Capability | Status | Evidence / notes |
|---|---|---|
| Linux user namespaces / cgroups v2 / seccomp (executed) | **BLOCKED** | No general-purpose Linux userspace; `docker-desktop` distro not booted (read-only scope); no Podman. Cannot be probed ⇒ no isolation PASS claim possible. |
| OS-identity isolation (non-root UID, read-only rootfs, no host home, no engine socket) | **BLOCKED** | Same as above; Windows-native containment is not a substitute. Windows fail-closed behaviour remains testable. |
| Docker Desktop / Docker integration path | **UNVERIFIED** (installed, never started) | Could potentially provide a Linux container runtime after user starts Docker Desktop, but it is not rootless Podman and was not started. |
| Windows Sandbox / `Containers-DisposableClientVM` | **ABSENT** | Optional features absent, `WindowsSandbox.exe` absent. |
| Hypervisor / VBS / HVCI | **VERIFIED AVAILABLE** (running) | `HypervisorPresent=True`, VBS status 2, HVCI `{2}`. Note: full Hyper-V optional features are absent. |
| Secure Boot state | **UNVERIFIED** | Admin required; probe denied. |
| MSVC build tools (`link.exe`, Windows SDK, `cl.exe`, vswhere) | **ABSENT** | No VS/Windows Kits/Installer dirs or executables. |
| GNU native build stack (rustc 1.99.0 gnu, gcc 16.2.0, cmake 4.4.2, ninja 1.13.2) | **VERIFIED AVAILABLE** | `rustc --version -v` shows host `x86_64-pc-windows-gnu`; components rustfmt/clippy installed; `rust-mingw` present; gcc/ld present. |
| `cargo-audit` | **VERIFIED AVAILABLE** | `cargo audit --version` → 0.22.2, exit 0. |
| `cargo-deny` | **ABSENT** | `cargo deny --version` exit 101. Installable via `cargo install cargo-deny` (network verified); not installed by this probe. |
| `cargo-fuzz` | **ABSENT** | `cargo fuzz --version` exit 101. |
| git-lfs | **VERIFIED AVAILABLE** | 3.7.1 (weights/downloads path for later phases). |
| Node.js / npm | **VERIFIED AVAILABLE** | Node v24.19.0, npm 11.17.0. `pnpm` **ABSENT**; corepack 0.35.0 available but not enabled. |
| Python test/dev stack | **VERIFIED AVAILABLE** | Python 3.12.10, pip 25.0.1, venv creatable, pytest 9.1.1, httpx 0.28.1, uv 0.12.13, hf CLI. |
| Ollama local runtime/API | **VERIFIED AVAILABLE (running)**; no models | 0.40.21, loopback 127.0.0.1:11434, `/api/tags` empty. External service, not part of AXIOM; see §9. |
| GPU CUDA inference via prebuilt backend | **VERIFIED (historical log); not re-run by probe** | Ollama CUDA0 buffers loaded for `mimo-v2.6` earlier on 2026-12-11 (server.log). Fresh end-to-end inference not executed. |
| Model weights (Qwen GGUF, Granite Guardian) | **ABSENT** | No `.gguf` files found; Ollama store empty; HF gated access/credentials `UNVERIFIED`. |
| Windows Time sync | **ABSENT** (service not started) | `w32tm` error `0x80070426`; clock accuracy unverified. Gate timestamps should record UTC as observed; do not claim synced time. |

---

## 9. Implications for the AXIOM phase plan

Mapping to `PLAN.md` phases and the gate suite in `AGENTS.md`/`scripts/verify.ps1`:

| Phase / gate | Local executability on this host | Rationale |
|---|---|---|
| Phase 1 — TLA+ smoke / TLC | **RUNNABLE** | Repo-local Temurin 21 + tla2tools 1.7.4 verified working (TLC 2.19 banner); the smoke run must still be executed and captured by the formal-tooling workstream. |
| Phase 2–3 — Rust core/policy/broker: `cargo fmt --check`, clippy `-D warnings`, tests, release build | **RUNNABLE with GNU toolchain** (MSVC variant `BLOCKED`) | 1.99.0 gnu + rustfmt/clippy present, directory override active; MSVC linker and Windows SDK absent. Must be captured in `reports/gates.json` with the toolchain host noted. |
| Phase 3 — SQLite/broker integration + crash-recovery tests | **LIKELY RUNNABLE**, `UNVERIFIED` | Rust build stack present; SQLite build scripts need a C compiler (`gcc`/rust-mingw present). Not executed here. |
| Phase 4 — OS isolation (`isolation` gates: network off, ro rootfs, caps dropped, non-root UID, no host home, no engine socket) | **BLOCKED** | No Linux userspace / rootless Podman. Must emit explicit `BLOCKED` rows; the Windows fail-closed path and negative test *are* locally testable. Do **not** substitute Docker Desktop or a Windows job object. |
| Phase 5 — gateway/adapters, TLS-pinned client, synthetic HTTPS upstream | **RUNNABLE** | Loopback networking and TLS work locally; egress verified; no privileges needed. |
| Phase 6 — guards: unit/fixture tests | **RUNNABLE** | Python stack + fixtures present. |
| Phase 6 — real Granite Guardian 3.1 2B service evaluation | **UNVERIFIED / partially BLOCKED** | Weights absent; CPU-only PyTorch; project requires an isolated Linux service (BLOCKED). A real-model run on Windows without OS isolation would not satisfy the gate as specified — record it as `UNVERIFIED` until weights + isolation are available. |
| Phase 7 — typed tools + Python SDK against live gateway | **RUNNABLE** | Python/pytest/httpx on loopback; fixtures directory present. |
| Phase 8 — CLI + dashboard | **RUNNABLE (with npm, not pnpm)** | Node 24.19.0/npm 11.17.0; pnpm absent (corepack shim could be enabled — state change, not done). Dashboard render/screenshot verification is feasible. Admin Unix-socket 0600 gate is Linux-only ⇒ on Windows best-effort/`BLOCKED` per PLAN. |
| Phase 9 — evaluation (fixtures, synthetic/controlled benchmarks) | **PARTIAL** | Fixture-based and synthetic arms runnable; real-model / AgentDojo-style arms need weights + inference engine; isolation-dependent arms `BLOCKED`. |
| Phase 10 — perf/release: `cargo audit`, `cargo deny check`, TLC, Python tests, integration, isolation tests, benchmarks | **PARTIAL** | `cargo audit` available; `cargo deny` absent (installable); isolation tests `BLOCKED`; benchmarks: CPU inference needs model+engine, GPU inference feasible via prebuilt CUDA backend. Full `verify.ps1` cannot be all-PASS here; BLOCKED rows are mandatory. |
| T10 — reproducible build from clean checkout | **AT RISK** | `rust-toolchain.toml` pins `1.99.0` (host resolves to MSVC, whose linker is absent). The working GNU toolchain is a **local rustup directory override**, not repo state. `.tools/` (JDK/TLC) and any model weights are git-ignored. A clean Windows checkout needs either (a) documented override + GNU toolchain install, or (b) MSVC Build Tools installed. Environment must be captured in gates JSON. |

---

## 10. Recommendations / concrete next steps

Ordered by impact for the project; risk noted for each.

1. **Keep Phase 4 isolation gates `BLOCKED` on this host (do not fake).**
   Windows cannot provide the Linux namespace/cgroup/seccomp/UID semantics the
   project promises. Effort: none. Risk of not doing this: false security
   claims — the single most damaging failure mode for this project.

2. **To *unblock* isolation locally (requires explicit user approval — not done
   by this probe): install Ubuntu 24.04 under WSL2.**
   - `wsl --install -d Ubuntu-24.04` (installs a distro, downloads ~hundreds of
     MB to a few GB; needs admin/elevation; modifies machine state).
   - Then inside Ubuntu: `sudo apt update && sudo apt install -y podman
     uidmap slirp4netns` and verify rootless operation (`podman info
     --format json` shows `host.security.rootless: true`, cgroup v2, user
     namespaces; `podman run --rm --network=none --read-only --cap-drop=all
     ...`).
   - Risk / caveats: WSL2 is a VM with a Microsoft-built kernel — cgroup v2
     controller availability, systemd mode, and rootless networking must be
     verified, not assumed; results should be recorded as "WSL2" evidence and
     ideally reconfirmed on native Linux CI. This probe did **not** install or
     start anything.
   - Alternative if no local Linux: run the isolation gates on a native Linux CI
     runner and capture remote evidence; keep the local rows `BLOCKED`.

3. **Do not use Docker Desktop as a Podman substitute.** If a Linux container
   runtime is ever needed for non-authoritative convenience, it must be started
   explicitly by the user (GUI/state change, memory cost, WSL2 VM); any gate
   evidence from Docker must be labelled Docker, not Podman, and the "no engine
   socket" isolation property must be re-tested. Risk: conflating engines would
   undermine the threat model.

4. **Make the Rust toolchain contract explicit.**
   - The repo's pinned `channel = "1.99.0"` resolves to MSVC on this host unless
     the local rustup directory override exists; MSVC linking is impossible
     here.
   - Record the active toolchain (`1.99.0-x86_64-pc-windows-gnu`) and rustup
     override in the gate environment block; document the setup step
     (`rustup toolchain install 1.99.0-x86_64-pc-windows-gnu && rustup override
     set 1.99.0-x86_64-pc-windows-gnu`) or install VS Build Tools if MSVC
     artifacts are required.
   - Risk: a clean checkout on this host produces a linker failure that looks
     like a gate failure; CI must set `RUSTUP_TOOLCHAIN` or install MSVC.

5. **Provision the missing gate tooling before running `verify.ps1`:**
   `cargo install cargo-deny cargo-fuzz` (outside the repo, with the GNU
   toolchain; network verified). Risk: compile time and supply-chain surface;
   pin versions and capture `--version` in gates. `cargo-audit` already present.

6. **TLC gate:** the pinned JDK + tla2tools are functional; the formal workstream
   should run `formal/smoke` and capture TLC version/states/time. Keep the
   toolchain repo-local (`.tools/`, git-ignored) with the SHA-pinned
   `scripts/setup_formal.ps1` / `setup_formal.sh`; a clean checkout needs
   network. Do not add a system-wide Java install.

7. **CUDA track: leave source builds `BLOCKED`; treat GPU as an optional
   prebuilt-binary track.**
   - No `nvcc`/CUDA Toolkit/MSVC ⇒ building llama.cpp CUDA from source is
     `BLOCKED`.
   - Feasible: pinned prebuilt llama.cpp CUDA release binaries (the Ollama
     bundle proves the driver/CUDA runtime works on this GPU), or CPU-only
     inference via a pinned CPU build. Record driver 610.88 and CUDA UMD 13.3
     in environment evidence; verify VRAM headroom (~10.7 GiB) before loading
     4B-class models.
   - Risk: large downloads (~GB), binary provenance/pinning, and the project
     rule that unverified GPU results are `UNVERIFIED`, not passing.

8. **Model weights (later phases):** Hugging Face is reachable (200/API 200);
   download pinned Qwen GGUF + Granite Guardian revisions into git-ignored
   `models/` with SHA-256, then attempt real-model gates. Risk: gated-model
   licence acceptance/HF token may be required (`UNVERIFIED`); CPU inference is
   slow but sufficient for correctness tests; no model weight was fetched here.
   `git-lfs 3.7.1` is available if LFS-hosted weights are used.

9. **Dashboard tooling:** npm works (Node 24.19.0), pnpm absent. Either use npm
   or enable pnpm via corepack (writes shims — needs approval). Risk: low; keep
   lockfile/toolchain pinned.

10. **Operational hygiene for evidence capture:**
    - Windows Time service is not started ⇒ clock accuracy unverified; store
      UTC timestamps as observed and note it in gate environment blocks
      (starting the service needs admin; out of scope here).
    - Disk headroom is large (~554 GB C:, ~702 GB D:) but shrank slightly during
      the probe; container images + model weights (tens of GB) fit, but record
      free space in gates.
    - An **Ollama API is listening on 127.0.0.1:11434** (version 0.40.21, no
      models loaded). It is not part of AXIOM; the threat model should note the
      presence of an unrelated loopback service, and AXIOM must not depend on it
      for authoritative inference gates.
    - VBS/HVCI is enabled and a hypervisor is present; Windows Sandbox is absent.
      Do not assume Hyper-V management features are available just because a
      hypervisor is running.

---

## 11. Probe limitations (explicit)

- No Linux userspace was booted; **no** user-namespace, cgroup, seccomp,
  rootless-Podman or filesystem-isolation probe was executed. Those are
  `BLOCKED`, not "passing".
- The `docker-desktop` WSL distro was not started, and the Docker engine was not
  started. Docker results are client-side only.
- No `cargo`, `rustc` compilation, `git`, `cargo fmt/clippy/test/build` was run
  (scope + concurrency safety). Rust toolchain facts come from `rustup`/`rustc
  --version` and component listings; the lead's `EVIDENCE.md` E0.3 carries the
  hello-world compile/link evidence. This probe cannot assert the workspace
  builds.
- No TLC model-check was executed; only TLC `-help` (version banner) was run
  from `%TEMP%`. The formal smoke run remains `UNVERIFIED` here.
- No GPU inference was run by this probe; the CUDA evidence is a historical
  Ollama `server.log` entry. `nvidia-smi` was queried but no compute test was
  performed.
- Secure Boot and `bcdedit` state require elevation and are `UNVERIFIED`.
  Firmware-level VT-x state is not readable non-elevated (but VBS/WSL2 running
  is strong positive evidence virtualisation is enabled).
- No credentials were inspected; Hugging Face gated-model access is
  `UNVERIFIED`.
- The repository was being initialised concurrently: repo-local `.tools/` JDK +
  tla2tools appeared during the probe (22:23 local), and the Rust directory
  override was added by the lead during the probe. Repo file contents are a
  snapshot, not the final state.
- Probe outputs were deliberately truncated; full shell transcripts are not
  preserved. Each table row cites the command that produced it.

### Stale repo evidence noticed (for the lead, not modified here)

`EVIDENCE.md` E0.4 says "PyTorch/Transformers not yet checked/installed"; this
probe found **torch 2.14.1+cpu and transformers 5.20.1 already installed**
(CPU-only torch, no CUDA). E0.2/E0.3 (GNU toolchain active, MSVC linker absent)
are consistent with this probe. E0.5 (crates.io egress) is confirmed and
extended in §6. `docs/environment.md` was created by this probe; the lead may
wish to add E0.10+ rows citing it.

---

## Addendum (lead, 2026-12-11, Round 1 verification)

Confirmations from actual build/run activity on this host:

1. **C-build temp write failures are real and are worked around.**
   cargo build failed compiling libsqlite3-sys 0.41.0 (bundled SQLite) and
   ws-lc-sys 0.47.0 with GCC exit code  xC0000409 plus
   "Cannot create temporary file in C:\Users\marti\AppData\Local\Temp\:
   Permission denied" from build scripts. Redirecting TMP/TEMP/TMPDIR to
   <repo>/.tmp makes the full workspace build succeed (17.5 s incremental).
   scripts/verify.ps1 / scripts/verify.sh set this automatically.
2. **Only Windows PowerShell 5.1 is installed** (5.1.26100.10248); pwsh
   (PowerShell 7) is not on PATH. All repository .ps1 files must therefore be
   5.1-compatible and ASCII-only: a UTF-8 BOM-less script containing an em dash
   failed to parse under 5.1 (reproduced and fixed in scripts/verify.ps1).
3. **socket2 0.6.6 does not build on x86_64-pc-windows-gnu** (IUCV cfg is
   gated on 	arget_env = "gnu" without 	arget_os = "linux"); pinned to
   =0.6.5 in the workspace with a tracked comment.
4. **TLC toolchain actually works from the repo-local JDK/jar** (installed by
   scripts/setup_formal.ps1): TLC 2.19, smoke run 6 states / 4 distinct / no
   error / 8.72 s wall. The bundled java.exe also cannot write to system
   %TEMP% in this environment; launchers redirect java.io.tmpdir into
   .tools/tmp.
5. **Isolation capabilities remain BLOCKED on this host** (no rootless Podman,
   no Linux userspace, no Ubuntu WSL distro; Docker engine not running and is
   not a Podman substitute). This is consistent with the capability matrix
   above; the isolated-runtime gates stay BLOCKED until executed on Ubuntu
   24.04/WSL2/native Linux.