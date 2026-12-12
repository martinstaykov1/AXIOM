# Coverage-guided fuzzing report (AXIOM)

**Status: VERIFIED (bounded campaign)** — real coverage-guided fuzzing executed on
Linux x86_64 inside WSL2 Ubuntu 24.04.5 with ASan; **3,812,717 executions, 0
crashes, 0 timeouts, 0 leaks**. Machine-readable twin:
[`reports/fuzzing.json`](fuzzing.json). Harness:
[`deploy/wsl/fuzz/`](../deploy/wsl/fuzz/README.md). Gate context: `EVIDENCE.md`
E8.2/E8.3 (`fuzz-smoke` BLOCKED on the Windows-GNU host) — the execution gap is
now closed, the Windows-GNU host limitation itself is unchanged.

## Verdict

The two committed Cargo Fuzz targets (`action_proposal`, `policy_toml`) were
built unmodified with a pinned nightly toolchain + AddressSanitizer and fuzzed
for a bounded wall-clock budget. No crash/timeout/leak/OOM occurred and no crash
artifact was produced. This is **bounded smoke-scale evidence**, not a proof of
absence, and it is **WSL2, not bare metal**.

| Run | Target | Seconds | `-max_len` | Executions | Exec/s | `cov` edges | `ft` features | Peak RSS | Result |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `action_proposal` | 60 | 8,192 | 1,216,403 | 19,941 | 1,656 | 12,880 | 568 MB | clean |
| 2 | `policy_toml` | 60 | 16,384 | 228,256 | 3,741 | 3,563 | 22,346 | 525 MB | clean |
| 3 | `action_proposal` (primary, extended) | 120 | 8,192 | 2,368,058 | 19,570 | 1,773 | 15,092 | 500 MB | clean |
| **Σ** | | **243 s fuzz** | | **3,812,717** | | | | | **0 findings** |

Campaign wall clock 246 s (2026-12-12T02:55:47Z → 02:59:53Z). Crash artifacts:
0 (`find ~/axiom-fuzz-work/artifacts -type f` → 0). No `AddressSanitizer`/
`LeakSanitizer`/`deadly signal`/`== ERROR` lines in any run log. Build:
`cargo +nightly-2026-12-12 fuzz build` exit 0, 0 warnings; binaries carry
416–419 `__asan` and 12–13 `__sanitizer_cov` symbols.

**There are no findings to minimize or fix.** No target or harness bug blocked
the run after the one-time environment prerequisite (`g++`) was installed.

## Environment and pins

| Fact | Value |
|---|---|
| Host | Windows 11 `10.0.26300.10248`; WSL `3.0.5.0`, kernel `6.18.58.1-1`, default v2 |
| Distro | Ubuntu 24.04.5 LTS (noble), kernel `6.18.58.1-microsoft-standard-WSL2`, **WSL2 virtualized** |
| Resources | 28 vCPU / 15 GiB RAM / 4 GiB swap visible; fuzzing run single-worker, resource-modest |
| User | `axiom` (uid 1000, non-root); root only for the one-time `apt-get install g++ libc6-dev` |
| Toolchain pin | `nightly-2026-12-12` → `rustc 1.102.0-nightly (cb1dc3302 2026-12-11)`, `cargo 1.102.0-nightly (7eba9fe95 2026-12-11)`, rustup 1.29.3 |
| cargo-fuzz pin | `0.13.2` (`cargo install cargo-fuzz --version 0.13.2 --locked`) — same pin as `EVIDENCE.md` E0.6 |
| libfuzzer-sys | `0.4.13` committed (unchanged) |
| Sanitizer | AddressSanitizer + sancov (cargo-fuzz build defaults; exact RUSTFLAGS in `reports/fuzzing.json`) |
| Build/corpus dirs | `CARGO_TARGET_DIR=$HOME/axiom-fuzz-target`, corpus/artifacts in `$HOME/axiom-fuzz-work` — outside the repo |

The repo toolchain pin (`rust-toolchain.toml` = `1.99.0`) was not modified; the
wrapper invokes `cargo +nightly-2026-12-12` explicitly (nightly is required for
`-Zsanitizer`).

## Exact commands

One-time setup (outside the repo):

```powershell
wsl.exe -d Ubuntu-24.04 -u root -- bash -lc "apt-get update -qq && apt-get install -y --no-install-recommends g++ libc6-dev"
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "export PATH=`$HOME/.cargo/bin:`$PATH; rustup toolchain install nightly-2026-12-12 --profile minimal"
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "export PATH=`$HOME/.cargo/bin:`$PATH; cargo +nightly-2026-12-12 install cargo-fuzz --version 0.13.2 --locked"
```

Evidence-generating run:

```powershell
wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc "AXIOM_FUZZ_PLAN='action_proposal=60 policy_toml=60 action_proposal=120' bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh"
# exit 0; logs in deploy/wsl/fuzz/evidence/
```

