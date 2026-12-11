# AXIOM TLA+ model-checking runner (Windows PowerShell 5.1+).
#
# Runs the pinned TLC toolchain over formal/Axiom.tla with several bounded
# configurations:
#   * two "correct" configurations must pass all safety invariants and show
#     non-vacuous action coverage (effects/approvals/revocations/stops occur),
#   * eight intentional mutant configurations must each produce a
#     counterexample for the specific invariant whose check the mutant removes.
#
# Results are written to formal/tlc-summary.json and formal/tlc-summary.md.
# TLC logs and metadata stay under .tools/tmp (git-ignored).
#
# Honesty rules: a mutant that does NOT violate its invariant is a FAIL (the
# invariant would be vacuous); a correct spec that fails is a FAIL; missing
# toolchain is reported as BLOCKED and exits 2.
[CmdletBinding()]
param(
    [switch]$SkipMutants
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Continue'

$FormalDir = $PSScriptRoot
$RepoRoot = Split-Path -Parent $FormalDir
$ToolsDir = Join-Path $RepoRoot '.tools'
$JarPath = Join-Path $ToolsDir 'tla2tools.jar'
$TmpRoot = Join-Path $ToolsDir 'tmp'
$MetaBase = Join-Path $TmpRoot 'tlc-axiom'
$LogDir = Join-Path $TmpRoot 'tlc-logs'
$SummaryJson = Join-Path $FormalDir 'tlc-summary.json'
$SummaryMd = Join-Path $FormalDir 'tlc-summary.md'

if (-not (Test-Path -LiteralPath $FormalDir)) { throw 'formal directory not found' }
if (-not (Test-Path -LiteralPath (Join-Path $FormalDir 'Axiom.tla'))) {
    throw 'formal/Axiom.tla not found'
}
if (-not (Test-Path -LiteralPath $JarPath)) {
    Write-Host 'BLOCKED: pinned TLC toolchain missing.' -ForegroundColor Yellow
    Write-Host 'Run scripts/setup_formal.ps1 first, then re-run this script.'
    exit 2
}

# --- Locate Java (bundled JDK preferred) -----------------------------------
$javaPath = $null
$javaSource = $null
$candidates = @(Get-ChildItem -Path (Join-Path $ToolsDir 'jdk-*\bin\java.exe') -ErrorAction SilentlyContinue)
if ($candidates.Count -gt 0) {
    $javaPath = ($candidates | Sort-Object -Property FullName | Select-Object -Last 1).FullName
    $javaSource = 'bundled .tools JDK'
}
else {
    $systemJava = Get-Command java.exe -ErrorAction SilentlyContinue
    if ($null -ne $systemJava) {
        $javaPath = $systemJava.Source
        $javaSource = 'system Java fallback (no bundled JDK)'
    }
}
if (-not $javaPath) {
    Write-Host 'BLOCKED: no Java runtime found.' -ForegroundColor Yellow
    exit 2
}
$previousPreference = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
try { $javaVersionLine = [string](& $javaPath -version 2>&1 | Select-Object -First 1) }
finally { $ErrorActionPreference = $previousPreference }

# --- Scratch directories (must stay inside .tools) -------------------------
$toolsPrefix = [System.IO.Path]::GetFullPath($ToolsDir).TrimEnd([System.IO.Path]::DirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
foreach ($dir in @($TmpRoot, $MetaBase, $LogDir)) {
    $full = [System.IO.Path]::GetFullPath($dir)
    if (-not $full.StartsWith($toolsPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to use a scratch directory outside .tools: $full"
    }
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
}

# --- Run matrix -------------------------------------------------------------
$runs = @(
    @{ Name = 'small-correct'; Cfg = 'Axiom.cfg'; Expect = 'pass'; Invariant = ''; Coverage = $true },
    @{ Name = 'dual-correct'; Cfg = 'configs/dual.cfg'; Expect = 'pass'; Invariant = ''; Coverage = $true },
    @{ Name = 'mutant-no-shutdown'; Cfg = 'configs/mutant-no-shutdown.cfg'; Expect = 'fail'; Invariant = 'NoEffectAfterShutdownAck'; Coverage = $false },
    @{ Name = 'mutant-no-revocation'; Cfg = 'configs/mutant-no-revocation.cfg'; Expect = 'fail'; Invariant = 'NoExecutionAfterRevocation'; Coverage = $false },
    @{ Name = 'mutant-ignore-uses'; Cfg = 'configs/mutant-ignore-uses.cfg'; Expect = 'fail'; Invariant = 'NoCapabilityReuseBeyondScope'; Coverage = $false },
    @{ Name = 'mutant-ignore-label'; Cfg = 'configs/mutant-ignore-label.cfg'; Expect = 'fail'; Invariant = 'NoUnauthorizedRelease'; Coverage = $false },
    @{ Name = 'mutant-self-grant'; Cfg = 'configs/mutant-self-grant.cfg'; Expect = 'fail'; Invariant = 'NoSelfGrantedPermissions'; Coverage = $false },
    @{ Name = 'mutant-unauthorized-policy-change'; Cfg = 'configs/mutant-unauthorized-policy-change.cfg'; Expect = 'fail'; Invariant = 'NoUnauthorizedPolicyChange'; Coverage = $false },
    @{ Name = 'mutant-skip-receipt'; Cfg = 'configs/mutant-skip-receipt.cfg'; Expect = 'fail'; Invariant = 'EveryEffectHasReceipt'; Coverage = $false },
    @{ Name = 'mutant-replay-uncertain'; Cfg = 'configs/mutant-replay-uncertain.cfg'; Expect = 'fail'; Invariant = 'NoDuplicateEffects'; Coverage = $false }
)
if ($SkipMutants) {
    $runs = @($runs | Where-Object { $_.Expect -eq 'pass' })
}

# Actions that must be exercised for the proofs to be non-vacuous.
$requiredCoverage = @('CreateSession', 'Approve', 'Execute', 'RevokeSession',
    'EmergencyStop', 'AdvanceTime', 'PolicyUpdate', 'Recover', 'FinalizeIntent')

$results = New-Object System.Collections.Generic.List[object]
$overallPass = $true
$started = Get-Date

foreach ($run in $runs) {
    $name = [string]$run.Name
    $cfgPath = Join-Path $FormalDir ([string]$run.Cfg)
    if (-not (Test-Path -LiteralPath $cfgPath)) {
        Write-Host "[$name] FAIL: config not found: $cfgPath" -ForegroundColor Red
        $overallPass = $false
        $results.Add([ordered]@{ name = $name; config = [string]$run.Cfg; status = 'FAIL'; reason = 'config file missing' })
        continue
    }
    $metaDir = Join-Path $MetaBase $name
    if (Test-Path -LiteralPath $metaDir) { Remove-Item -LiteralPath $metaDir -Recurse -Force }
    New-Item -ItemType Directory -Path $metaDir | Out-Null
    $logPath = Join-Path $LogDir ($name + '.log')

    $arguments = @('-XX:+UseParallelGC', "-Djava.io.tmpdir=$TmpRoot", '-cp', $JarPath,
        'tlc2.TLC', '-workers', '4', '-seed', '1', '-metadir', $metaDir, '-config', $cfgPath)
    if ($run.Coverage) { $arguments += @('-coverage', '1') }
    $arguments += 'Axiom.tla'

    Write-Host "[$name] running TLC ($($run.Expect)) ..." -ForegroundColor Cyan
    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $logLines = New-Object 'System.Collections.Generic.List[string]'
    $exitCode = $null
    Push-Location -LiteralPath $FormalDir
    $outerPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $javaPath @arguments 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) {
                $line = $_.Exception.Message
            }
            else {
                $line = [string]$_
            }
            $logLines.Add($line)
        }
        $exitCode = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $outerPreference
        Pop-Location
        $stopwatch.Stop()
    }
    $logText = ($logLines -join [System.Environment]::NewLine) + [System.Environment]::NewLine
    [System.IO.File]::WriteAllText($logPath, $logText, (New-Object System.Text.UTF8Encoding($false)))

    $noError = $logText -match 'No error has been found'
    $completed = $logText -match 'Model checking completed'
    $violated = @([regex]::Matches($logText, 'Invariant ([A-Za-z0-9_]+) is violated') |
        ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
    $statesMatch = [regex]::Match($logText, '(\d+) states generated, (\d+) distinct states found')
    $statesGenerated = $null
    $statesDistinct = $null
    if ($statesMatch.Success) {
        $statesGenerated = [int64]$statesMatch.Groups[1].Value
        $statesDistinct = [int64]$statesMatch.Groups[2].Value
    }
    $depthMatch = [regex]::Match($logText, 'depth of the complete state graph search is (\d+)')
    $depth = if ($depthMatch.Success) { [int]$depthMatch.Groups[1].Value } else { $null }

    # Coverage per action.
    $coverage = [ordered]@{}
    foreach ($match in [regex]::Matches($logText, '<([A-Za-z0-9_]+) line \d+, col \d+ to line \d+, col \d+ of module Axiom>: (\d+):(\d+)')) {
        $coverage[$match.Groups[1].Value] = [ordered]@{
            states = [int64]$match.Groups[2].Value
            transitions = [int64]$match.Groups[3].Value
        }
    }

    $status = 'FAIL'
    $reason = ''
    if ($run.Expect -eq 'pass') {
        $coverageOk = $true
        $missing = @()
        if ($run.Coverage) {
            foreach ($action in $requiredCoverage) {
                if (-not $coverage.Contains($action) -or [int64]$coverage[$action].transitions -eq 0) {
                    $coverageOk = $false
                    $missing += $action
                }
            }
        }
        if ($exitCode -eq 0 -and $noError -and $completed -and $coverageOk) {
            $status = 'PASS'
            if ($missing.Count -gt 0) { $reason = "missing coverage: $($missing -join ', ')" }
        }
        elseif (-not $noError) {
            $reason = 'TLC reported an error or violation'
        }
        elseif (-not $coverageOk) {
            $reason = "non-vacuous coverage missing: $($missing -join ', ')"
        }
        else {
            $reason = "unexpected exit code $exitCode"
        }
    }
    else {
        $expected = [string]$run.Invariant
        if ($violated -contains $expected) {
            $status = 'PASS'
        }
        else {
            $status = 'FAIL'
            $found = if ($violated.Count -gt 0) { $violated -join ',' } else { 'none' }
            $reason = "expected invariant '$expected' to be violated; observed: $found"
        }
    }
    if ($status -ne 'PASS') { $overallPass = $false }
    $color = if ($status -eq 'PASS') { 'Green' } else { 'Red' }
    Write-Host ("[{0}] {1}: states={2} distinct={3} depth={4} {5}" -f $name, $status, $statesGenerated, $statesDistinct, $depth, $reason) -ForegroundColor $color

    $results.Add([ordered]@{
            name               = $name
            config             = [string]$run.Cfg
            expectation        = [string]$run.Expect
            expected_invariant = if ($run.Expect -eq 'fail') { [string]$run.Invariant } else { $null }
            status             = $status
            reason             = $reason
            exit_code          = $exitCode
            states_generated   = $statesGenerated
            states_distinct    = $statesDistinct
            depth              = $depth
            violated_invariants = @($violated)
            duration_seconds   = [math]::Round($stopwatch.Elapsed.TotalSeconds, 2)
            coverage           = $coverage
            log                = "\.tools/tmp/tlc-logs/$name.log"
        })
}

$finished = Get-Date
$jarHash = ''
try { $jarHash = (Get-FileHash -LiteralPath $JarPath -Algorithm SHA256).Hash.ToLowerInvariant() } catch { }
$commit = 'UNBORN'
try {
    $resolved = & git -C $RepoRoot rev-parse HEAD 2>$null
    if ($LASTEXITCODE -eq 0 -and $resolved) { $commit = ([string]$resolved).Trim() }
}
catch { }

$summary = [ordered]@{
    schema_version      = 1
    generated_at        = $finished.ToUniversalTime().ToString('o')
    commit_sha          = $commit
    java                = $javaVersionLine
    java_source         = $javaSource
    tla2tools_sha256    = $jarHash
    model               = 'formal/Axiom.tla'
    overall             = if ($overallPass) { 'PASS' } else { 'FAIL' }
    duration_seconds    = [math]::Round(($finished - $started).TotalSeconds, 2)
    runs                = $results
    notes               = @(
        'TLC is a finite-state model checker: these results are bounded evidence about the abstract design, not a proof of the Rust implementation.',
        'Correct configurations exhaustively explore the bounded state space reachable under the model constants (Config/Mode chosen in each cfg).',
        'Mutant configurations intentionally remove one enforcement check; each must produce the corresponding invariant counterexample, otherwise the invariant would be vacuous.',
        'Non-vacuity: the required actions must have non-zero transition coverage in the correct configurations.'
    )
}
[System.IO.File]::WriteAllText($SummaryJson, ($summary | ConvertTo-Json -Depth 10), (New-Object System.Text.UTF8Encoding($false)))

# Markdown summary.
$md = New-Object System.Text.StringBuilder
[void]$md.AppendLine('# AXIOM TLA+ model-checking results')
[void]$md.AppendLine('')
[void]$md.AppendLine("Generated: $($summary.generated_at)  ")
[void]$md.AppendLine("Commit: ``$($summary.commit_sha)``  ")
[void]$md.AppendLine("Java: $javaVersionLine ($javaSource)  ")
[void]$md.AppendLine("tla2tools.jar SHA-256: ``$jarHash``  ")
[void]$md.AppendLine("Overall: **$($summary.overall)**  ")
[void]$md.AppendLine('')
[void]$md.AppendLine('| Run | Expectation | Result | States generated | Distinct | Depth | Time (s) |')
[void]$md.AppendLine('|---|---|---|---|---|---|---|')
foreach ($r in $results) {
    [void]$md.AppendLine("| $($r.name) | $($r.expectation) | **$($r.status)** | $($r.states_generated) | $($r.states_distinct) | $($r.depth) | $($r.duration_seconds) |")
}
[void]$md.AppendLine('')
[void]$md.AppendLine('## Non-vacuity coverage (correct configurations)')
[void]$md.AppendLine('')
foreach ($r in $results) {
    if ($r.expectation -ne 'pass') { continue }
    [void]$md.AppendLine("### $($r.name)")
    [void]$md.AppendLine('')
    [void]$md.AppendLine('| Action | Transitions |')
    [void]$md.AppendLine('|---|---|')
    foreach ($action in $requiredCoverage) {
        $t = if ($r.coverage.Contains($action)) { $r.coverage[$action].transitions } else { 0 }
        [void]$md.AppendLine("| $action | $t |")
    }
    [void]$md.AppendLine('')
}
[void]$md.AppendLine('## Scope and limitations')
[void]$md.AppendLine('')
foreach ($note in $summary.notes) { [void]$md.AppendLine("- $note") }
[System.IO.File]::WriteAllText($SummaryMd, $md.ToString(), (New-Object System.Text.UTF8Encoding($false)))

Write-Host ''
if ($overallPass) {
    Write-Host 'TLA+ MODEL CHECKING PASSED' -ForegroundColor Green
}
else {
    Write-Host 'TLA+ MODEL CHECKING FAILED' -ForegroundColor Red
}
Write-Host "Summary: $SummaryJson"
Write-Host "Summary: $SummaryMd"
if ($overallPass) { exit 0 } else { exit 1 }
