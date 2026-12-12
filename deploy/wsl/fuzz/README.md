# Coverage-guided fuzzing harness (WSL2 Ubuntu 24.04)

Status: **EXECUTED 2026-12-12 on this host via WSL2 Ubuntu 24.04.5 — bounded
coverage-guided runs of both committed cargo-fuzz targets completed with no
crash/timeout/leak: 3,812,717 executions in 246 s, 0 crash artifacts.**
Full adjudication: [`reports/fuzzing.md`](../../../reports/fuzzing.md) and
[`reports/fuzzing.json`](../../../reports/fuzzing.json). Evidence:
[`evidence/`](evidence/).

This directory exists because the Windows-GNU development host cannot run
libFuzzer/ASan (see [`fuzz/README.md`](../../../fuzz/README.md) and `EVIDENCE.md`
E8.2). The two committed Cargo Fuzz targets are unchanged and are built/run
here on Linux x86_64 inside the already-registered WSL2 Ubuntu 24.04 distro.
This is a validation harness, not a product deployment.

## What was actually verified

| Run | Target | Wall time | Executions | Exec/s | libFuzzer `cov` edges | `ft` features | Crash artifacts | Result |
|---|---|---|---|---|---|---|---|---|
| 1 | `action_proposal` | 61 s | 1,216,403 | 19,941 | 1,656 | 12,880 | 0 | clean bounded run |
| 2 | `policy_toml` | 61 s | 228,256 | 3,741 | 3,563 | 22,346 | 0 | clean bounded run |
| 3 | `action_proposal` (primary, extended) | 121 s | 2,368,058 | 19,570 | 1,773 | 15,092 | 0 | clean bounded run |

Totals: **3,812,717 executions / 246 s fuzz wall time / 0 crashes / 0 timeouts /
0 leaks / 0 OOM**; peak RSS ≤ 568 MB; ASan-instrumented binaries
([`evidence/binary-facts.log`](evidence/binary-facts.log): 416-419 `__asan`
symbols, 12-13 `__sanitizer_cov` symbols per binary). Both targets build and run
from the committed sources with no edits (`repo write guard: UNCHANGED`).

## Pinned tooling (installed by this harness, outside the repo)

