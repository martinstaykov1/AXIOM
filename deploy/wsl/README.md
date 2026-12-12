# WSL2 Ubuntu 24.04 harness for the AXIOM OS-isolation gate

Status: **executed 2026-12-12 on this host; the committed gate exits `1` (FAIL)
on Ubuntu 24.04 + rootless Podman 4.9.3 because of a capability-representation
mismatch in the gate's inspect check. The isolation properties themselves were
independently verified. This is not a PASS.** Full adjudication:
[`reports/os_isolation.md`](../../reports/os_isolation.md) and
[`reports/os_isolation.json`](../../reports/os_isolation.json).

This directory is a validation harness, not a product deployment. It exists
because `deploy/README.md` states that real OS isolation needs Linux + rootless
Podman, which the Windows host cannot provide directly. It creates a pinned
Ubuntu 24.04 WSL2 environment, installs rootless Podman, and runs the committed
gate `scripts/os_isolation_test.sh` unchanged.

## Environment actually created (captured facts)

| Fact | Value |
|---|---|
| Windows host | Windows 11 `10.0.26300.10248` (from WSL interop `wsl.exe --version`) |
| WSL | `3.0.5.0`, default version `2`, kernel `6.18.58.1-microsoft-standard-WSL2` |
| Existing distros before | only `docker-desktop` (Docker Desktop's WSL distro; **not** used as a Podman substitute) |
| Ubuntu install | `wsl.exe --install -d Ubuntu-24.04 --no-launch` → exit `0`, output "Downloading: Ubuntu 24.04 LTS / Installing: Ubuntu 24.04 LTS / Distribution successfully installed." **No elevation/UAC was requested.** |
| Ubuntu | `Ubuntu 24.04.5 LTS` (noble), systemd running, cgroup v2, user namespaces enabled |
| Podman | `4.9.3+ds1-1ubuntu0.2` (Ubuntu noble package), rootless=true, cgroup manager systemd, storage driver `overlay` (fuse-overlayfs), event logger journald |
| Operator user | `axiom` (uid 1000, non-root), `/etc/subuid` + `/etc/subgid` `100000:65536`, `loginctl` linger enabled |
| Distro disk | `C:\Users\marti\AppData\Local\wsl\{77f4fb13-2ec9-47aa-9ba8-204fa683a3cd}\ext4.vhdx`, 3.01 GB (kept for reuse, measured after cleanup) |
| Repo visibility | `/mnt/c/Users/marti/Downloads/dfg` (the committed gate is run from this path) |

## Pins used by the gate run

| Artifact | Pin |
|---|---|
| Container image | `docker.io/library/alpine@sha256:c64c687cbea9300178b30c95835354e34c4e4febc4badfe27102879de0483b5e` (from engine `RepoDigests`; the same local image ID `bf8527eb54c3680e728d5b4b383a8ba730d72dae7236fbc8dff97ed6b224a731` is also reachable as `sha256:d9e853e87e55526f6b2917df91a2115c36dd7c696a35be12163d44e6e2a4b6bc`; 8,104,044 bytes) |
| Seccomp profile | `/usr/share/containers/seccomp.json` from `golang-github-containers-common 0.57.4+ds1-2ubuntu0.2`; copied to `~/axiom-wsl/seccomp.json`; SHA-256 `cc374cf23846ce1f62f4dc807a8e2b8673c783c6f56cb475467621035d281e6c`; 16,401 bytes |
| Apt packages | podman `4.9.3+ds1-1ubuntu0.2`, conmon `2.1.10+ds1-1build2`, crun `1.14.1-1`, catatonit `0.1.7-1`, fuse-overlayfs `1.13-1`, slirp4netns `1.2.1-1build2`, uidmap `1:4.13+dfsg1-4ubuntu3.2`, golang-github-containers-common `0.57.4+ds1-2ubuntu0.2`, python3 `3.12.3-0ubuntu2.1` |
| Rootfs snapshot (post-setup) | `wsl.exe --export Ubuntu-24.04 <tar>` exit `0`; 2,753,187,840 bytes; SHA-256 `A1FCA0025D149840453479AACB316E57126A765EA3CBA8D161CF12A02C253E26`. This pins the *validated state*, not an upstream cloud image (see limitations). |
| Rust (optional runtime-manager probe) | `1.99.0 (b940084d7 2026-09-28)` via rustup, `--profile minimal` |

## Reproduce

All commands are non-interactive. `$REPO` below is the checkout path.

1. Install the distro (Windows, no elevation; skip if Ubuntu-24.04 exists):

   ```powershell
   wsl.exe --install -d Ubuntu-24.04 --no-launch
   wsl.exe -l -v
   ```

   Fallback if the Store install route is unavailable (documented, **not
   executed in this validation**): download the official image plus checksum
   `ubuntu-noble-wsl-amd64-wsl.rootfs.tar.gz` / `.sha256` from
   `https://cloud-images.ubuntu.com/wsl/noble/current/`, verify with
   `sha256sum -c`, then `wsl.exe --import AxiomUbuntu <dir> <rootfs> --version 2`.
   No rootfs digest is claimed here because that path was not used.

2. Provision rootless Podman inside the distro (root in WSL, no sudo prompt):

   ```powershell
   wsl.exe -d Ubuntu-24.04 -u root -- bash $REPO/deploy/wsl/setup-ubuntu2404.sh
   wsl.exe --terminate Ubuntu-24.04
   ```

   The script writes `/etc/wsl.conf` (`systemd=true`, `default=axiom`), creates
   the non-root `axiom` user + subordinate UID/GID ranges, installs
   `podman uidmap slirp4netns fuse-overlayfs catatonit curl ca-certificates jq
   python3`, and enables linger so the rootless user manager has cgroups.
   (`catatonit` matters: the AXIOM runtime manager invokes `podman run --init`.)

3. Resolve and record the digest-pinned image + seccomp profile:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash $REPO/deploy/wsl/prepare-artifacts.sh
   ```

   Writes `~/axiom-wsl/pins.env` with the pinned image reference and seccomp
   path, and prints the pins/hashes recorded above.

4. Run the committed gate unchanged:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash $REPO/deploy/wsl/run-isolation-gate.sh
   ```

   Expected current result on Podman 4.9.3: exit `1` — 15 property checks PASS,
   `inspect: capabilities dropped` FAIL (see `evidence/os-isolation-gate.log`
   and the diagnosis scripts). After the gate's capability check is corrected
   (see reports/os_isolation.md §5), this command should exit `0`; it never
   reports PASS today.

5. Optional AXIOM runtime-manager real-engine probe (no Rust source changes;
   builds a small out-of-tree harness against the committed `axiom-runtime`
   crate):

   ```powershell
   # one-time build deps inside WSL
   wsl.exe -d Ubuntu-24.04 -u root -- bash -c "apt-get install -y --no-install-recommends gcc libc6-dev"
   wsl.exe -d Ubuntu-24.04 -- bash $REPO/deploy/wsl/install-rust.sh
   wsl.exe -d Ubuntu-24.04 -- bash $REPO/deploy/wsl/run-runtime-probe.sh
   ```

6. Re-capture every evidence log (env, pins, podman facts, gate, cap-drop
   diagnosis, runtime-manager probe):

   ```powershell
   wsl.exe -d Ubuntu-24.04 -- bash $REPO/deploy/wsl/capture-evidence.sh
   ```

7. Cleanup:

   ```powershell
   wsl.exe -d Ubuntu-24.04 -u root -- bash $REPO/deploy/wsl/cleanup-root.sh
   wsl.exe --terminate Ubuntu-24.04
   wsl.exe -l --running   # must list no running distros
   ```

   The distro is intentionally left registered (reusable). Remove it with
   `wsl.exe --unregister Ubuntu-24.04` to reclaim ~3 GB.

## Files

| File | Purpose |
|---|---|
| `setup-ubuntu2404.sh` | one-shot root provisioning (user, wsl.conf, subuid/gid, packages, linger) |
| `prepare-artifacts.sh` | pull image, resolve digest, copy+hash default seccomp profile, write `pins.env` |
| `run-isolation-gate.sh` | run the committed `scripts/os_isolation_test.sh` with the pins |
| `probe-env.sh` | read-only environment facts (OS, kernel, cgroup, rootless, pins) |
| `diagnose-capdrop.sh` | reproduce the gate container and dump engine truth for `CapDrop` / in-container `Cap*` sets |
| `diagnose-capdrop-rootful.sh` | same for rootful Podman (representation is not rootless-specific) |
| `install-rust.sh` | pinned Rust 1.99.0 toolchain install |
| `run-runtime-probe.sh`, `runtime-manager-probe/` | out-of-tree harness executing committed `axiom-runtime` manager code against real rootless Podman (fake 4 KiB GGUF; no inference claimed) |
| `capture-evidence.sh`, `capture-packages.sh`, `capture-final-state.sh` | reproducible evidence capture into `evidence/` |
| `cleanup-root.sh` | remove diagnostic rootful images/containers |
| `evidence/` | captured command outputs (plain text) backing `reports/os_isolation.*` |

## Known limitations (also in reports/os_isolation.md)

- WSL2 virtualized kernel (`6.18.58.1-microsoft-standard-WSL2`), not bare-metal
  Ubuntu 24.04; kernel/config differences vs. bare metal are not characterized.
- The committed gate currently **FAILs** (cap-drop representation); do not
  report this environment as gate-PASS until it is fixed and re-run.
- No GPU, no llama.cpp container image/weights, no AXIOM end-to-end inference
  start; the runtime-manager probe uses a fake GGUF payload and therefore cannot
  reach the inference-socket success path.
- Store-installed Ubuntu exposes no upstream rootfs tar digest; the post-setup
  exported snapshot hash is recorded instead.
- Rootless Podman on WSL2 logs `"/" is not a shared mount`; no gate check failed
  because of it, but it is an environment difference from bare metal.
- `axiom doctor` on Linux only reports `os_isolation: UNVERIFIED` (it does not
  invoke the Podman runtime manager), so the CLI is not used as isolation
  evidence.
