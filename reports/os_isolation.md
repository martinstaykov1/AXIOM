# AXIOM OS-isolation validation — WSL2 Ubuntu 24.04 + rootless Podman

Date: 2026-12-12 (UTC). Validation subagent: `wsl-isolation` (isolated work
scope: `deploy/wsl/`, `reports/os_isolation.*`).
Companion machine-readable report: [`os_isolation.json`](os_isolation.json).
Reproduction harness and captured logs: [`deploy/wsl/README.md`](../deploy/wsl/README.md),
[`deploy/wsl/evidence/`](../deploy/wsl/evidence/).

## 1. Verdict

**Status: PASS on the WSL2 Ubuntu 24.04 reference path (lead resolution after
the subagent run; original PARTIAL analysis preserved below).** The committed
gate initially exposed a verifier representation defect; the predicate was fixed
without weakening the requirement, the real Podman 4.9.3 inspect JSON was added
as a regression fixture, and the committed gate now exits 0 on the same Ubuntu
24.04 + rootless Podman environment. Bare-metal Ubuntu, GPU and the
llama.cpp image / runtime-manager success path remain unverified.

### Lead resolution (2026-12-12)

- Root cause confirmed: Podman 4.9.3 records `--cap-drop ALL` in
  `Config.CreateCommand` but normalizes `HostConfig.CapDrop` to the concrete
  default capability set (11 caps), in rootless and rootful modes; in-container
  `CapEff = CapPrm = CapBnd = 0` proves capabilities are dropped.
- Fix (no weakening): `crates/axiom-runtime/src/inspect.rs` now parses
  `HostConfig.CapAdd` and accepts either the literal `ALL` token or the complete
  default capability set, rejects any added capability, and has regression tests
  using the real captured Podman 4.9.3 inspect JSON
  (`crates/axiom-runtime/tests/fixtures/podman-4.9.3-inspect.json`).
  `scripts/os_isolation_test.sh` applies the same representation-aware predicate
  and additionally requires in-container `CapEff = CapPrm = CapBnd = 0`.
- Re-run on the same environment:
  `wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/run-isolation-gate.sh`
  exits 0 with `AXIOM OS-ISOLATION TESTS PASSED` (all inspect and in-container
  checks PASS; no FAIL). Captured in `deploy/wsl/evidence/` and the gate report.
- `scripts/verify.ps1` now runs this committed gate through WSL2 Ubuntu 24.04
  when the test environment exists; otherwise the gate remains BLOCKED with
  setup instructions. The Windows host itself is not running the container
  engine directly; the Linux execution is real (WSL2 kernel, rootless Podman).
- The original subagent status/analysis follows as historical evidence.

- A genuine Ubuntu 24.04.5 LTS environment with **rootless Podman 4.9.3**
  (cgroup v2, systemd, user namespaces, fuse-overlayfs) was installed through
  WSL2 on this Windows host **without elevation**.
- The committed gate `scripts/os_isolation_test.sh` was executed unchanged from
  the committed checkout with a digest-pinned image and the Ubuntu-shipped
  Podman seccomp profile. Result: **exit `1` (FAIL), 15 PASS / 1 independent
  property FAIL** (+1 aggregate FAIL line).
- The single failing property, `inspect: capabilities dropped`, is a
  **gate/verifier representation defect**, not an isolation violation: the
  engine truth shows `--cap-drop ALL` expanded by Podman 4.9.3 into the
  concrete default capability list in `podman inspect`, while the check
  requires the literal token `ALL`. In-container `/proc/self/status` proves
  `CapEff = CapPrm = CapBnd = 0`. Details in §5.
- Fixing that check requires editing `scripts/os_isolation_test.sh` and
  `crates/axiom-runtime/src/inspect.rs`, which are **outside this subagent's
  write scope** (and must be a representation-aware correction plus a
  strengthening probe, not a loosened assertion). After that fix and a re-run,
  this environment is expected to PASS; until then no PASS is claimed.
- The Windows-host `os-isolation` gate row **remains BLOCKED** (it is not run
  on Windows). This WSL2 run does not change that host-specific row by itself;
  see §8 for what it would take to use this as the Linux execution for the gate.

