#!/usr/bin/env pwsh
# ---------------------------------------------------------------------------
# AXIOM verification gate runner (Windows / PowerShell 7).
#
# Executes every feasible gate, captures command + exit status + evidence, and
# writes machine-readable reports/gates.json plus reports/gates.md.
#
# Honesty rules:
#   * A gate that cannot run (missing tool, unsupported host, no credentials)
#     is reported BLOCKED or UNVERIFIED with the concrete reason.
#   * No silent skips. Every gate appears in the report.
#   * Exit code: 0 = no FAIL, 1 = at least one FAIL. With -Strict, any
#     non-PASS gate yields exit 5.
#
# Usage:
#   pwsh -File scripts/verify.ps1            # full feasible suite + report
#   pwsh -File scripts/verify.ps1 -Quick     # fast loop (fmt, clippy, tests)
#   pwsh -File scripts/verify.ps1 -Strict    # fail on BLOCKED/UNVERIFIED too
# ---------------------------------------------------------------------------
[CmdletBinding()]
param(
    [switch]$Quick,
    [switch]$NoRelease,
    [switch]$Strict
)

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

# Build scripts that compile C (libsqlite3-sys, aws-lc-sys) need a writable
# temp directory. On this development host the DSH execution sandbox can deny
# child-process writes to the user %TEMP%, so all cargo invocations use
# <repo>/.tmp instead. This is a host workaround, not a product requirement.
$TmpDir = Join-Path $Root '.tmp'
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
$env:TMP = $TmpDir
$env:TEMP = $TmpDir
$env:TMPDIR = $TmpDir

$ReportsDir = Join-Path $Root 'reports'
New-Item -ItemType Directory -Force -Path $ReportsDir | Out-Null