The wrapper builds with `cargo +nightly-2026-12-12 fuzz build` from `fuzz/`, then
executes each target's libFuzzer binary for the planned seconds with
`-max_total_time=<s> -timeout=10 -rss_limit_mb=2048 -max_len=<cap>
-use_value_profile=1 -print_final_stats=1 -artifact_prefix=<WSL home>`. It uses
the direct binary rather than `cargo fuzz run` because `cargo fuzz run`
unconditionally creates `<repo>/fuzz/artifacts/<target>/` in the checkout
(observed in a probe); the fuzzing semantics are identical.

## Repo hygiene

- Repo write guard: **UNCHANGED** — SHA-256 of every file under `fuzz/` except
  `fuzz/target/` identical before/after; no `fuzz/artifacts/` created in the
  checkout; `CARGO_TARGET_DIR` honored.
- No Rust source, fuzz target, corpus seed, `Cargo.toml`/`Cargo.lock` change;
  no git command was run.
- Only writes by this subagent: `deploy/wsl/fuzz/**`, `reports/fuzzing.json`,
  `reports/fuzzing.md`.

## Gate integration (lead action required)

`scripts/verify.ps1` currently hardcodes `fuzz-smoke = BLOCKED` for the
Windows-GNU host, and `scripts/verify.sh` calls `cargo +nightly fuzz run` (the
`nightly` alias is not installed in this distro; also that command writes
`fuzz/artifacts/`). To turn the row into execution evidence, mirror the existing
`os-isolation` WSL2 pattern:

```powershell
$fuzzReady = $false
& wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'export PATH=$HOME/.cargo/bin:$PATH; rustup toolchain list | grep -q nightly-2026-12-12 && command -v cargo-fuzz >/dev/null' 2>$null | Out-Null
$fuzzReady = ($LASTEXITCODE -eq 0)
if ($fuzzReady) {
    Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided)' `
        -Command 'wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/fuzz/run-fuzz.sh' `
        -Action { & wsl.exe -d Ubuntu-24.04 -u axiom -- bash $script:WslFuzzPath }
}
```

Gate exit mapping: `0` → PASS (label it WSL2/coverage-guided bounded), `1` →
FAIL (crash found), `2` → BLOCKED (tooling). For a quick gate use
`AXIOM_FUZZ_PLAN='action_proposal=30 policy_toml=30'`; default is 60 s/target.
Suggested EVIDENCE.md row (lead scope): E8.2 stays true (Windows-GNU host
limitation); add an E8.6 row with the bounded campaign numbers and the
WSL2/bounded-time disclosures above.

**Can the Windows fuzz-smoke gate now be considered covered by this WSL2 run?**
The *execution evidence* now exists: if the lead wires the wrapper into
`verify.ps1` and re-runs the suite, the row can be PASS(WSL2). The Windows-GNU
host itself still cannot run libFuzzer/ASan, and this run is not bare-metal
Linux — that host-specific claim must not be upgraded without a wired gate and a
green re-run.

## Limitations / non-claims

1. **Bounded, not proof of absence** — 246 s / 3.81 M executions is a
   smoke-scale campaign; no long-running/CI/OSS-Fuzz-style fuzzing.
2. **WSL2 virtualized kernel**, not bare-metal Ubuntu; hardware/kernel
   differences uncharacterized.
3. **ASan only** — no UBSan/MSan/TSan/careful mode; std uninstrumented
   (cargo-fuzz default, no `--build-std`); no line-coverage report
   (`cargo fuzz coverage`/llvm-cov not run); `cov`/`ft` are libFuzzer
   edge/feature counters.
4. **Bounded inputs** — `-max_len` 8 KiB / 16 KiB; the `policy_toml` harness'
   own >256 KiB early return and the real 1 MiB `load_str` bound are not reached.
5. **Corpus provenance** — 3 committed seeds + fuzzer-generated units kept in
   WSL home (not committed, regenerable, not cross-run deduplicated/merged); no
   dictionary exists in the repo, so none was used.
6. **Single worker per run** (28 vCPU available); no `-fork`/`-jobs` parallelism.
7. **Randomized** — versions/commands/time bounds pinned, results statistical.
8. **Scope** — only the two committed parser boundaries; no broker/gateway/
   network/model path fuzzed.
9. Windows-GNU and MSVC hosts remain unable to run libFuzzer.

## Cleanup

WSL distro terminated; `wsl.exe -l --running` → "There are no running
distributions."; no fuzz process left (checked before termination). Distro
remains registered with the pinned toolchain, generated corpus (11,236 units,
45 MB) and build cache (330 MB) for reproducibility; removal instructions are in
[`deploy/wsl/fuzz/README.md`](../deploy/wsl/fuzz/README.md).

## Evidence index

All under [`deploy/wsl/fuzz/evidence/`](../deploy/wsl/fuzz/evidence/):
`summary.log`, `summary.json`, `tooling.log`, `build.log`,
`run-1-action_proposal-60s.log`, `run-2-policy_toml-60s.log`,
`run-3-action_proposal-120s.log`, `binary-facts.log`, `corpus-facts.log`,
`setup-prerequisite.log`, `host-facts.log`, `final-state.log`.