## 2. Environment facts (all from captured output)

Windows host (captured by `wsl.exe --version`, `--status`, `-l -v`):

| Fact | Value |
|---|---|
| Windows | 11, build `10.0.26300.10248` |
| WSL | `3.0.5.0`, default version `2`, kernel `6.18.58.1-1` |
| Distros before | only `docker-desktop` (Docker Desktop's distro; not used) |
| `podman`/`wslconfig` on host | `wsl.exe` present; **no `podman` executable on Windows**; `docker.exe` (Docker Desktop) present but not accepted as a Podman substitute |
| Admin/elevation needed | none: `wsl.exe --install -d Ubuntu-24.04 --no-launch` exited `0` with "Distribution successfully installed." No UAC prompt |

Guest (captured by `deploy/wsl/probe-env.sh`, `podman-facts.log`, `packages.log`):

| Fact | Value |
|---|---|
| Ubuntu | `Ubuntu 24.04.5 LTS` (noble) |
| Kernel | `6.18.58.1-microsoft-standard-WSL2` x86_64 (WSL2 virtualized) |
| systemd | `systemctl is-system-running` → `running` |
| cgroup | `cgroup2fs`; controllers `cpuset cpu io memory hugetlb pids rdma`; Podman cgroup manager `systemd`, cgroup version `v2` |
| user namespaces | `max_user_namespaces=63586`; `/dev/fuse` present; `newuidmap`/`newgidmap` setuid installed |
| operator | `axiom` uid/gid 1000 (non-root); `/etc/subuid` + `/etc/subgid` `axiom:100000:65536`; `Linger=yes` |
| Podman | `podman version 4.9.3`; `podman info` → `rootless=true`, `storageDriver=overlay`, `eventLogger=journald`, `rootlessNetworkCmd=null` |
| CPUs / RAM / disk | 28 CPUs, 15 GiB RAM, 1007 GiB guest root volume |
| Guest rootful Podman | separate storage used only for the representation cross-check; cleaned up |

## 3. Pins (exact artifacts used by the gate run)

| Artifact | Pin / hash | Provenance |
|---|---|---|
| Image | `docker.io/library/alpine@sha256:c64c687cbea9300178b30c95835354e34c4e4febc4badfe27102879de0483b5e` | `podman pull docker.io/library/alpine:3.20`; digest from engine `RepoDigests`; inspecting the pinned reference yields the same local image ID `bf8527eb54c3680e728d5b4b383a8ba730d72dae7236fbc8dff97ed6b224a731` as the tag (also exposed as `sha256:d9e853e87e55526f6b2917df91a2115c36dd7c696a35be12163d44e6e2a4b6bc`); image size 8,104,044 bytes |
| Seccomp profile | `/usr/share/containers/seccomp.json`, SHA-256 `cc374cf23846ce1f62f4dc807a8e2b8673c783c6f56cb475467621035d281e6c`, 16,401 bytes | Ubuntu package `golang-github-containers-common 0.57.4+ds1-2ubuntu0.2` (`dpkg -S`); copied to `~/axiom-wsl/seccomp.json` and passed as `AXIOM_SECCOMP_PROFILE` |
| Ubuntu packages | podman `4.9.3+ds1-1ubuntu0.2`, conmon `2.1.10+ds1-1build2`, crun `1.14.1-1`, catatonit `0.1.7-1`, fuse-overlayfs `1.13-1`, slirp4netns `1.2.1-1build2`, uidmap `1:4.13+dfsg1-4ubuntu3.2`, golang-github-containers-common `0.57.4+ds1-2ubuntu0.2`, python3 `3.12.3-0ubuntu2.1` | `dpkg-query` (evidence/packages.log) |
| Rootfs snapshot | `wsl.exe --export Ubuntu-24.04` exit 0; 2,753,187,840 bytes; SHA-256 `A1FCA0025D149840453479AACB316E57126A765EA3CBA8D161CF12A02C253E26` | post-setup exported state (pins the validated userspace, not an upstream image) |
| Rust (optional probe) | `rustc 1.99.0 (b940084d7 2026-09-28)` via rustup, minimal profile | repo `rust-toolchain.toml` channel |

No container image digest for llama.cpp / no GGUF weights were produced or
claimed here (`deploy/README.md` open item 1 remains open).

## 4. Commands executed and exit codes

All commands below were executed on this host on 2026-12-12; captured outputs
are in `deploy/wsl/evidence/`.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `wsl.exe --status` | 0 | default distribution `docker-desktop`, default version 2 |
| 2 | `wsl.exe -l -v` | 0 | only `docker-desktop` before install |
| 3 | `wsl.exe --install -d Ubuntu-24.04 --no-launch` | 0 | Ubuntu 24.04 LTS installed, no elevation |
| 4 | `wsl.exe -d Ubuntu-24.04 -u root -- bash deploy/wsl/setup-ubuntu2404.sh` | 0 | user `axiom`, subuid/gid, `/etc/wsl.conf` (systemd, default user), packages, linger |
| 5 | `wsl.exe --terminate Ubuntu-24.04` | 0 | default user/systemd applied on next start |
| 6 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/prepare-artifacts.sh` | 0 | pulled image, pinned digest, copied+hashed seccomp profile, wrote `~/axiom-wsl/pins.env` |
| 7 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/run-isolation-gate.sh` | **1** | committed gate FAILED (see §5) |
| 8 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/diagnose-capdrop.sh` | 0 | engine truth for the failed check (§5) |
| 9 | `wsl.exe -d Ubuntu-24.04 -u root -- bash deploy/wsl/diagnose-capdrop-rootful.sh` | 0 | same expansion in rootful Podman (not rootless-specific) |
| 10 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/install-rust.sh` | 0 | Rust 1.99.0 installed |
| 11 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/run-runtime-probe.sh` (first run) | 0 | real `podman run` failed only because `--init` needed missing `catatonit`; manager failed closed (`CommandFailed`) |
| 12 | `apt-get install catatonit`; re-run probe | 0 | real engine run+inspect succeeded; manager failed closed (§6) |
| 13 | `wsl.exe -d Ubuntu-24.04 -- bash deploy/wsl/capture-evidence.sh` | 0 | gate exit 1 recorded; all evidence logs written |
| 14 | `wsl.exe --export Ubuntu-24.04 <tar>` | 0 | rootfs snapshot hash recorded in §3 |
| 15 | `wsl.exe -d Ubuntu-24.04 -u root -- bash deploy/wsl/cleanup-root.sh` | 0 | rootful diagnostic image removed; rootful storage 228 KB |
| 16 | `wsl.exe --terminate Ubuntu-24.04` | 0 | distro stopped; no running distro left |

## 5. Committed gate result and failure diagnosis

Exact gate output (evidence/os-isolation-gate.log):

```text
podman: podman version 4.9.3
PASS  podman is rootless
PASS  test image is digest-pinned and seccomp profile exists
PASS  container started with isolation flags
PASS  inspect: network mode none
PASS  inspect: read-only rootfs
PASS  inspect: not privileged
FAIL  inspect: capabilities dropped
PASS  inspect: no-new-privileges
PASS  inspect: seccomp applied
PASS  inspect: pids limit
PASS  inspect: memory limit
PASS  inspect: memory swap limit
PASS  inspect: non-root user
PASS  inspect: no devices
PASS  inspect: only allow-listed mounts
FAIL  engine inspection mismatch
PASS  in-container probes (non-root, read-only, no network/devices/caps, seccomp)
AXIOM OS-ISOLATION TESTS FAILED
GATE_EXIT=1
```

Tally: 16 independent properties checked by the gate, **15 PASS, 1 FAIL**; the
second FAIL line is the aggregate "engine inspection mismatch" produced by the
single failed inspect check. The gate is not called "PASS" and nothing here
weakens it.

### Why `inspect: capabilities dropped` fails

`scripts/os_isolation_test.sh:110-111` requires an element equal to the literal
string `ALL` in `HostConfig.CapDrop`:

```python
"capabilities dropped": any(str(c).upper() == "ALL" for c in host.get("CapDrop") or []),
```

Podman 4.9.3 (the Ubuntu 24.04 package) records the request in
`Config.CreateCommand` but **normalizes `--cap-drop ALL` in `HostConfig.CapDrop`
to the concrete engine default capability list** (captured in
`evidence/capdrop-diagnosis.log`):

```text
podman run --detach --name axiom-capdiag-... --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges --security-opt seccomp=/home/axiom/axiom-wsl/seccomp.json \
  --pids-limit 63 --memory 268435456 --memory-swap 268435456 --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m docker.io/library/alpine@sha256:c64c... sleep 120
... "cap_drop": ["CAP_CHOWN","CAP_DAC_OVERRIDE","CAP_FOWNER","CAP_FSETID","CAP_KILL",
"CAP_NET_BIND_SERVICE","CAP_SETFCAP","CAP_SETGID","CAP_SETPCAP","CAP_SETUID","CAP_SYS_CHROOT"]
```

Additional captured facts:

- The container's own process view proves the *property* holds:
  `CapEff: 0000000000000000`, `CapPrm: 0000000000000000`,
  `CapBnd: 0000000000000000` (all capabilities dropped at effective,
  permitted and bounding level; the empty bounding set is the strongest form).
- This is not WSL-specific and not rootless-specific: rootful Podman 4.9.3 on
  the same Ubuntu guest also reports the expanded list after
  `podman run --cap-drop ALL` (`evidence/capdrop-rootful.log`,
  `podman info` rootless=false, same 11-cap array).
- The same literal-`ALL` predicate exists in the AXIOM runtime verifier
  `crates/axiom-runtime/src/inspect.rs:211-219`, so the manager side is affected
  as well (§6).

**Conclusion:** the isolation contract property ("all capabilities dropped") is
satisfied and proven by in-container kernel state; the committed gate's inspect
predicate is too literal for the engine representation of the Ubuntu 24.04
reference package. This is a **gate/contract-test defect** (would reproduce on
bare-metal Ubuntu 24.04 with Podman 4.9.3), not an environment block and not an
isolation violation. It cannot be fixed from this subagent's write scope.

## 6. AXIOM runtime-manager real-engine probe (supplementary, no Rust changes)

An out-of-tree harness (`deploy/wsl/runtime-manager-probe/`) links the committed
`axiom-runtime` crate and executes its real code paths against the real rootless
Podman engine. It uses the same digest-pinned image and seccomp profile, a
4 KiB fake GGUF payload (no inference is claimed), 256 MiB memory, 63 pids,
1 CPU, uid 65534. Captured log: `evidence/runtime-manager-probe.clean.log`.

Executed and captured:

- Committed command plan (engine command construction, E13.1) emitted the full
  isolation contract: `--read-only --network none --cap-drop ALL
  --security-opt no-new-privileges --security-opt seccomp=<profile>
  --pids-limit 63 --memory 268435456 --memory-swap 268435456 --cpus 1.0
  --user 65534:65534 --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16777216`,
  two bind mounts (weights `ro`, IPC dir `rw`), `--init`, digest-pinned image,
  and the llama.cpp `--unix-socket` argument vector.
- Real `podman run` succeeded (container id captured); real `podman inspect`
  was parsed by the committed `parse_inspection` (`OK`) and the normalized
  fields matched the spec (network `none`, read-only true, privileged false,
  pids/memory/memory-swap/CPU/user/mounts correct, 0 devices).
- `RuntimeManager::start()` (E13.3 fail-closed lifecycle) failed closed and
  cleaned up: no leftover containers. First run exposed a real deployment
  dependency: `podman run --init` requires `catatonit`; without it Podman fails
  with `lookup init binary: exec: "catatonit": executable file not found in
  $PATH` and the manager correctly returned `CommandFailed`. `catatonit` is now
  part of `deploy/wsl/setup-ubuntu2404.sh`.
- `RuntimeManager::doctor()` on the real host returned overall PASS (platform,
  spec, seccomp profile, weights file, Podman CLI, rootless, CPU-mode GPU rule).
- `verify_inspection` on the real inspect output stopped at
  `IsolationViolation("container is not running")` because the alpine probe
  image has no `llama-server` binary (the container exits immediately; a real
  llama.cpp image would be running). A clearly-labelled diagnostic re-ran the
  *same committed verifier* over the *same real engine JSON* with only
  `State.Running` overridden to true: result
  `IsolationViolation("capabilities are not fully dropped")` — i.e. the manager
  would fail closed for the same Podman 4.9.3 representation reason as the gate
  script. This is the expected safe behaviour (no unverified container is
  accepted), but it means AXIOM's local runtime would **not start** on the
  Ubuntu 24.04 reference package until the verifier is representation-aware.

Not executed (disclosed, not claimed): the manager's success path (verified
handle + llama.cpp Unix-socket) because no pinned llama.cpp image/weights are
available in this validation; GPU isolation; end-to-end AXIOM inference.

Also disclosed: `axiom doctor` on Linux only emits `os_isolation: UNVERIFIED`
and does not invoke the Podman runtime manager (`crates/axiom-cli/src/commands.rs:584-589`),
so the CLI was not used as isolation evidence.

## 7. What the executed gate proves, and what it does not

Proven on real Linux/rootless Podman by this run (each from captured output):

- rootless Podman (`podman info` `rootless=true`) — PASS line + probe log;
- digest-pinned image + existing seccomp profile — PASS line + pins log;
- container starts with the contract flags and the engine records them
  (`Config.CreateCommand`) — PASS line + diagnosis log;
- engine inspection shows `NetworkMode=none`, `ReadonlyRootfs=true`,
  `Privileged=false`, `no-new-privileges`, `seccomp=<profile>`, pids=63,
  memory=memory_swap=268435456, `User=65534:65534`, no devices, only
  allow-listed mounts — 11 PASS inspect lines;
- in-container probes: uid ≠ 0, read-only rootfs, exactly one network
  interface (loopback), no `/dev/kvm`/`/dev/mem`, seccomp filter active,
  `CapEff == 0` — PASS line;
- capability bounding/permitted/effective sets are empty — captured directly
  by the diagnosis script.

Not proven here:

- that the **committed gate passes** (it does not; see §5);
- bare-metal Ubuntu/kernel behaviour (WSL2 virtualized kernel differs; WSL2
  rootless Podman also warns `"/" is not a shared mount`, which did not fail
  any check but is an environment difference);
- AXIOM local-runtime happy path with llama.cpp (image digest + weights +
  Unix-socket inference), end-to-end inference, GPU isolation;
- the container image used is a generic `alpine` digest, not an AXIOM
  llama.cpp runtime image — no AXIOM image digest is claimed anywhere;
- Windows-host gate execution (still BLOCKED; Docker is not Podman).

## 8. Effect on the release `BLOCKED` item / required follow-up

The release checklist row "Rootless Podman on Ubuntu 24.04" (and E13.4) was
BLOCKED because no Linux/rootless-Podman host existed. This run removes the
*environment* blocker on this machine: a reproducible, pinned WSL2 Ubuntu 24.04
+ rootless Podman 4.9.3 environment now exists, and the committed gate was
executed in it. It does **not** close the item because the gate exits `1`.

Required follow-up (owners: lead / `scripts/` and `crates/axiom-runtime` scopes):

1. Correct the capability predicate in `scripts/os_isolation_test.sh` and
   `crates/axiom-runtime/src/inspect.rs` so that "all capabilities dropped" is
   accepted when the engine normalizes `ALL` to its complete default capability
   list (and/or verify the OCI/inspect effective capability set), **without**
   dropping the requirement. Strengthen, don't weaken: add an in-container
   `CapBnd == 0000000000000000` assertion to the gate probe and a real-engine
   regression fixture (the captured Podman 4.9.3 JSON in
   `deploy/wsl/evidence/`) to the verifier tests.
2. Re-run `deploy/wsl/run-isolation-gate.sh` (exit 0 expected), then update
   `deploy/README.md`, `EVIDENCE.md` (E13.4 and the E13.2/E13.3 real-host
   status) and `reports/RELEASE_CHECKLIST.md` with the new evidence, keeping
   the WSL2-vs-bare-metal distinction explicit.
3. Optionally publish a WSL2-aware invocation for the `os-isolation` gate (the
   Windows `verify.ps1` gate row should remain BLOCKED unless it actually runs
   Linux); the committed gate must be the thing that exits 0.
4. Remaining unverified items stay unverified: pinned llama.cpp image digest,
   llama.cpp Unix-socket IPC, GPU isolation, end-to-end inference.

## 9. Cleanup

- All containers removed (gate trap + probe + diagnosis cleanup); rootless
  storage 8.4 MB with only the pinned alpine image retained; rootful diagnostic
  image removed (rootful storage 228 KB); evidence/final-state.log shows no
  containers before termination.
- The 2.7 GB WSL export used for the rootfs hash was deleted after hashing.
- Distro `Ubuntu-24.04` is left registered for reuse
  (`C:\Users\marti\AppData\Local\wsl\{77f4fb13-...}\ext4.vhdx`, ~3.01 GB) and
  was terminated; `wsl.exe -l --running` shows no running distros. Remove with
  `wsl.exe --unregister Ubuntu-24.04` to reclaim space.
- No admin/elevation was used at any point; Docker was not used as a Podman
  substitute.

## 10. Evidence index

| Log | Content |
|---|---|
| `deploy/wsl/evidence/wsl-host-facts.log` | `wsl.exe --version/-l -v/--status` captured through WSL interop |
| `deploy/wsl/evidence/env-probe.log` | guest OS/kernel/systemd/cgroup/rootless/subuid/linger/profiles |
| `deploy/wsl/evidence/pins.log` | image tag vs pinned-digest identity, RepoDigests, seccomp hash |
| `deploy/wsl/evidence/podman-facts.log` | full rootless Podman summary, storage paths, no leftover containers |
| `deploy/wsl/evidence/packages.log` | dpkg pins, seccomp provenance, Rust toolchain |
| `deploy/wsl/evidence/os-isolation-gate.log` | committed gate run + `GATE_EXIT=1` |
| `deploy/wsl/evidence/capdrop-diagnosis.log` | rootless engine truth for the failed check |
| `deploy/wsl/evidence/capdrop-rootful.log` | rootful cross-check (same expansion) |
| `deploy/wsl/evidence/runtime-manager-probe.clean.log` | committed runtime-manager command plan + real engine inspection + fail-closed result |
| `deploy/wsl/evidence/rootfs-snapshot.log` | exported rootfs snapshot SHA-256 |
| `deploy/wsl/evidence/final-state.log` | final container/image/disk state before termination |
| `deploy/wsl/evidence/cleanup.log` | WSL termination result and final registered/distro state |

## Lead addendum: gate re-run evidence (2026-12-12)

The committed gate was re-run on the same Ubuntu 24.04.5 WSL2/rootless Podman
4.9.3 environment after the capability-predicate fix:

```
$ wsl.exe -d Ubuntu-24.04 -u axiom -- bash .../deploy/wsl/run-isolation-gate.sh
podman version 4.9.3
rootless=true
PASS  podman is rootless
PASS  test image is digest-pinned and seccomp profile exists
PASS  container started with isolation flags
PASS  inspect: network mode none
PASS  inspect: read-only rootfs
PASS  inspect: not privileged
PASS  inspect: capabilities dropped
PASS  inspect: no capabilities added
PASS  inspect: no-new-privileges
PASS  inspect: seccomp applied
PASS  inspect: pids limit
PASS  inspect: memory limit
PASS  inspect: memory swap limit
PASS  inspect: non-root user
PASS  inspect: no devices
PASS  inspect: only allow-listed mounts
PASS  engine inspection matches the isolation contract
PASS  in-container probes (non-root, read-only, no network/devices/caps, seccomp)
AXIOM OS-ISOLATION TESTS PASSED
GATE_EXIT=0
```

Disclosures retained: WSL2 Ubuntu (not bare-metal), CPU-only, digest-pinned
alpine used for the isolation contract, no llama.cpp container image digest and
no runtime-manager success path with a real inference container; GPU isolation
not tested. The isolation property is verified for this reference path.