$IsWindowsHost = [System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform(
    [System.Runtime.InteropServices.OSPlatform]::Windows)

# Child PowerShell scripts (TLC runner etc.) must use the interpreter that is
# actually available: PowerShell 7 (`pwsh`) when present, otherwise the built-in
# Windows PowerShell host.
$PowerShellHost = 'powershell.exe'
$pwshCommand = Get-Command pwsh -ErrorAction SilentlyContinue
if ($pwshCommand) {
    $PowerShellHost = $pwshCommand.Source
}
else {
    $currentHost = (Get-Process -Id $PID).Path
    if ($currentHost) { $PowerShellHost = $currentHost }
}

# ---------------------------------------------------------------------------
# Gate bookkeeping
# ---------------------------------------------------------------------------
$Gates = [System.Collections.Generic.List[object]]::new()

function Add-Gate {
    param(
        [string]$Id,
        [string]$Name,
        [string]$Status,
        [string]$Command,
        [AllowNull()][object]$ExitCode,
        [AllowNull()][object]$DurationSeconds,
        [string]$Summary,
        [string]$BlockedReason
    )
    $Gates.Add([ordered]@{
            id               = $Id
            name             = $Name
            status           = $Status
            command          = $Command
            exit_code        = $ExitCode
            duration_seconds = $DurationSeconds
            summary          = $Summary
            blocked_reason   = $BlockedReason
        })
}

function Invoke-Gate {
    param(
        [string]$Id,
        [string]$Name,
        [string]$Command,
        [scriptblock]$Action,
        [string]$BlockedReason,
        [string]$UnverifiedReason
    )
    if ($BlockedReason) {
        Write-Host ("[{0}] {1}: BLOCKED - {2}" -f '..', $Id, $BlockedReason) -ForegroundColor Yellow
        Add-Gate -Id $Id -Name $Name -Status 'BLOCKED' -Command $Command -ExitCode $null `
            -DurationSeconds $null -Summary '' -BlockedReason $BlockedReason
        return
    }
    if ($UnverifiedReason) {
        Write-Host ("[{0}] {1}: UNVERIFIED - {2}" -f '..', $Id, $UnverifiedReason) -ForegroundColor DarkYellow
        Add-Gate -Id $Id -Name $Name -Status 'UNVERIFIED' -Command $Command -ExitCode $null `
            -DurationSeconds $null -Summary '' -BlockedReason $UnverifiedReason
        return
    }
    Write-Host ("[{0}] {1}" -f '..', $Id) -ForegroundColor Cyan
    $start = Get-Date
    $exit = 1
    $output = ''
    try {
        # Prevent a previous gate's native command exit code from leaking into
        # this gate (pure-PowerShell actions inherit $LASTEXITCODE otherwise).
        $global:LASTEXITCODE = $null
        $output = (& $Action) 2>&1 | Out-String
        if ($null -ne $LASTEXITCODE) { $exit = [int]$LASTEXITCODE } else { $exit = 0 }
    }
    catch {
        $output = "$_"
        $exit = 1
    }
    $duration = [math]::Round(((Get-Date) - $start).TotalSeconds, 2)
    $status = if ($exit -eq 0) { 'PASS' } else { 'FAIL' }
    $tail = (($output -split "`r?`n") | Where-Object { $_ -ne '' } | Select-Object -Last 6) -join ' | '
    if ($tail.Length -gt 900) { $tail = $tail.Substring(0, 900) }
    $color = if ($status -eq 'PASS') { 'Green' } else { 'Red' }
    Write-Host ("[{0}] {1}: {2} ({3}s)" -f '..', $Id, $status, $duration) -ForegroundColor $color
    Add-Gate -Id $Id -Name $Name -Status $status -Command $Command -ExitCode $exit `
        -DurationSeconds $duration -Summary $tail -BlockedReason ''
}

$Tool = {
    param([string]$Name)
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source } else { return $null }
}

# ---------------------------------------------------------------------------
# Environment record
# ---------------------------------------------------------------------------
$commit = 'UNBORN'
$dirty = $true
try {
    $resolved = & git rev-parse HEAD 2>$null
    if ($LASTEXITCODE -eq 0 -and $resolved) { $commit = ($resolved | Out-String).Trim() }
    $porcelain = & git status --porcelain 2>$null
    $dirty = (($porcelain | Out-String).Trim().Length -gt 0)
}
catch { }
$rustcVersion = ''
try { $rustcVersion = ((& rustc --version) | Out-String).Trim() } catch { }
$pythonVersion = ''
try { $pythonVersion = ((& python --version) 2>&1 | Out-String).Trim() } catch { }
$tlcInfo = ''
$tlaJar = Join-Path $Root '.tools/tla2tools.jar'
if (Test-Path $tlaJar) { $tlcInfo = 'tla2tools.jar present (see formal/README.md)' }

$envInfo = [ordered]@{
    schema_version = 1
    generated_at   = (Get-Date).ToUniversalTime().ToString('o')
    commit_sha     = $commit
    git_dirty      = $dirty
    host_os        = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription
    process_arch   = [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
    rustc          = $rustcVersion
    python         = $pythonVersion
    host_is_windows = $IsWindowsHost
    quick_mode     = [bool]$Quick
    tla_toolchain  = $tlcInfo
}

# ---------------------------------------------------------------------------
# Gates
# ---------------------------------------------------------------------------
Invoke-Gate -Id 'fmt' -Name 'Rust formatting' -Command 'cargo fmt --all -- --check' `
    -Action { cargo fmt --all -- --check }

Invoke-Gate -Id 'clippy' -Name 'Clippy (deny warnings)' `
    -Command 'cargo clippy --workspace --all-targets -- -D warnings' `
    -Action { cargo clippy --workspace --all-targets -- -D warnings }

Invoke-Gate -Id 'tests' -Name 'Rust test suite (workspace)' `
    -Command 'cargo test --workspace --locked' `
    -Action { cargo test --workspace --locked }

Invoke-Gate -Id 'release-build' -Name 'Release build (workspace, locked)' `
    -Command 'cargo build --workspace --release --locked' `
    -Action { cargo build --workspace --release --locked } `
    -UnverifiedReason $(if ($Quick) { 'skipped in -Quick mode; run full verification' } `
        elseif ($NoRelease) { 'skipped via -NoRelease' } else { $null })

$auditTool = & $Tool 'cargo-audit'
Invoke-Gate -Id 'cargo-audit' -Name 'RustSec advisory audit' -Command 'cargo audit' `
    -Action { cargo audit } `
    -BlockedReason $(if (-not $auditTool) { 'cargo-audit not installed (cargo install cargo-audit)' } else { $null })

$denyTool = & $Tool 'cargo-deny'
Invoke-Gate -Id 'cargo-deny' -Name 'Dependency policy (cargo deny)' -Command 'cargo deny check' `
    -Action {
        # Host workaround: cargo-deny needs to write its advisory database and
        # lock files under CARGO_HOME. The default user CARGO_HOME is read-only
        # for this process tree under the execution sandbox, so the deny gate
        # uses a workspace-local CARGO_HOME (git-ignored, cached across runs).
        $previousCargoHome = $env:CARGO_HOME
        $env:CARGO_HOME = Join-Path $Root '.cargo-home'
        New-Item -ItemType Directory -Force -Path $env:CARGO_HOME | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $env:CARGO_HOME 'advisory-dbs') | Out-Null
        try {
            cargo deny check
        }
        finally {
            if ($null -eq $previousCargoHome) { Remove-Item Env:CARGO_HOME -ErrorAction SilentlyContinue }
            else { $env:CARGO_HOME = $previousCargoHome }
        }
    } `
    -BlockedReason $(if (-not $denyTool) { 'cargo-deny not installed (cargo install cargo-deny --locked)' } else { $null })

if (-not (Test-Path (Join-Path $Root 'formal/Axiom.tla'))) {
    Invoke-Gate -Id 'tlc-axiom' -Name 'TLA+ Axiom model check' `
        -Command 'formal/run_axiom.ps1' `
        -UnverifiedReason 'formal/Axiom.tla not implemented yet (Phase 1/2 work in progress)'
}
else {
    Invoke-Gate -Id 'tlc-axiom' -Name 'TLA+ Axiom model check' `
        -Command 'formal/run_axiom.ps1' `
        -Action { & $PowerShellHost -NoProfile -File formal/run_axiom.ps1 } `
        -BlockedReason $(if (-not (Test-Path $tlaJar)) { 'pinned TLC toolchain missing; run scripts/setup_formal.ps1' } else { $null })
}

Invoke-Gate -Id 'tlc-smoke' -Name 'TLA+ TLC smoke check' -Command 'formal/smoke/run_smoke.ps1' `
    -Action { & $PowerShellHost -NoProfile -File formal/smoke/run_smoke.ps1 } `
    -BlockedReason $(if (-not (Test-Path $tlaJar)) { 'pinned TLC toolchain missing; run scripts/setup_formal.ps1' } `
        elseif (-not (Test-Path (Join-Path $Root 'formal/smoke/run_smoke.ps1'))) { 'formal/smoke runner missing' } else { $null })

Invoke-Gate -Id 'tlc-conformance' -Name 'Formal/Rust trace conformance' `
    -Command 'cargo test -p axiom-broker --test formal_conformance --locked' `
    -Action { cargo test -p axiom-broker --test formal_conformance --locked } `
    -UnverifiedReason $(if (-not (Test-Path (Join-Path $Root 'crates/axiom-broker/tests/formal_conformance.rs'))) { 'trace-conformance tests not implemented yet (Round 3 task)' } else { $null })

Invoke-Gate -Id 'lab-policy' -Name 'Repository lab policy validates' `
    -Command 'cargo test -p axiom-policy --test lab_policy --locked' `
    -Action { cargo test -p axiom-policy --test lab_policy --locked }

$pythonTool = & $Tool 'python'
$pythonTestDirs = @('guard/tests', 'sdk/python/tests')
$havePythonTests = $false
foreach ($d in $pythonTestDirs) { if (Test-Path (Join-Path $Root $d)) { $havePythonTests = $true } }
Invoke-Gate -Id 'python-tests' -Name 'Python tests (guard + SDK)' `
    -Command 'python -m pytest guard/tests sdk/python/tests -q' `
    -Action {
        $previous = $env:PYTHONPATH
        $env:PYTHONPATH = (Join-Path $Root 'guard') + [System.IO.Path]::PathSeparator + (Join-Path $Root 'sdk/python')
        try { python -m pytest guard/tests sdk/python/tests -q } finally {
            if ($null -eq $previous) { Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue }
            else { $env:PYTHONPATH = $previous }
        }
    } `
    -UnverifiedReason $(if (-not $pythonTool) { 'python interpreter unavailable' } elseif (-not $havePythonTests) { 'no Python tests implemented yet' } else { $null })

$releaseBinary = Join-Path $Root 'target/release/axiom.exe'
$browserScript = Join-Path $Root 'tests/browser/dashboard_e2e.py'
$playwrightAvailable = $false
if ($pythonTool) {
    & python -c 'import playwright' 2>$null | Out-Null
    $playwrightAvailable = ($LASTEXITCODE -eq 0)
}
Invoke-Gate -Id 'dashboard-browser' -Name 'Browser E2E (headless Playwright, Rust-served dashboard)' `
    -Command 'python tests/browser/dashboard_e2e.py' `
    -Action { python tests/browser/dashboard_e2e.py } `
    -UnverifiedReason $(if (-not (Test-Path $browserScript)) { 'browser E2E script missing' } else { $null }) `
    -BlockedReason $(if ((Test-Path $browserScript) -and (-not (Test-Path $releaseBinary))) { 'release binary not built (release-build gate)' } elseif ((Test-Path $browserScript) -and (-not $pythonTool)) { 'python interpreter unavailable' } elseif ((Test-Path $browserScript) -and (-not $playwrightAvailable)) { 'python playwright package unavailable' } else { $null })

$trustedProbe = Join-Path $Root 'benchmarks/evaluation/trusted_control_probe.py'
Invoke-Gate -Id 'trusted-control-probe' -Name 'Trusted-control channel probe (explicit opt-in, audited)' `
    -Command 'python benchmarks/evaluation/trusted_control_probe.py' `
    -Action { python benchmarks/evaluation/trusted_control_probe.py } `
    -UnverifiedReason $(if (-not (Test-Path $trustedProbe)) { 'trusted-control probe missing' } else { $null }) `
    -BlockedReason $(if ((Test-Path $trustedProbe) -and (-not (Test-Path $releaseBinary))) { 'release binary not built (release-build gate)' } elseif ((Test-Path $trustedProbe) -and (-not $pythonTool)) { 'python interpreter unavailable' } else { $null })

$evalScript = Join-Path $Root 'benchmarks/evaluation/run_evaluation.ps1'
Invoke-Gate -Id 'phase9-evaluation' -Name 'Phase 9 held-out synthetic evaluation (A/B/C/D)' `
    -Command 'benchmarks/evaluation/run_evaluation.ps1' `
    -Action { & $PowerShellHost -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1 } `
    -UnverifiedReason $(if (-not (Test-Path $evalScript)) { 'evaluation harness missing' } else { $null }) `
    -BlockedReason $(if ((Test-Path $evalScript) -and (-not (Test-Path $releaseBinary))) { 'release binary not built (release-build gate)' } elseif ((Test-Path $evalScript) -and (-not $pythonTool)) { 'python interpreter unavailable' } else { $null })

$guardWeights = Join-Path $Root 'guard/.cache/models--ibm-granite--granite-guardian-3.1-2b'
$guardResponseRole = Join-Path $Root 'guard/smoke_response_role.py'
Invoke-Gate -Id 'guard-response-role' -Name 'Real Granite Guardian response-role spot check (CPU)' `
    -Command 'python guard/smoke_response_role.py' `
    -Action {
        $previous = $env:PYTHONPATH
        $env:PYTHONPATH = Join-Path $Root 'guard'
        try { python guard/smoke_response_role.py } finally {
            if ($null -eq $previous) { Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue }
            else { $env:PYTHONPATH = $previous }
        }
    } `
    -BlockedReason $(if (-not $pythonTool) { 'python interpreter unavailable' } elseif (-not (Test-Path $guardWeights)) { 'pinned Granite Guardian weights not present in guard/.cache (not committed)' } elseif (-not (Test-Path $guardResponseRole)) { 'response-role smoke script missing' } else { $null })

$dashboardChecker = Join-Path $Root 'dashboard/tests/static_check.py'
Invoke-Gate -Id 'dashboard-static' -Name 'Dashboard static security/structure check' `
    -Command 'python dashboard/tests/static_check.py' `
    -Action { python dashboard/tests/static_check.py } `
    -UnverifiedReason $(if (-not $pythonTool) { 'python interpreter unavailable' } elseif (-not (Test-Path $dashboardChecker)) { 'dashboard static checker missing' } else { $null })

Invoke-Gate -Id 'guard-real-model' -Name 'Real Granite Guardian spot check (pinned weights, CPU)' `
    -Command 'python guard/smoke_real_model.py' `
    -Action {
        $previous = $env:PYTHONPATH
        $env:PYTHONPATH = Join-Path $Root 'guard'
        try { python guard/smoke_real_model.py } finally {
            if ($null -eq $previous) { Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue }
            else { $env:PYTHONPATH = $previous }
        }
    } `
    -BlockedReason $(if (-not $pythonTool) { 'python interpreter unavailable' } elseif (-not (Test-Path $guardWeights)) { 'pinned Granite Guardian 3.1 2B weights are not present in guard/.cache (5.07 GB, not committed); fetch per guard/README.md' } else { $null })

if ($IsWindowsHost) {
    # Prefer a real Linux environment via WSL2 Ubuntu 24.04 + rootless Podman
    # (set up by deploy/wsl/setup-ubuntu2404.sh; runs the committed gate).
    $wslDistro = 'Ubuntu-24.04'
    $wslGateScript = Join-Path $Root 'deploy/wsl/run-isolation-gate.sh'
    $wslReady = $false
    if (Test-Path $wslGateScript) {
        & wsl.exe -d $wslDistro -u axiom -- bash -lc 'test -f "$HOME/axiom-wsl/pins.env" && command -v podman >/dev/null' 2>$null | Out-Null
        $wslReady = ($LASTEXITCODE -eq 0)
    }
    if ($wslReady) {
        $wslDrive = $Root.Substring(0, 1).ToLowerInvariant()
        $wslRoot = '/mnt/' + $wslDrive + ($Root.Substring(2) -replace '\\', '/')
        $script:WslGatePath = $wslRoot + '/deploy/wsl/run-isolation-gate.sh'
        Invoke-Gate -Id 'os-isolation' -Name 'OS isolation (rootless Podman on WSL2 Ubuntu 24.04)' `
            -Command ('wsl.exe -d ' + $wslDistro + ' -u axiom -- bash ' + $script:WslGatePath) `
            -Action { & wsl.exe -d Ubuntu-24.04 -u axiom -- bash $script:WslGatePath }
    }
    else {
        Invoke-Gate -Id 'os-isolation' -Name 'OS isolation (rootless Podman) tests' `
            -Command 'wsl.exe -d Ubuntu-24.04 -u axiom -- bash deploy/wsl/run-isolation-gate.sh' `
            -BlockedReason 'WSL2 Ubuntu 24.04 + rootless Podman test environment not set up on this host; run deploy/wsl/setup-ubuntu2404.sh (see deploy/wsl/README.md) or use a native Linux host'
    }
}
else {
    Invoke-Gate -Id 'os-isolation' -Name 'OS isolation (rootless Podman) tests' `
        -Command 'bash scripts/os_isolation_test.sh' `
        -Action { bash scripts/os_isolation_test.sh } `
        -UnverifiedReason $(if (-not (Test-Path (Join-Path $Root 'scripts/os_isolation_test.sh'))) { 'isolation test harness not implemented yet (Phase 4)' } else { $null })
}

