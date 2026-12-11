# AXIOM formal verification: pinned TLA+ / TLC toolchain

Status of this directory: **VERIFIED on Windows (2026-12-11)** — the toolchain
installed itself from pinned official artifacts, checksums verified, and TLC
model-checked the smoke specification with `No error has been found`.
Cross-platform (Linux/macOS) shell scripts are **syntax-checked but UNVERIFIED**
by this host; see [Known limitations](#known-limitations-and-unverified-items).

This directory provides a reproducible, pinned, offline-capable TLA+ toolchain
that lives entirely inside the repository. It does **not** install or require a
system-wide Java, does not modify `PATH`/the registry, and needs no administrator
rights:

* `scripts/setup_formal.ps1` — Windows (Windows PowerShell 5.1+ / PowerShell 7)
* `scripts/setup_formal.sh` — Linux / macOS / WSL (`bash`)
* `formal/smoke/` — a tiny TLA+ specification plus launchers that prove TLC runs

Downloads land in `.tools/` which is git-ignored (`/.tools/` in the repository
root `.gitignore`). Everything is verified against pinned SHA-256 hashes before
use. Nothing here is a *proof about AXIOM itself*; the smoke test verifies the
toolchain only.

## Directory layout

```
.tools/                                  # git-ignored, created by the setup scripts
  jdk-21.0.13.1+2/                       # Eclipse Temurin JDK 21 LTS (extracted)
  tla2tools.jar                          # TLA+ tools / TLC v1.7.4 (verified copy)
  downloads/                             # retained archives, used for offline re-extract
    OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip
    tla2tools-v1.7.4.jar
  tmp/                                   # TLC scratch: extracted std modules, -metadir
scripts/setup_formal.ps1                 # Windows installer
scripts/setup_formal.sh                  # Linux/macOS installer
formal/README.md                         # this file
formal/smoke/Smoke.tla                   # 2-process token mutual exclusion spec
formal/smoke/Smoke.cfg                   # TLC configuration (Procs = {1,2})
formal/smoke/run_smoke.ps1               # Windows smoke runner (writes last_run.txt)
formal/smoke/run_smoke.sh                # Linux/macOS/WSL smoke runner
formal/smoke/last_run.txt                # captured TLC output (git-ignored; regenerated)
```

## Pinned artifacts

All artifacts are official builds fetched over HTTPS from the upstream
release URLs below. Versions, byte sizes and hashes are hard-coded identically in
`scripts/setup_formal.ps1` and `scripts/setup_formal.sh`; a change in any of them
must be mirrored in both scripts and in this table.

### Eclipse Temurin JDK 21 LTS — version `21.0.13.1+2`

Pinned from the official Adoptium API
(`https://api.adoptium.net/v3/assets/latest/21/hotspot`, vendor `eclipse`,
`image_type=jdk`) and downloaded from the official
`github.com/adoptium/temurin21-binaries` release. The Windows archive was
downloaded and verified on this host; the Linux/macOS archives are pinned from
the same official Adoptium API but were **not** downloaded on this host.

| Platform | Archive | Size (bytes) | SHA-256 |
| --- | --- | --- | --- |
| Windows x64 (zip) | `OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip` | 205,447,663 | `bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2` |
| Linux x64 (tar.gz) | `OpenJDK21U-jdk_x64_linux_hotspot_21.0.13.1_2.tar.gz` | 207,869,899 | `bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e` |
| Linux aarch64 (tar.gz) | `OpenJDK21U-jdk_aarch64_linux_hotspot_21.0.13.1_2.tar.gz` | 206,031,041 | `8c72816a6b308842d5ed1f13e5826b69c567da4784f7238d7e800efa71fe54b1` |
| macOS x64 (tar.gz) | `OpenJDK21U-jdk_x64_mac_hotspot_21.0.13.1_2.tar.gz` | 193,986,883 | `1b5eff1741bb83d32e2e19aade71452bb42e40f047c01d3e178d438304c9a26d` |
| macOS aarch64 (tar.gz) | `OpenJDK21U-jdk_aarch64_mac_hotspot_21.0.13.1_2.tar.gz` | 199,772,678 | `48067f2b7c958ed104a9d8a5749be7d25220b0a356b4d2d1bcfaab3e16ad0b14` |

Release URL pattern:
`https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/<archive>`

### TLA+ tools — `tla2tools.jar` v1.7.4

* Release: `v1.7.4` ("The Xenophanes release"), 2024-08-05,
  `github.com/tlaplus/tlaplus/releases/tag/v1.7.4`
* URL: `https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar`
* Size: 2,274,532 bytes
* SHA-256: `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`
* Official SHA-1 (from the release notes): `bee4a54f3ee3d4afc347c3240ec2d9e93b075104`
* Version reported by the tool: `TLC2 Version 2.19 of 08 August 2024 (rev: 5a47802)`

**Provenance / TOFU note.** The TLA+ project publishes only SHA-1 checksums in
its release notes, so the SHA-256 above was computed on first download and is
pinned *trace-on-first-use* (TOFU). Every download is additionally cross-checked
against the official published SHA-1, so a wrong or tampered SHA-256 pin cannot
silently accept a tampered jar: the official SHA-1 must match too. The jar
manifest also identifies `X-Git-Tag: v1.7.4`,
`X-Git-Revision: 5a47802b5c391f59ecdd44117981f4ff8c0656ba`.

Note: `v1.8.0` ("The Clarke release", 2026-12-11) exists on GitHub but is marked
**pre-release**; the latest official stable release is `v1.7.4`, which is what is
pinned here. `v1.8.0` is therefore not used.

## Quick start

Windows (PowerShell 5.1+ or PowerShell 7):

```powershell
pwsh -File scripts/setup_formal.ps1          # install/verify; -Force to re-download
pwsh -File formal/smoke/run_smoke.ps1        # run TLC smoke test; exit != 0 on failure
```

Linux / macOS / WSL:

```bash
bash scripts/setup_formal.sh                 # --force / -f to re-download
bash formal/smoke/run_smoke.sh               # run TLC smoke test; exit != 0 on failure
```

Both installer scripts are idempotent: a re-run re-verifies the existing files
and prints the installed versions without touching the network. Both runners
locate Java from `.tools/` (bundled JDK). The PowerShell runner falls back to a
system `java` only when the whole `.tools/` directory is absent, and reports
which Java it used; the bash runner behaves the same way.

Manual TLC invocation (from `formal/smoke/`), for reference:

```
java -cp ../../.tools/tla2tools.jar tlc2.TLC -workers 1 -seed 12345 \
     -config Smoke.cfg Smoke.tla
```

## What the setup scripts guarantee

1. **Pinned + verified.** Exact version, byte-size and SHA-256 are hard-coded.
   Downloads are checked for size and SHA-256; a mismatch deletes the download
   and exits non-zero with the expected and actual hashes. `tla2tools.jar` is
   additionally cross-checked against the official SHA-1.
2. **No system changes.** No administrator rights, no `PATH` effect, no
   registry writes, no global Java. Everything lives under `.tools/`.
3. **Idempotent.** A verified installation is detected via
   `java -version` (JDK) and the pinned SHA-256 (jar); no network is used.
   `-Force` / `--force` re-downloads and re-extracts everything.
4. **Offline-capable after setup.** Archives are retained in `.tools/downloads`
   so the JDK can be re-extracted and the jar re-copied without network access
   (verified: after deleting the extracted JDK, setup re-extracted it from the
   cached, SHA-256-verified zip in ~3 s and exited 0). A *cold* setup with no
   cached archives does require network; installed toolchain usage never does.
5. **Clear platform handling.** The PowerShell script is Windows-only and the
   bash script rejects Windows shells (Git Bash/MSYS/Cygwin) with a pointer to
   the PowerShell script. Unsupported OS/arch combinations fail clearly.

## Smoke specification (`formal/smoke/`)

`Smoke.tla` is a two-process token-based mutual-exclusion specification:

* `Procs = {1, 2}` (from `Smoke.cfg`), state variables `pc` (per-process
  `"idle"`/`"crit"`), `turn` (which process holds the token).
* `Enter(p)` requires `turn = p` and moves `p` into the critical section;
  `Exit(p)` leaves it and hands the token to the other process. Processes loop
  forever, so there is no deadlock.
* Checked invariants: `TypeOK` and `MutualExclusion`
  (`\A p, q: p # q => ~(pc[p] = "crit" /\ pc[q] = "crit")`).
* Reachable state space (as reported by TLC): 2 initial states, 4 distinct
  states total, graph depth 2. TLC runs with `-workers 1` and a fixed `-seed`
  for reproducible output.

The runners write TLC's complete stdout/stderr to `formal/smoke/last_run.txt`
(git-ignored), print it, and exit `0` only when TLC exits `0` **and** its output
contains both `Model checking completed` and `No error has been found`.

## Verification evidence recorded on this host (2026-12-11)

Host: Windows 11 Pro `10.0.26300` (build 26300), 28 logical cores, 31.8 GB RAM,
Windows PowerShell `5.1.26100.10248`, Git Bash `5.3.15`. PowerShell 7 is **not
installed** on this host (see limitations). All commands below ran with
`powershell.exe -NoProfile -ExecutionPolicy Bypass -File ...`; on a host with
PowerShell 7 the same commands are `pwsh -File ...`.

### Setup run (first time, network download of 205,447,663 + 2,274,532 bytes)

```
==> Eclipse Temurin JDK 21.0.13.1+2 (Windows x64)
    downloading https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip
    [ok] SHA-256 verified: bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2
==> Extracting JDK
==> TLA+ tools v1.7.4 (tla2tools.jar)
    [ok] SHA-256 verified: 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
    [ok] SHA-1 matches official published checksum: bee4a54f3ee3d4afc347c3240ec2d9e93b075104
    [ok] installed tla2tools.jar v1.7.4
==> Installed formal toolchain
  Java:        openjdk version "21.0.13.1" 2026-11-17 LTS
               Eclipse Temurin JDK 21.0.13.1+2 (Windows x64)
  TLC:         tla2tools.jar v1.7.4 (TLC 2.19 of 08 August 2024)
...
EXITCODE=0
```

### Idempotency run (second invocation, no network)

```
==> Eclipse Temurin JDK 21.0.13.1+2
    [ok] already installed and verified: ...\.tools\jdk-21.0.13.1+2
==> TLA+ tools v1.7.4
    [ok] already installed and verified: ...\.tools\tla2tools.jar
EXITCODE=0
```

### Negative test: checksum mismatch fails loudly (deliberately corrupted pin)

For this test only, the pinned `tla2tools.jar` SHA-256 in a scratch run was
replaced with all zeroes, the installed/cached jar was removed, and the script
was executed; it downloaded the 2,274,532-byte jar, rejected it, and exited
non-zero. The script was then restored and re-run to reinstall the verified jar.

```
SETUP FAILED: SHA-256 checksum mismatch for https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
  expected: 0000000000000000000000000000000000000000000000000000000000000000
  actual:   936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
BADRUN_EXITCODE=1
-- after restore --
EXITCODE=0
installed jar sha256: 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
```

### `-Force` re-download path (exercised)

For this test only, the JDK step was temporarily commented out (to avoid a
second 205 MB download) and the script was run with `-Force`; the `tla2tools.jar`
step was therefore forced to delete its cached archive and re-download it. The
script was then restored byte-for-byte and re-run normally to reinstall.

```
-Force: re-downloading and re-extracting all artifacts
==> TLA+ tools v1.7.4 (tla2tools.jar)
    downloading https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
    [ok] SHA-256 verified: 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
    [ok] SHA-1 matches official published checksum: bee4a54f3ee3d4afc347c3240ec2d9e93b075104
    [ok] installed tla2tools.jar v1.7.4
FORCE_EXITCODE=0
script restored exactly: True
```

The JDK's `-Force` path uses the same `Get-VerifiedFile` download/size/SHA-256
code as the verified first install (only its destination differs), so it was not
re-downloaded a second time merely for evidence. The ordinary Windows JDK
installation path *was* exercised from scratch above.

### Offline re-provisioning from cached archives (exercised)

The extracted JDK directory was deleted and the setup script re-run. It detected
the missing installation, re-used the retained archive after SHA-256
verification (no network), re-extracted it, and exited 0:

```
==> Eclipse Temurin JDK 21.0.13.1+2 (Windows x64)
    [ok] using cached verified download: ...\.tools\downloads\OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip
==> Extracting JDK
    [ok] installed openjdk version "21.0.13.1" 2026-11-17 LTS
==> TLA+ tools v1.7.4
    [ok] already installed and verified: ...\.tools\tla2tools.jar
OFFLINE_SETUP_EXITCODE=0 (elapsed 2.9 s)
```

The smoke test was re-run after this re-extraction and passed (exit 0).

### Smoke run — PASSED

`pwsh -File formal/smoke/run_smoke.ps1` (executed as
`powershell.exe -NoProfile -ExecutionPolicy Bypass -File formal\smoke\run_smoke.ps1`):

```
  java:      C:\Users\marti\Downloads\dfg\.tools\jdk-21.0.13.1+2\bin\java.exe
             openjdk version "21.0.13.1" 2026-11-17 LTS
             source: bundled .tools JDK (installed by scripts/setup_formal.ps1)
  tla2tools: ...\.tools\tla2tools.jar

TLC2 Version 2.19 of 08 August 2024 (rev: 5a47802)
Running breadth-first search Model-Checking with fp 105 and seed 12345 with 1 worker on 28 cores with 7246MB heap and 64MB offheap memory [pid: 4140] (Windows 11 10.0 amd64, Eclipse Adoptium 21.0.13.1 x86_64, MSBDiskFPSet, DiskStateQueue).
Parsing file ...\formal\smoke\Smoke.tla
Parsing file ...\.tools\tmp\Naturals.tla
Semantic processing of module Naturals
Semantic processing of module Smoke
Starting... (2026-12-11 22:35:17)
Computing initial states...
Finished computing initial states: 2 distinct states generated at 2026-12-11 22:35:25.
Model checking completed. No error has been found.
  Estimates of the probability that TLC did not check all reachable states
  because two distinct states had the same fingerprint:
  calculated (optimistic):  val = 4.3E-19
6 states generated, 4 distinct states found, 0 states left on queue.
The depth of the complete state graph search is 2.
The average outdegree of the complete state graph is 1 (minimum is 0, the maximum 1 and the 95th percentile is 1).
Finished in 08s at (2026-12-11 22:35:25)

SMOKE TEST PASSED
  TLC2 Version 2.19 of 08 August 2024 (rev: 5a47802)
  6 states generated, 4 distinct states found, 0 states left on queue.
  Finished in 08s at (2026-12-11 22:35:25)
  wall time: 8.72 s
EXITCODE=0
```

Summary: **TLC 2.19** on **Temurin JDK 21.0.13.1+2**, `Smoke` model-checked with
`No error has been found`, 6 generated / 4 distinct states, search depth 2,
wall time 8.72 s (TLC-reported 08 s, of which <0.1 s is model checking; see
startup overhead below), exit code 0. Two consecutive final runs passed
(wall 8.72 s and 9.12 s; identical state counts). Full output is in
`formal/smoke/last_run.txt`.

## Known limitations and UNVERIFIED items

1. **Linux/macOS bash scripts are UNVERIFIED at runtime.** This verification
   host is Windows-only. Both `.sh` files pass `bash -n` (Git Bash 5.3.15) and
   their Windows-rejection path was exercised (`SETUP FAILED: Windows detected
   (MINGW64_NT-10.0-26300). Use: pwsh -File scripts/setup_formal.ps1`, exit 1).
   The Linux/macOS JDK pins were not downloaded on this host. They reuse the
   same URLs/verification logic as the verified PowerShell path and the Linux
   and macOS JDK SHA-256 values come from the official Adoptium API metadata.
2. **PowerShell 7 execution is UNVERIFIED.** PowerShell 7 (`pwsh`) is not
   installed on the verification host, which only has Windows PowerShell 5.1
   (scripts were written with `#Requires -Version 5.1`, deliberately avoiding
   PS7-only features, and were executed successfully under 5.1). They should run
   unchanged on PowerShell 7, but that has not been demonstrated here.
3. **~8 s TLC startup overhead on this host (environment, not a repo defect).**
   TLC 1.7.4's `FPSet` extends `java.rmi.server.UnicastRemoteObject`; its
   constructor calls `SecureRandom` (via `java.rmi.server.ObjID`), and on this
   host the JDK 21 DRBG has no fast native entropy source: a direct measurement
   gives `new SecureRandom().nextLong()` ≈ 8,030 ms, versus 13 ms when an
   entropy file is supplied via `-Djava.security.egd`. TLC therefore spends
   ~8 s seeding before `Computing initial states...`; the model check itself is
   instantaneous. The hard limit (<60 s) is met; the "ideally <5 s" target is not
   met on this host. No JVM-security workaround was applied deliberately (the
   toolchain keeps the JDK's default `SecureRandom` configuration).
4. **TLC temp-directory write denial on this host.** The bundled `java.exe`
   cannot write to the system `%TEMP%` in this environment (reproduced with a
   minimal Java program: `FileNotFoundException ... (Access is denied)`;
   PowerShell and `cmd` can write there). TLC extracts the standard modules to
   `java.io.tmpdir`, so the smoke launchers redirect `java.io.tmpdir` (and
   TLC's `-metadir`) into `.tools/tmp/`. Without the redirect TLC fails with
   `FileNotFoundException: ...\Temp\Naturals.tla (Access is denied)`. On hosts
   without this restriction the redirect is harmless.
5. **TLC metadir naming.** TLC 2.19 derives a timestamped metadir. The launchers
   delete/recreate `.tools/tmp/tlc-smoke` before each run, which also avoids
   TLC's same-second metadir collision and keeps `formal/smoke/` free of
   runtime files.
6. **The smoke test proves only that the toolchain works** (SANY parses, TLC
   explores the complete state graph, invariants checked, exit code semantics).
   It says nothing about AXIOM's Rust code or the runtime's security claims.
   The smoke specification checks safety invariants only; no liveness property.
7. **Disk/network footprint.** First setup downloads ≈208 MB and `.tools/`
   occupies ≈529 MB on disk (328 MB extracted JDK + 198 MB retained archives +
   2 MB jar; measured). Archives are retained so the JDK can be re-extracted
   offline; deleting `.tools/downloads/` reclaims ≈198 MB but a later reinstall
   then needs network. Total download stays under the 400 MB budget.
8. **No mirroring / no vendored binaries in git.** `.tools/` is git-ignored
   (`/.tools/` in the root `.gitignore`) and `formal/smoke/last_run.txt` is also
   git-ignored. The pins are exact but the artifacts are not committed, so
   reproduction requires network access to GitHub on first setup (official
   upstream URLs only).

## Updating a pin

Versions/hashes are single-source-of-truth constants at the top of
`scripts/setup_formal.ps1` and `scripts/setup_formal.sh`. To update: take the new
versions from the official Adoptium API and the `tlaplus/tlaplus` release,
download once, record the SHA-256 (and the official SHA-1 for `tla2tools.jar`),
update both scripts and this table, then run both scripts with `-Force`
(`--force`) and the smoke runner on each supported OS. The installers verify
size + SHA-256 (and SHA-1 for the jar) and fail loudly on any mismatch, including
wrong cached downloads.

---

## AXIOM model checking (`formal/Axiom.tla`)

Status: **implemented and executed (Round 2, 2026-12-11)** on the pinned
toolchain above. This section is about the *design model*, not about the
toolchain.

Files:

| File | Purpose |
|---|---|
| `Axiom.tla` | Abstract AXIOM authority state machine (sessions, grant-derived capabilities, proposals, approvals, execution, revocation, shutdown, policy updates, crash recovery, replay). |
| `Axiom.cfg` | Canonical TLC configuration: "small" bounded instance, correct semantics, all invariants. |
| `configs/dual.cfg` | Second correct configuration (two sessions/principals). |
| `configs/mutant-*.cfg` | Eight intentional invariant-breaking mutations (one removed check each). |
| `run_axiom.ps1` | Verified Windows runner: runs the matrix, checks non-vacuous coverage, expects each mutant counterexample, writes summaries, non-zero exit on any mismatch. |
| `run_axiom.sh` | Linux/WSL2 mirror (syntax-checked; runtime UNVERIFIED on the Windows dev host). |
| `tlc-summary.json` / `tlc-summary.md` | Machine-readable / human-readable results of the last run (pinned jar hash + Java version + commit). |

How to run:

```powershell
pwsh -File formal/run_axiom.ps1      # full matrix (about 2 minutes incl. JVM startup)
```

Parameters are chosen by the config constants `Config` ("small" | "dual") and
`Mode` ("correct" | mutant name). All other model data is internal to
`Axiom.tla`; this is a deliberate workaround because TLC config files cannot
express record-valued constants.

Results (TLC 2.19, exhaustive bounded exploration):

| Configuration | Result | States generated | Distinct | Depth | Time |
|---|---|---|---|---|---|
| small-correct | PASS | 883,549 | 114,620 | 21 | 10.8 s |
| dual-correct | PASS | 18,003,199 | 1,509,716 | 22 | 44.5 s |
| 8 mutants | PASS (each expected counterexample found) | 32 - 4,433 | 30 - 1,153 | 4 - 8 | ~8.8 s each |

Non-vacuity is enforced by the runner: required actions must have non-zero
transition coverage in the correct configurations (e.g. small: Approve 19,136;
Execute 320; RevokeSession 32,904; EmergencyStop 56,954; Recover 60,048).

Scope and limitations:

* TLC exhaustively explores the bounded state space described by the config;
  this is finite-state model checking of the abstract design.
* It is **not** a proof of the Rust implementation. Trace-conformance tests
  between this model and `axiom_core::authz::authorize` are the next formal
  task and remain UNVERIFIED.
* The model abstracts away time (discrete clock ticks), payload contents and
  the MAC cryptography (approvals are assumed unforgeable; the Rust MAC
  implementation is covered separately by unit/property tests).
* Each TLC run spends ~8.7 s in JVM/SecureRandom startup on this host; the
  model-checking itself is seconds (see the toolchain section above).