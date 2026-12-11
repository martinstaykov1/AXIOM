#Requires -Version 5.1
<#
.SYNOPSIS
    Run the AXIOM TLC smoke test with the repository-local toolchain.

.DESCRIPTION
    Model-checks formal/smoke/Smoke.tla with TLC from .tools/tla2tools.jar and
    writes the full TLC output to formal/smoke/last_run.txt.

    Java is taken from the bundled JDK under .tools/ (installed by
    scripts/setup_formal.ps1).  If and only if .tools/ does not exist at all, the
    script falls back to a system `java` and says so.  It never downloads
    anything.

    Exits 0 only when TLC exits 0 and its output contains
    "Model checking completed" and "No error has been found".

.NOTES
    Windows PowerShell 5.1 and PowerShell 7 are both supported; the script
    deliberately avoids PowerShell-7-only syntax.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not ([System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT)) {
    throw 'formal/smoke/run_smoke.ps1 runs on Windows. Use formal/smoke/run_smoke.sh on Linux/macOS/WSL.'
}

$SmokeDir = $PSScriptRoot
$RepoRoot = Split-Path -Parent (Split-Path -Parent $SmokeDir)
$ToolsDir = Join-Path $RepoRoot '.tools'
$JarPath = Join-Path $ToolsDir 'tla2tools.jar'
$TmpDir = Join-Path $ToolsDir 'tmp'
$MetaDir = Join-Path $TmpDir 'tlc-smoke'
$LogPath = Join-Path $SmokeDir 'last_run.txt'
$ConfigName = 'Smoke.cfg'
$ModuleName = 'Smoke.tla'

# --- Locate Java ------------------------------------------------------------
$javaPath = $null
$javaSource = $null
if (Test-Path -LiteralPath $ToolsDir) {
    $candidates = @(Get-ChildItem -Path (Join-Path $ToolsDir 'jdk-*\bin\java.exe') -ErrorAction SilentlyContinue)
    if ($candidates.Count -gt 0) {
        $javaPath = ($candidates | Sort-Object -Property FullName | Select-Object -Last 1).FullName
        $javaSource = 'bundled .tools JDK (installed by scripts/setup_formal.ps1)'
    }
} else {
    $systemJava = Get-Command java.exe -ErrorAction SilentlyContinue
    if ($null -ne $systemJava) {
        $javaPath = $systemJava.Source
        $javaSource = 'system Java fallback (no .tools/ directory found)'
    }
}
if (-not $javaPath) {
    throw "No Java runtime found. .tools/ exists but contains no bundled JDK. Run: pwsh -File scripts/setup_formal.ps1"
}
if (-not (Test-Path -LiteralPath $JarPath)) {
    throw "tla2tools.jar not found at $JarPath. Run: pwsh -File scripts/setup_formal.ps1"
}

# Windows PowerShell 5.1 turns stderr output from native commands into
# terminating NativeCommandError records while $ErrorActionPreference is
# 'Stop' (and `java -version` writes to stderr), so relax it locally.
$previousPreference = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
try {
    $javaVersionLine = [string](& $javaPath -version 2>&1 | Select-Object -First 1)
} finally {
    $ErrorActionPreference = $previousPreference
}

Write-Host 'AXIOM TLC smoke test (formal/smoke)'
Write-Host "  java:      $javaPath"
Write-Host "             $javaVersionLine"
Write-Host "             source: $javaSource"
Write-Host "  tla2tools: $JarPath"
Write-Host "  spec:      $(Join-Path $SmokeDir $ModuleName)"
Write-Host "  scratch:   $TmpDir (git-ignored; keeps TLC metadata out of formal/smoke)"
Write-Host ''

# --- Scratch directories ----------------------------------------------------
# TLC extracts the TLA+ standard modules into java.io.tmpdir and writes its
# state-queue / fingerprint metadata into -metadir.  Both are redirected into
# the git-ignored .tools/tmp tree: this keeps runtime files inside the repo and
# also works on hosts where writes to the system %TEMP% are denied for spawned
# processes (observed on the verification host).
$toolsPrefix = [System.IO.Path]::GetFullPath($ToolsDir).TrimEnd([System.IO.Path]::DirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
$metaFull = [System.IO.Path]::GetFullPath($MetaDir)
if (-not $metaFull.StartsWith($toolsPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing to use a scratch meta directory outside .tools: $metaFull"
}
if (-not (Test-Path -LiteralPath $TmpDir)) {
    New-Item -ItemType Directory -Path $TmpDir | Out-Null
}
if (Test-Path -LiteralPath $MetaDir) {
    Remove-Item -LiteralPath $MetaDir -Recurse -Force
}
New-Item -ItemType Directory -Path $MetaDir | Out-Null

# --- Run TLC ----------------------------------------------------------------
$stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
$logLines = New-Object 'System.Collections.Generic.List[string]'
$exitCode = $null
Push-Location -LiteralPath $SmokeDir
$outerPreference = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
try {
    # -XX:+UseParallelGC is TLC's recommended JVM garbage collector.
    # A fixed -seed makes the startup banner reproducible; this smoke spec does
    # not use randomized values, so model-checking results are unaffected.
    & $javaPath -XX:+UseParallelGC "-Djava.io.tmpdir=$TmpDir" -cp $JarPath tlc2.TLC -workers 1 -seed 12345 -metadir $MetaDir -config $ConfigName $ModuleName 2>&1 |
        ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) {
                $line = $_.Exception.Message
            } else {
                $line = [string]$_
            }
            $logLines.Add($line)
            Write-Host $line
        }
    $exitCode = $LASTEXITCODE
} finally {
    $ErrorActionPreference = $outerPreference
    $stopwatch.Stop()
    Pop-Location
}

$logText = ($logLines -join [System.Environment]::NewLine) + [System.Environment]::NewLine
[System.IO.File]::WriteAllText($LogPath, $logText, (New-Object System.Text.UTF8Encoding($false)))
Write-Host ''
Write-Host "TLC output written to $LogPath"

# --- Verdict ----------------------------------------------------------------
$tlcVersionLine = [string]($logLines | Where-Object { $_ -match '^TLC2 Version' } | Select-Object -First 1)
$statesLine = [string]($logLines | Where-Object { $_ -match '[0-9]+ states generated, [0-9]+ distinct states found' } | Select-Object -First 1)
$tlcTimeLine = [string]($logLines | Where-Object { $_ -match 'Finished in' } | Select-Object -First 1)
$noError = $logText -match 'No error has been found'
$completed = $logText -match 'Model checking completed'

Write-Host ''
if ($exitCode -eq 0 -and $noError -and $completed) {
    Write-Host 'SMOKE TEST PASSED' -ForegroundColor Green
    if ($tlcVersionLine) { Write-Host "  $tlcVersionLine" }
    if ($statesLine) { Write-Host "  $($statesLine.Trim())" }
    if ($tlcTimeLine) { Write-Host "  $($tlcTimeLine.Trim())" }
    Write-Host "  wall time: $([math]::Round($stopwatch.Elapsed.TotalSeconds, 2)) s"
    exit 0
}

Write-Host "SMOKE TEST FAILED (TLC exit code: $exitCode)" -ForegroundColor Red
Write-Host "  expected 'Model checking completed' and 'No error has been found' in $LogPath"
if ($tlcVersionLine) { Write-Host "  $tlcVersionLine" }
if ($statesLine) { Write-Host "  $($statesLine.Trim())" }
exit 1
