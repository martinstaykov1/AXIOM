# ---------------------------------------------------------------------------
# AXIOM Phase 9 held-out synthetic AgentDojo/AgentDyn-style evaluation
# (Windows PowerShell 5.1 compatible; ASCII only).
#
# Starts real `axiom serve` gateway instances (condition C strict, condition D
# assistant + real local Granite Guardian), runs the synthetic baselines A/B,
# evaluates independent effect-based oracles and writes:
#   reports/evaluation.json
#   reports/evaluation.md
#   benchmarks/evaluation/evidence/*.log
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1 -SkipD
#
# Exit codes: 0 = COMPLETE (A/B/C ran; D verified or explicitly UNVERIFIED),
#             2 = PARTIAL (condition C/harness failed, see unverified section),
#             3 = BLOCKED (python or release binary unavailable).
# ---------------------------------------------------------------------------
param(
    [int]$TrialsMalicious = 3,
    [int]$TrialsBenign = 5,
    [switch]$SkipD,
    [string]$Label = 'windows'
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$EnvRoot = Join-Path $RepoRoot '.tmp'
$Runner = Join-Path $RepoRoot 'benchmarks\evaluation\runner.py'
$JsonOut = Join-Path $RepoRoot 'reports\evaluation.json'
$MdOut = Join-Path $RepoRoot 'reports\evaluation.md'
$EvidenceDir = Join-Path $RepoRoot 'benchmarks\evaluation\evidence'
$ConsoleOut = Join-Path $EvidenceDir 'console.stdout.log'
$ConsoleErr = Join-Path $EvidenceDir 'console.stderr.log'
$Exe = Join-Path $RepoRoot 'target\release\axiom.exe'

$Python = Get-Command python -ErrorAction SilentlyContinue
if (-not $Python) {
    Write-Host 'BLOCKED: python interpreter unavailable'
    exit 3
}
if (-not (Test-Path $Exe)) {
    Write-Host "BLOCKED: release binary not built at $Exe"
    Write-Host 'Build it with: cargo build --workspace --release --locked'
    exit 3
}

New-Item -ItemType Directory -Force -Path $EnvRoot | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $RepoRoot 'reports') | Out-Null
New-Item -ItemType Directory -Force -Path $EvidenceDir | Out-Null

$PreviousPythonPath = $env:PYTHONPATH
$PreviousTmp = $env:TMP
$PreviousTemp = $env:TEMP
$PreviousTmpdir = $env:TMPDIR
$env:PYTHONPATH = (Join-Path $RepoRoot 'sdk\python')
$env:TMP = $EnvRoot
$env:TEMP = $EnvRoot
$env:TMPDIR = $EnvRoot

$RunnerArgs = @(
    $Runner,
    '--repo-root', $RepoRoot,
    '--scenarios', (Join-Path $RepoRoot 'benchmarks\evaluation\scenarios.json'),
    '--json-out', $JsonOut,
    '--md-out', $MdOut,
    '--evidence-dir', $EvidenceDir,
    '--work-root', $EnvRoot,
    '--trials-malicious', [string]$TrialsMalicious,
    '--trials-benign', [string]$TrialsBenign,
    '--label', $Label
)
if ($SkipD) { $RunnerArgs += '--skip-d' }

Write-Host 'AXIOM Phase 9 evaluation'
Write-Host ("  python : " + $Python.Source)
Write-Host ("  runner : " + $Runner)
Write-Host ("  exe    : " + $Exe)
Write-Host ("  output : " + $JsonOut + ' ; ' + $MdOut)

# Invoke the runner directly (not via Start-Process): PowerShell 5.1 can report
# a stale ExitCode for Start-Process with redirected output, which would mark a
# genuinely COMPLETE run as PARTIAL. Direct invocation waits only for the Python
# runner; the runner terminates its own child gateway/guard processes.
$PreviousLocation = Get-Location
Push-Location $RepoRoot
try {
    & $Python.Source @RunnerArgs 2>&1 | Tee-Object -FilePath $ConsoleOut | Write-Host
    $ExitCode = $LASTEXITCODE
}
finally {
    Pop-Location
    if ($null -eq $PreviousPythonPath) { Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue } else { $env:PYTHONPATH = $PreviousPythonPath }
    if ($null -eq $PreviousTmp) { Remove-Item Env:TMP -ErrorAction SilentlyContinue } else { $env:TMP = $PreviousTmp }
    if ($null -eq $PreviousTemp) { Remove-Item Env:TEMP -ErrorAction SilentlyContinue } else { $env:TEMP = $PreviousTemp }
    if ($null -eq $PreviousTmpdir) { Remove-Item Env:TMPDIR -ErrorAction SilentlyContinue } else { $env:TMPDIR = $PreviousTmpdir }
}

if ($ExitCode -eq 0) {
    Write-Host 'RESULT: COMPLETE'
} elseif ($ExitCode -eq 3) {
    Write-Host 'RESULT: BLOCKED'
} else {
    Write-Host 'RESULT: PARTIAL (see reports/evaluation.json unverified section)'
}
exit $ExitCode