| Artifact | Pin |
|---|---|
| Rust nightly toolchain | `nightly-2026-12-12` → `rustc 1.102.0-nightly (cb1dc3302 2026-12-11)`, `cargo 1.102.0-nightly (7eba9fe95 2026-12-11)` (rustup 1.29.3) |
| `cargo-fuzz` | `0.13.2` (`cargo install cargo-fuzz --version 0.13.2 --locked`, matches the repo's `EVIDENCE.md` E0.6 ledger pin; `cargo-fuzz --version` = 0.13.2) |
| `libfuzzer-sys` | `0.4.13` (committed in `fuzz/Cargo.toml` / `fuzz/Cargo.lock`; not changed) |
| Sanitizer | AddressSanitizer + sancov, cargo-fuzz build defaults |
| C++ build prerequisite | `g++` 13.3.0-6ubuntu2~24.04.2 + `libc6-dev` (the `libfuzzer-sys` C/C++ runtime is built with `cc`; without a `c++` compiler the build fails — see [`evidence/setup-prerequisite.log`](evidence/setup-prerequisite.log)) |
| Build/corpus root | `CARGO_TARGET_DIR=$HOME/axiom-fuzz-target` (330 MB), workspace/paths outside the repo; corpus/artifacts under `$HOME/axiom-fuzz-work` (45 MB after the campaign) |

The repo toolchain pin (`rust-toolchain.toml` → `1.99.0`) is **not** modified;
the wrapper always invokes `cargo +nightly-2026-12-12` explicitly. Nightly is
required for `-Zsanitizer`, and the pinned date keeps the build reproducible
(rustup keeps the date-named toolchain installed).

## Environment actually used (captured facts)

| Fact | Value |
|---|---|
| WSL | `3.0.5.0`, default version 2, kernel `6.18.58.1-1`, Windows `10.0.26300.10248` |
| Distro | `Ubuntu 24.04.5 LTS` (noble), WSL2 virtualized kernel `6.18.58.1-microsoft-standard-WSL2` |
| CPU / memory visible | 28 vCPU / 15 GiB (4 GiB swap) |
| Operator user | `axiom` (uid 1000, non-root) |
| Repo path in guest | `/mnt/c/Users/marti/Downloads/dfg` |
| Root used? | Only for the one-time `apt-get install g++ libc6-dev`; the fuzz build/run executes as `axiom` |

## One-time setup (non-interactive, outside the repo)

```powershell
# 1. pinned nightly with a C++ compiler for the libFuzzer runtime
wsl.exe -d Ubuntu-24.04 -u root -- bash -lc "apt-get update -qq && apt-get install -y --no-install-recommends g++ libc6-dev"
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "export PATH=`$HOME/.cargo/bin:`$PATH; rustup toolchain install nightly-2026-12-12 --profile minimal"
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "export PATH=`$HOME/.cargo/bin:`$PATH; cargo +nightly-2026-12-12 install cargo-fuzz --version 0.13.2 --locked"
```

Versions are re-checked by the wrapper on every run; if the toolchain or
`cargo-fuzz` pin is missing/mismatched it exits `2` with the exact install
command instead of fuzzing with unpinned tools.

## Run

```powershell
wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh
```

Bounds/plan are env-overridable, e.g. the evidence-generating invocation:

```powershell
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "AXIOM_FUZZ_PLAN='action_proposal=60 policy_toml=60 action_proposal=120' bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh"
```

The wrapper:

1. checks the pinned toolchain + `cargo-fuzz 0.13.2` + committed targets,
2. snapshots `fuzz/` (sources, corpus, lock) for a repo-write guard,
3. runs `cargo +nightly-2026-12-12 fuzz build` (ASan, committed targets unchanged),
4. executes each requested target for `target=seconds` with explicit libFuzzer
   flags (`-max_total_time`, `-timeout=10`, `-rss_limit_mb=2048`, `-max_len`,
   `-use_value_profile=1`, `-print_final_stats=1`, per-run `-artifact_prefix`),
5. writes logs to [`evidence/`](evidence/), copies any crash artifact to
   `evidence/crashes/<target>/`, verifies `fuzz/` is unchanged and no fuzz
   process is left, and prints/records a summary.

Exit codes (for gate wiring): `0` = all bounded runs completed, no crash;
`1` = crash/timeout/leak/OOM found (artifact preserved); `2` = tooling/setup
failure. Exit `2` is **not** a pass.

### Why the wrapper executes the libFuzzer binary directly

`cargo fuzz run` unconditionally creates `<repo>/fuzz/artifacts/<target>/` in
the checkout (verified: empty directories appeared after a probe run). This
harness must not write into `fuzz/`, so the wrapper runs the exact binary that
`cargo fuzz build` produced with the same flags cargo-fuzz would pass (cargo-fuzz
only adds `ASAN_OPTIONS=detect_odr_violation=0` and its own artifact prefix,
both replicated/overridden here). The committed `cargo +nightly fuzz run`
instructions in `fuzz/README.md` remain valid on a machine where writing
`fuzz/artifacts/` is acceptable; the fuzzing semantics are identical.

## Evidence files (all under `evidence/`)

| File | Content |
|---|---|
| `summary.log`, `summary.json` | harness run summary (machine-readable per-run executions/coverage/result/exit code) |
| `tooling.log` | OS/kernel/CPU/memory/host triple/user + exact rustc/cargo/rustup/cargo-fuzz versions used |
| `build.log` | `cargo +nightly-2026-12-12 fuzz build` output (0 warnings) |
| `run-1-action_proposal-60s.log`, `run-2-policy_toml-60s.log`, `run-3-action_proposal-120s.log` | full libFuzzer output for each bounded run (command line, DONE/stat counters, exit code) |
| `binary-facts.log` | ELF type, ASan/sancov/libFuzzer symbol counts, build IDs, sizes |
| `corpus-facts.log` | corpus provenance/size, artifacts count, target-dir size, no `fuzz/artifacts` created in repo |
| `setup-prerequisite.log` | first-build failure without a C++ compiler + the `g++` resolution (host fact, not a repo defect) |
| `host-facts.log` | Windows/WSL versions and running distro state |
| `final-state.log` | post-run cleanup state (no fuzz processes, distro state, disk use) |

## How the lead's gate should call it

The Windows gate (`scripts/verify.ps1` `fuzz-smoke`) currently hardcodes
`BLOCKED` with the Windows-GNU reason; the Linux runner (`scripts/verify.sh`)
calls `cargo +nightly fuzz run action_proposal -- -max_total_time=30`. To turn
the host-specific row into real execution evidence, mirror the existing
`os-isolation` WSL2 pattern:

```powershell
# scripts/verify.ps1, next to the os-isolation WSL branch
$fuzzReady = $false
if ($IsWindowsHost) {
    & wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'export PATH=$HOME/.cargo/bin:$PATH; rustup toolchain list | grep -q nightly-2026-12-12 && command -v cargo-fuzz >/dev/null' 2>$null | Out-Null
    $fuzzReady = ($LASTEXITCODE -eq 0)
}
if ($fuzzReady) {
    Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided)' `
        -Command 'wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/fuzz/run-fuzz.sh' `
        -Action { & wsl.exe -d Ubuntu-24.04 -u axiom -- bash $script:WslFuzzPath }
}
```

Notes for the Linux `verify.sh` path: in this distro the convenience alias
`nightly` is **not** installed (only the pinned `nightly-2026-12-12`); either
install `rustup toolchain install nightly` alongside it or point that gate at
`deploy/wsl/fuzz/run-fuzz.sh`. Also note `cargo fuzz run` writes
`fuzz/artifacts/` into the checkout.

The Windows-GNU host-specific claim in `EVIDENCE.md` E8.2/E8.3 stays true until
the gate is rewired and re-run: this run provides the Linux/WSL2 execution
evidence, but it does not make the Windows-GNU host libFuzzer-capable and it is
**not** bare-metal Linux.

## Non-claims / limitations

- **Bounded campaign, not a proof of absence.** 246 s of fuzzing over two
  targets; absence of a crash in this budget is not evidence that the parsers
  are defect-free. No long-running/OSS-Fuzz-style campaign, no CI fuzzing.
- **WSL2, not bare metal.** Virtualized Microsoft kernel
  `6.18.58.1-microsoft-standard-WSL2`; bare-metal Ubuntu/CPU differences are not
  characterized.
- **ASan only.** cargo-fuzz default AddressSanitizer + coverage; no UBSan, MSan,
  TSan or `cargo-careful`; std is not ASan-instrumented (cargo-fuzz default, no
  `--build-std`). Coverage counters (`cov`/`ft`) are libFuzzer edge/feature
  counters, not source-line coverage; `cargo fuzz coverage`/llvm-cov was not run.
- **Bounded inputs.** `-max_len` 8 KiB (`action_proposal`) / 16 KiB
  (`policy_toml`), so the `policy_toml` harness's own >256 KiB early-return path
  is not exercised; the real `load_str` 1 MiB bound is exercised only up to the
  fuzz input cap.
- **Corpus provenance.** Starts from the 3 committed seeds
  (`fuzz/corpus/`), then fuzzer-generated units are retained in
  `$HOME/axiom-fuzz-work/corpus` (not committed, regenerable, no dedup/merge
  guarantee across runs). No dictionary files exist in the repo, so none was
  used.
- **Single worker per run.** One libFuzzer process at a time (resource-modest),
  not `-fork`/`-jobs`; the 28 vCPU are not fully utilized.
- **Randomized, not deterministic.** Re-runs produce different execution
  counts/corpus; versions, commands and time bounds are pinned, the fuzz result
  is statistical.
- **Scope.** Only the two committed parse boundaries (`axiom-core` action JSON,
  `axiom-policy` TOML); no other crate, network, model or broker surface was
  fuzzed.
- No Rust source, `fuzz/` target, corpus seed, `Cargo.toml`/`Cargo.lock` change
  was made by this harness (repo-write guard recorded `UNCHANGED`).

## Cleanup

```powershell
wsl.exe --terminate Ubuntu-24.04
wsl.exe -l --running          # expect no running distros
```

The distro is intentionally left **registered** with the pinned toolchain and
the generated corpus for reproducibility (disk: WSL vhdx grows; the ext4
toolchain/corpus/target data is ~0.4 GB in guest). To reclaim it:

```bash
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'rm -rf ~/axiom-fuzz-work ~/axiom-fuzz-target'
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'export PATH=$HOME/.cargo/bin:$PATH; rustup toolchain uninstall nightly-2026-12-12; cargo uninstall cargo-fuzz'
```