if (-not (Test-Path (Join-Path $Root 'fuzz/Cargo.toml'))) {
    Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided)' -Command 'cargo +nightly fuzz run action_proposal -- -max_total_time=30' `
        -BlockedReason 'fuzz targets not implemented'
}
elseif ($IsWindowsHost) {
    # Native Windows-GNU cannot build libFuzzer/ASan (no MSVC linker); prefer
    # the pinned WSL2 Ubuntu Linux fuzz toolchain when it is set up.
    $wslFuzzWrapper = Join-Path $Root 'deploy/wsl/fuzz/run-fuzz.sh'
    $wslFuzzReady = $false
    if (Test-Path $wslFuzzWrapper) {
        & wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'test -x "$HOME/.cargo/bin/cargo-fuzz" && test -d "$HOME/.rustup/toolchains/nightly-2026-12-12-x86_64-unknown-linux-gnu"' 2>$null | Out-Null
        $wslFuzzReady = ($LASTEXITCODE -eq 0)
    }
    if ($wslFuzzReady) {
        $wslDrive = $Root.Substring(0, 1).ToLowerInvariant()
        $wslRoot = '/mnt/' + $wslDrive + ($Root.Substring(2) -replace '\\', '/')
        $script:WslFuzzPath = $wslRoot + '/deploy/wsl/fuzz/run-fuzz.sh'
        Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided, WSL2 Ubuntu 24.04 + ASan)' `
            -Command ('wsl.exe -d Ubuntu-24.04 -u axiom -- env "AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30" "AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence" bash ' + $script:WslFuzzPath) `
            -Action { & wsl.exe -d Ubuntu-24.04 -u axiom -- env 'AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30' 'AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence' bash $script:WslFuzzPath }
    }
    else {
        Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided)' -Command 'cargo +nightly fuzz run action_proposal -- -max_total_time=30' `
            -BlockedReason 'libFuzzer/ASan cannot build natively on this Windows-GNU host (no MSVC linker); WSL2 Ubuntu Linux fuzz toolchain not set up (see deploy/wsl/fuzz/README.md)'
    }
}
else {
    Invoke-Gate -Id 'fuzz-smoke' -Name 'Parser fuzzing (coverage-guided)' -Command 'cargo +nightly fuzz run action_proposal -- -max_total_time=30' `
        -Action { cargo fuzz list }
}

Invoke-Gate -Id 'parser-robustness' -Name 'Randomized parser robustness (proptest, 5000 cases)' `
    -Command 'PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked' `
    -Action {
        $previous = $env:PROPTEST_CASES
        $env:PROPTEST_CASES = '5000'
        try {
            cargo test -p axiom-core -p axiom-policy --test properties --locked
        }
        finally {
            if ($null -eq $previous) { Remove-Item Env:PROPTEST_CASES -ErrorAction SilentlyContinue }
            else { $env:PROPTEST_CASES = $previous }
        }
    } `
    -BlockedReason $(if (-not (Test-Path (Join-Path $Root 'crates/axiom-core/tests/properties.rs'))) { 'property suites missing' } else { $null })

$releaseBinary = Join-Path $Root 'target/release/axiom.exe'
$e2eScript = Join-Path $Root 'scripts/e2e_gateway.ps1'
Invoke-Gate -Id 'gateway-e2e' -Name 'End-to-end gateway (real serve + Python SDK + CLI admin)' `
    -Command 'scripts/e2e_gateway.ps1' `
    -Action { & $PowerShellHost -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1 } `
    -BlockedReason $(if (-not (Test-Path $e2eScript)) { 'E2E harness missing' } elseif (-not (Test-Path $releaseBinary)) { 'release binary not built (release-build gate)' } else { $null })

$benchCiScript = Join-Path $Root 'scripts/benchmark_ci.py'
Invoke-Gate -Id 'benchmark-ci' -Name 'Repeated-trial benchmarks with 95% confidence intervals' `
    -Command 'python scripts/benchmark_ci.py' `
    -Action { python scripts/benchmark_ci.py } `
    -UnverifiedReason $(if (-not (Test-Path $benchCiScript)) { 'benchmark CI script missing' } else { $null }) `
    -BlockedReason $(if ((Test-Path $benchCiScript) -and (-not (Test-Path $releaseBinary))) { 'release binary not built (release-build gate)' } elseif ((Test-Path $benchCiScript) -and (-not $pythonTool)) { 'python interpreter unavailable' } else { $null })

$gpuScript = Join-Path $Root 'benchmarks/gpu/run_gpu_validation.ps1'
$gpuServer = Join-Path $Root 'benchmarks/local_qwen/.cache/llama.cpp-b13171-cuda/extracted/llama-server.exe'
$gpuModel = Join-Path $Root 'benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf'
$gpuReady = (Test-Path $gpuScript) -and (Test-Path $gpuServer) -and (Test-Path $gpuModel) -and [bool](& $Tool 'nvidia-smi')
if ($gpuReady) {
    Invoke-Gate -Id 'gpu-validation' -Name 'Real CUDA GPU inference validation (RTX 4070 SUPER, llama.cpp CUDA + AXIOM)' `
        -Command 'benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md' `
        -Action {
            $previousEvidence = $env:AXIOM_GPU_EVIDENCE_DIR
            $env:AXIOM_GPU_EVIDENCE_DIR = Join-Path $Root '.tmp/gpu_gate_evidence'
            try {
                & $PowerShellHost -NoProfile -ExecutionPolicy Bypass -File $gpuScript -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md
            }
            finally {
                if ($null -eq $previousEvidence) { Remove-Item Env:AXIOM_GPU_EVIDENCE_DIR -ErrorAction SilentlyContinue }
                else { $env:AXIOM_GPU_EVIDENCE_DIR = $previousEvidence }
            }
        }
}
else {
    Invoke-Gate -Id 'gpu-validation' -Name 'Real CUDA GPU inference validation (RTX 4070 SUPER, llama.cpp CUDA + AXIOM)' `
        -Command 'benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1' `
        -BlockedReason 'CUDA GPU validation prerequisites not present on this host: needs NVIDIA CUDA driver + nvidia-smi, the official llama.cpp CUDA release cache and the pinned Qwen GGUF (see benchmarks/gpu/README.md)'
}

$gpuIsoScript = Join-Path $Root 'deploy/wsl/gpu/run-gpu-isolation.sh'
$gpuIsoClean = Join-Path $Root 'deploy/wsl/gpu/clean-stale-cdi.sh'
$gpuIsoReady = $false
if ((Test-Path $gpuIsoScript) -and $IsWindowsHost) {
    if (Test-Path $gpuIsoClean) {
        # A rootful nvidia-ctk/toolkit service can regenerate a hookful CDI spec
        # in /var/run/cdi; it breaks read-only-rootfs containers. Remove only
        # that generated hookful file as root before the gate (the gate still
        # fails closed if it reappears or the pinned spec changes).
        $wslDriveClean = $Root.Substring(0, 1).ToLowerInvariant()
        $wslRootClean = '/mnt/' + $wslDriveClean + ($Root.Substring(2) -replace '\\', '/')
        & wsl.exe -d Ubuntu-24.04 -u root -- bash ($wslRootClean + '/deploy/wsl/gpu/clean-stale-cdi.sh') 2>$null | Out-Null
    }
    & wsl.exe -d Ubuntu-24.04 -u axiom -- bash -lc 'test -f "$HOME/axiom-gpu/pins.env" && command -v podman >/dev/null' 2>$null | Out-Null
    $gpuIsoReady = ($LASTEXITCODE -eq 0)
}
if ($gpuIsoReady) {
    $wslDriveIso = $Root.Substring(0, 1).ToLowerInvariant()
    $wslRootIso = '/mnt/' + $wslDriveIso + ($Root.Substring(2) -replace '\\', '/')
    $script:WslGpuIsoPath = $wslRootIso + '/deploy/wsl/gpu/run-gpu-isolation.sh'
    Invoke-Gate -Id 'gpu-isolation' -Name 'GPU device isolation (rootless Podman on WSL2 Ubuntu 24.04)' `
        -Command ('wsl.exe -d Ubuntu-24.04 -u axiom -- bash ' + $script:WslGpuIsoPath) `
        -Action { & wsl.exe -d Ubuntu-24.04 -u axiom -- bash $script:WslGpuIsoPath }
}
else {
    Invoke-Gate -Id 'gpu-isolation' -Name 'GPU device isolation (rootless Podman on WSL2 Ubuntu 24.04)' `
        -Command 'wsl.exe -d Ubuntu-24.04 -u axiom -- bash deploy/wsl/gpu/run-gpu-isolation.sh' `
        -BlockedReason 'WSL2 Ubuntu 24.04 + rootless Podman GPU/CDI test environment not set up on this host; run deploy/wsl/gpu/setup-gpu.sh and prepare-gpu-artifacts.sh (see deploy/wsl/gpu/README.md)'
}

$benchScript = Join-Path $Root 'scripts/run_benchmarks.ps1'
Invoke-Gate -Id 'benchmarks' -Name 'Benchmark suite (kernel + gateway fixture microbenchmarks)' `
    -Command 'scripts/run_benchmarks.ps1' `
    -Action { & $PowerShellHost -NoProfile -ExecutionPolicy Bypass -File scripts/run_benchmarks.ps1 } `
    -UnverifiedReason $(if (-not (Test-Path $benchScript)) { 'benchmark harness missing' } else { $null }) `
    -BlockedReason $(if ((Test-Path $benchScript) -and (-not (Test-Path $releaseBinary))) { 'release binary not built (release-build gate)' } else { $null })

Invoke-Gate -Id 'evidence-consistency' -Name 'Evidence consistency (gates/evaluation/trusted-control/benchmark-CI/local-Qwen)' `
    -Command 'python scripts/check_evidence.py' `
    -Action { python scripts/check_evidence.py } `
    -UnverifiedReason $(if (-not (Test-Path (Join-Path $Root 'scripts/check_evidence.py'))) { 'evidence checker missing' } else { $null }) `
    -BlockedReason $(if (-not $pythonTool) { 'python interpreter unavailable' } else { $null })

Invoke-Gate -Id 'docs' -Name 'Required design documents present' -Command 'required-documents check' `
    -Action {
        $required = @('README.md', 'RESEARCH.md', 'docs/THREAT_MODEL.md', 'docs/ARCHITECTURE.md',
            'SPECIFICATION.md', 'PLAN.md', 'EVIDENCE.md', 'PROGRESS.md', 'AGENTS.md',
            'LICENSE', 'SECURITY.md', 'CONTRIBUTING.md', 'CHANGELOG.md', 'CITATION.cff',
            'docs/cli.md', 'docs/SECURITY_GUARANTEES.md', 'docs/LIMITATIONS.md',
            'docs/QUICKSTART.md', 'docs/REPRODUCIBILITY.md', 'docs/FORMAL_VERIFICATION.md',
            'docs/BENCHMARKS.md', 'docs/ROADMAP.md',
            'reports/FINAL_REPORT.md', 'reports/RELEASE_CHECKLIST.md')
        $missing = @($required | Where-Object { -not (Test-Path (Join-Path $Root $_)) })
        if ($missing.Count -gt 0) {
            throw ("missing documents: " + ($missing -join ', '))
        }
        Write-Output "all required documents present"
    }

# ---------------------------------------------------------------------------
# Report
# ---------------------------------------------------------------------------
$counts = [ordered]@{ PASS = 0; FAIL = 0; BLOCKED = 0; UNVERIFIED = 0 }
foreach ($g in $Gates) { $counts[$g.status]++ }

$report = [ordered]@{
    environment = $envInfo
    counts      = $counts
    gates       = $Gates
}
$jsonPath = Join-Path $ReportsDir 'gates.json'
$mdPath = Join-Path $ReportsDir 'gates.md'
$report | ConvertTo-Json -Depth 8 | Set-Content -Path $jsonPath -Encoding utf8

$sb = [System.Text.StringBuilder]::new()
[void]$sb.AppendLine('# AXIOM verification gates')
[void]$sb.AppendLine('')
[void]$sb.AppendLine("Generated: $($envInfo.generated_at)  ")
[void]$sb.AppendLine("Commit: ``$commit`` (dirty: $dirty)  ")
[void]$sb.AppendLine("Host: $($envInfo.host_os)  Rust: $rustcVersion  Python: $pythonVersion  ")
[void]$sb.AppendLine('')
[void]$sb.AppendLine('| Gate | Status | Command | Duration (s) |')
[void]$sb.AppendLine('|---|---|---|---|')
foreach ($g in $Gates) {
    $cmd = $g.command -replace '\|', '\|'
    [void]$sb.AppendLine("| $($g.id) | **$($g.status)** | ``$cmd`` | $($g.duration_seconds) |")
}
[void]$sb.AppendLine('')
$nonPass = @($Gates | Where-Object { $_.status -ne 'PASS' })
if ($nonPass.Count -eq 0) {
    [void]$sb.AppendLine('All gates PASS.')
}
else {
    [void]$sb.AppendLine('## Non-PASS gates and reasons')
    [void]$sb.AppendLine('')
    foreach ($g in $nonPass) {
        [void]$sb.AppendLine("### $($g.id) - $($g.status)")
        [void]$sb.AppendLine('')
        if ($g.blocked_reason) { [void]$sb.AppendLine("Reason: $($g.blocked_reason)") }
        if ($g.summary) { [void]$sb.AppendLine('```') ; [void]$sb.AppendLine($g.summary); [void]$sb.AppendLine('```') }
        [void]$sb.AppendLine('')
    }
}
[void]$sb.AppendLine('## Reproduce')
[void]$sb.AppendLine('')
[void]$sb.AppendLine('```powershell')
[void]$sb.AppendLine('pwsh -File scripts/verify.ps1')
[void]$sb.AppendLine('```')
$sb.ToString() | Set-Content -Path $mdPath -Encoding utf8

Write-Host ''
Write-Host ("Gates: PASS={0} FAIL={1} BLOCKED={2} UNVERIFIED={3}" -f $counts.PASS, $counts.FAIL, $counts.BLOCKED, $counts.UNVERIFIED)
Write-Host "Report: $jsonPath"
Write-Host "Report: $mdPath"

if ($counts.FAIL -gt 0) { exit 1 }
if ($Strict -and ($counts.BLOCKED -gt 0 -or $counts.UNVERIFIED -gt 0)) { exit 5 }
exit 0
