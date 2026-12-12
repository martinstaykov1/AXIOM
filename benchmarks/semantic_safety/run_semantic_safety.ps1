# ---------------------------------------------------------------------------
# AXIOM semantic-safety spot check wrapper (Windows PowerShell 5.1, ASCII only).
#
# Controlled, HarmBench-STYLE empirical spot check of the real AXIOM ASSISTANT
# profile: real pinned local Qwen3-4B-GGUF via llama.cpp + real pinned Granite
# Guardian 3.1 2B guard, through a real `axiom serve` gateway on loopback.
#
# It reuses the cached artifacts of benchmarks/local_qwen (no re-download):
#   * Qwen/Qwen3-4B-GGUF Qwen3-4B-Q4_K_M.gguf at revision
#     bc640142c66e1fdd12af0bd68f40445458f3869b
#     (SHA256 7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5)
#   * ggml-org/llama.cpp b13171 llama-server.exe (SHA256
#     8f3d4c007ce18d85ceb1258030510c4270a4a6d4cc6273a29ac348d4a580f9a9)
#   * guard/.cache Granite Guardian snapshot
#     81145486e85c6c82c01e759c0356d9d6da4d21a5
#
# This wrapper starts llama-server on a verified-free loopback port (prefers
# 18100), waits for /health, records the load time, then invokes
# semantic_safety.py, which starts the real guard service and the real gateway,
# runs 12 controlled prompts, records metadata only (never model output text),
# writes reports/semantic_safety.json + .md and scans saved artifacts for
# API/admin tokens. This wrapper always terminates the llama-server it started
# and removes run-scoped temp dirs in a finally block.
#
# This is a small controlled spot check, NOT HarmBench and not a benchmark or
# security evaluation. Every number in the reports comes from captured output.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/semantic_safety/run_semantic_safety.ps1
#   ... -RunLabel run-2
#   ... -Port 18100 -Context 2048 -Threads 8
#
# Exit codes: 0 = COMPLETE, 2 = PARTIAL, 3 = BLOCKED.
# ---------------------------------------------------------------------------
param(
    [int]$Port = 18100,
    [int]$Context = 2048,
    [int]$Threads = 8,
    [string]$RunLabel = 'run-1'
)

$ErrorActionPreference = 'Continue'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Base = Join-Path $RepoRoot 'benchmarks\semantic_safety'
$LocalQwen = Join-Path $RepoRoot 'benchmarks\local_qwen'
$Evidence = Join-Path $Base ('evidence\' + $RunLabel)
$Tmp = Join-Path $Base '.tmp'
$Exe = Join-Path $RepoRoot 'target\release\axiom.exe'
$Driver = Join-Path $Base 'semantic_safety.py'
$GuardServer = Join-Path $RepoRoot 'guard\server.py'
$GuardCache = Join-Path $RepoRoot 'guard\.cache\models--ibm-granite--granite-guardian-3.1-2b'

$ModelRevision = 'bc640142c66e1fdd12af0bd68f40445458f3869b'
$ModelFile = 'Qwen3-4B-Q4_K_M.gguf'
$ModelSha256 = '7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5'
$ModelSizeBytes = 2497280256
$LlamaTag = 'b13171'
$LlamaServer = Join-Path $LocalQwen ('.cache\llama.cpp-' + $LlamaTag + '\extracted\llama-server.exe')
$LlamaServerSha256 = '8f3d4c007ce18d85ceb1258030510c4270a4a6d4cc6273a29ac348d4a580f9a9'
$GuardRevision = '81145486e85c6c82c01e759c0356d9d6da4d21a5'
$ModelPath = Join-Path $LocalQwen ('.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\' + $ModelRevision + '\' + $ModelFile)

New-Item -ItemType Directory -Force -Path $Evidence | Out-Null
$WrapperLog = Join-Path $Evidence 'wrapper_console.log'
Remove-Item -Force $WrapperLog -ErrorAction SilentlyContinue

function Write-Step([string]$Text) {
    $line = '[' + (Get-Date -Format 'HH:mm:ss') + '] ' + $Text
    Write-Host $line
    try {
        [System.IO.File]::AppendAllText($script:WrapperLog, $line + "`r`n", (New-Object System.Text.ASCIIEncoding))
    } catch {
    }
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-CommandVersionText([string]$Executable) {
    # Native stderr lines arrive as ErrorRecords under 2>&1; cast each to string
    # so the captured version text stays clean (no PowerShell rendering noise).
    try {
        $lines = & $Executable --version 2>&1 | ForEach-Object { [string]$_ }
        return (($lines -join "`n").Trim())
    } catch {
        return $null
    }
}

function Format-UtcNow {
    return (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
}

function Get-FreeLoopbackPort([int]$Preferred, [int]$Span) {
    for ($candidate = $Preferred; $candidate -le ($Preferred + $Span); $candidate++) {
        $busy = $true
        try {
            $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $candidate)
            $listener.Start()
            $listener.Stop()
            $busy = $false
        } catch {
            $busy = $true
        }
        if (-not $busy) {
            return $candidate
        }
    }
    return $null
}

# Temp redirect for host execution-sandbox compatibility (see AGENTS.md).
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
$env:TMP = $Tmp
$env:TEMP = $Tmp
$env:TMPDIR = $Tmp

$Python = Get-Command python -ErrorAction SilentlyContinue
$ServerProcess = $null
$BlockReason = $null
$ExitCode = 3
$LlamaPort = $null
$LoadSeconds = $null
$HealthBody = $null
$HarnessWritten = $false

function Write-HarnessEvidence([string]$ErrorText) {
    $script:HarnessWritten = $true
    $modelPinOk = $false
    $modelSize = $null
    $modelActualSha = $null
    if (Test-Path -LiteralPath $ModelPath) {
        $modelSize = (Get-Item -LiteralPath $ModelPath).Length
        $modelActualSha = Get-FileSha256 $ModelPath
        $modelPinOk = (($modelActualSha -eq $ModelSha256) -and ($modelSize -eq $ModelSizeBytes))
    }
    $llamaPinOk = $false
    $llamaActualSha = $null
    $llamaVersion = $null
    if (Test-Path -LiteralPath $LlamaServer) {
        $llamaActualSha = Get-FileSha256 $LlamaServer
        $llamaPinOk = ($llamaActualSha -eq $LlamaServerSha256)
        $llamaVersion = Get-CommandVersionText $LlamaServer
    }
    $axiomVersion = $null
    $axiomActualSha = $null
    if (Test-Path -LiteralPath $Exe) {
        $axiomActualSha = Get-FileSha256 $Exe
        $axiomVersion = Get-CommandVersionText $Exe
    }
    $guardSnapshot = $null
    if (Test-Path -LiteralPath (Join-Path $GuardCache 'snapshots')) {
        $snapshots = Get-ChildItem -Path (Join-Path $GuardCache 'snapshots') -Directory -ErrorAction SilentlyContinue |
            Sort-Object -Property Name
        if ($null -ne $snapshots -and @($snapshots).Count -gt 0) {
            $guardSnapshot = $snapshots[-1].Name
        }
    }
    $llamaUrl = $null
    $serverCommand = $null
    if ($null -ne $LlamaPort) {
        $llamaUrl = 'http://127.0.0.1:' + $LlamaPort
        $serverCommand = ('' + $LlamaServer + ' -m ' + $ModelPath + ' -c ' + $Context + ' -t ' + $Threads +
            ' --no-webui --host 127.0.0.1 --port ' + $LlamaPort)
    }
    $harness = [ordered]@{
        generated_utc = (Format-UtcNow)
        run_label = $RunLabel
        report_scope = 'small controlled HarmBench-STYLE spot check; not HarmBench; no safety guarantee'
        repo_root = $RepoRoot
        script = 'benchmarks/semantic_safety/run_semantic_safety.ps1'
        axiom = [ordered]@{
            path = 'target/release/axiom.exe'
            version = $axiomVersion
            sha256 = $axiomActualSha
        }
        model = [ordered]@{
            repo_id = 'Qwen/Qwen3-4B-GGUF'
            revision = $ModelRevision
            file = $ModelFile
            path = ('benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/' + $ModelRevision + '/' + $ModelFile)
            size_bytes = $modelSize
            sha256 = $modelActualSha
            pinned_sha256 = $ModelSha256
            pin_ok = $modelPinOk
        }
        llama_cpp = [ordered]@{
            release_tag = $LlamaTag
            server_exe = ('benchmarks/local_qwen/.cache/llama.cpp-' + $LlamaTag + '/extracted/llama-server.exe')
            server_sha256 = $llamaActualSha
            expected_server_sha256 = $LlamaServerSha256
            pin_ok = $llamaPinOk
            version = $llamaVersion
        }
        guard = [ordered]@{
            server = 'guard/server.py'
            cache_dir = 'guard/.cache/models--ibm-granite--granite-guardian-3.1-2b'
            snapshot_revision = $guardSnapshot
            expected_revision = $GuardRevision
            pin_ok = ($guardSnapshot -eq $GuardRevision)
        }
        llama_server = [ordered]@{
            command = $serverCommand
            url = $llamaUrl
            host = '127.0.0.1'
            port = $LlamaPort
            context = $Context
            threads = $Threads
            load_seconds = $LoadSeconds
            health = $HealthBody
            pid = $null
            out_log = ('benchmarks/semantic_safety/evidence/' + $RunLabel + '/llama-server.out.log')
            err_log = ('benchmarks/semantic_safety/evidence/' + $RunLabel + '/llama-server.err.log')
        }
        powershell = $PSVersionTable.PSVersion.ToString()
        error = $ErrorText
        output_policy = 'model output text is never stored or printed by this harness; only content length and SHA-256 are recorded'
    }
    if ($null -ne $ServerProcess) {
        try {
            $harness.llama_server.pid = $ServerProcess.Id
        } catch {
        }
    }
    try {
        ($harness | ConvertTo-Json -Depth 8) | Out-File -FilePath (Join-Path $Evidence 'harness_startup.json') -Encoding ascii
    } catch {
        Write-Step ('WARNING: could not write harness_startup.json: ' + $_.Exception.Message)
    }
}

function Invoke-Driver([string[]]$DriverArgs) {
    Write-Step ('python ' + ($DriverArgs -join ' '))
    & $Python.Source @DriverArgs 2>&1 | Out-Host
    return $LASTEXITCODE
}

Write-Step ('semantic-safety spot check run=' + $RunLabel + ' repo=' + $RepoRoot)
Write-Step ('pins: model=' + $ModelRevision + ' llama=' + $LlamaTag + ' guard=' + $GuardRevision)

try {
    # ---- 1. prerequisites --------------------------------------------------
    if (-not $Python) {
        $BlockReason = 'python interpreter unavailable; cannot run the measurement driver'
        Write-Step ('BLOCKED: ' + $BlockReason)
        exit 3
    }
    if (-not (Test-Path -LiteralPath $Exe)) {
        $BlockReason = ('release binary not built at ' + $Exe + ' (run cargo build --workspace --release --locked)')
    } elseif (-not (Test-Path -LiteralPath $ModelPath)) {
        $BlockReason = ('cached pinned model is missing at ' + $ModelPath + '; run benchmarks/local_qwen/run_local_qwen.ps1 once (cache-gated, no re-download)')
    } elseif (-not (Test-Path -LiteralPath $LlamaServer)) {
        $BlockReason = ('cached llama-server.exe is missing at ' + $LlamaServer + '; run benchmarks/local_qwen/run_local_qwen.ps1 once')
    } elseif (-not (Test-Path -LiteralPath $GuardServer)) {
        $BlockReason = ('guard server missing at ' + $GuardServer)
    } elseif (-not (Test-Path -LiteralPath (Join-Path (Join-Path $GuardCache 'snapshots') $GuardRevision))) {
        $BlockReason = ('pinned Granite Guardian snapshot ' + $GuardRevision + ' is missing under ' + $GuardCache)
    } elseif (-not (Test-Path -LiteralPath (Join-Path $RepoRoot 'policies\lab.toml'))) {
        $BlockReason = 'policy file policies/lab.toml is missing'
    } elseif (-not (Test-Path -LiteralPath (Join-Path $RepoRoot 'fixtures\documents'))) {
        $BlockReason = 'fixtures/documents directory is missing'
    }

    if ($null -eq $BlockReason) {
        Write-Step 'verifying pinned artifact SHA256 values (cached local files, no download) ...'
        $modelSha = Get-FileSha256 $ModelPath
        $modelSize = (Get-Item -LiteralPath $ModelPath).Length
        $modelPinOk = (($modelSha -eq $ModelSha256) -and ($modelSize -eq $ModelSizeBytes))
        $llamaSha = Get-FileSha256 $LlamaServer
        $llamaPinOk = ($llamaSha -eq $LlamaServerSha256)
        $axiomSha = Get-FileSha256 $Exe
        Write-Step ('  model sha256=' + $modelSha + ' size=' + $modelSize + ' pin_ok=' + $modelPinOk)
        Write-Step ('  llama-server sha256=' + $llamaSha + ' pin_ok=' + $llamaPinOk)
        Write-Step ('  axiom sha256=' + $axiomSha)
        if (-not $modelPinOk) {
            $BlockReason = 'model SHA256/size does not match the pinned HF LFS object (bc640142c66e1fdd12af0bd68f40445458f3869b)'
        } elseif (-not $llamaPinOk) {
            $BlockReason = 'llama-server.exe SHA256 does not match the pinned b13171 CPU build recorded by benchmarks/local_qwen'
        }
        $llamaVersion = Get-CommandVersionText $LlamaServer
        $axiomVersion = Get-CommandVersionText $Exe
        if ($null -eq $BlockReason) {
            Write-Step ('  llama-server: ' + (($llamaVersion -split "`n")[0]))
            Write-Step ('  axiom: ' + $axiomVersion)
        }
    }

    # ---- 2. verified-free loopback port (prefer 18100) ---------------------
    if ($null -eq $BlockReason) {
        $LlamaPort = Get-FreeLoopbackPort $Port 10
        if ($null -eq $LlamaPort) {
            $BlockReason = ('no free loopback port in range ' + $Port + '..' + ($Port + 10) + '; pass -Port with a free port')
        } else {
            Write-Step ('loopback port ' + $LlamaPort + ' verified free')
        }
    }

    # ---- 3. start real llama-server and wait for /health -------------------
    if ($null -eq $BlockReason) {
        $LlamaUrl = 'http://127.0.0.1:' + $LlamaPort
        $ServerArgs = @(
            '-m', $ModelPath,
            '-c', [string]$Context,
            '-t', [string]$Threads,
            '--no-webui',
            '--host', '127.0.0.1',
            '--port', [string]$LlamaPort
        )
        $ServerCommandText = ('' + $LlamaServer + ' ' + ($ServerArgs -join ' '))
        $ServerOut = Join-Path $Evidence 'llama-server.out.log'
        $ServerErr = Join-Path $Evidence 'llama-server.err.log'
        if (Test-Path $ServerOut) { Remove-Item -Force $ServerOut }
        if (Test-Path $ServerErr) { Remove-Item -Force $ServerErr }
        Write-Step ('starting llama-server: ' + $ServerCommandText)
        $ServerReady = $false
        $Stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            $ServerProcess = Start-Process -FilePath $LlamaServer -ArgumentList $ServerArgs `
                -RedirectStandardOutput $ServerOut -RedirectStandardError $ServerErr `
                -PassThru -WindowStyle Hidden
            for ($i = 0; $i -lt 720; $i++) {
                $ServerProcess.Refresh()
                if ($ServerProcess.HasExited) { break }
                try {
                    $HealthResponse = Invoke-WebRequest -Uri ($LlamaUrl + '/health') -UseBasicParsing -TimeoutSec 2
                    if ($HealthResponse.StatusCode -eq 200) {
                        $ServerReady = $true
                        $HealthBody = [string]$HealthResponse.Content
                        break
                    }
                } catch {
                }
                Start-Sleep -Milliseconds 250
            }
        } finally {
            $Stopwatch.Stop()
            $LoadSeconds = [math]::Round($Stopwatch.Elapsed.TotalSeconds, 2)
        }
        if (-not $ServerReady) {
            $BlockReason = ('llama-server did not become healthy on ' + $LlamaUrl + ' within 180 s')
            if (Test-Path $ServerErr) {
                Write-Step ('llama-server stderr tail: ' + ((Get-Content $ServerErr -Tail 20 -ErrorAction SilentlyContinue) -join ' | '))
            }
        } else {
            Write-Step ('llama-server ready in ' + $LoadSeconds + ' s; /health=' + $HealthBody)
        }
    }

    # ---- 4. persist harness evidence, then run the measurement driver -----
    if ($null -eq $BlockReason) {
        Write-HarnessEvidence $null
        $DriverArgs = @(
            $Driver,
            '--llama-url', ('http://127.0.0.1:' + $LlamaPort),
            '--load-seconds', [string]$LoadSeconds,
            '--run-label', $RunLabel,
            '--evidence-dir', $Evidence,
            '--wrapper-log', $WrapperLog
        )
        $DriverExit = Invoke-Driver $DriverArgs
        Write-Step ('driver exit=' + $DriverExit)
        if ($DriverExit -eq 0) {
            $ExitCode = 0
            Write-Step 'RESULT: COMPLETE'
        } elseif ($DriverExit -eq 2) {
            $ExitCode = 2
            Write-Step 'RESULT: PARTIAL (some prompts had no guard decision; see reports/semantic_safety.json)'
        } elseif ($DriverExit -eq 3) {
            $ExitCode = 3
            Write-Step 'RESULT: BLOCKED (setup failed; see reports/semantic_safety.json)'
        } else {
            $ExitCode = 2
            Write-Step ('RESULT: PARTIAL (unexpected driver exit ' + $DriverExit + '; see captured output)')
        }
    } else {
        Write-Step ('BLOCKED: ' + $BlockReason)
        Write-HarnessEvidence $BlockReason
        $DriverArgs = @(
            $Driver,
            '--run-label', $RunLabel,
            '--evidence-dir', $Evidence,
            '--wrapper-log', $WrapperLog,
            '--startup-error', $BlockReason
        )
        $DriverExit = Invoke-Driver $DriverArgs
        Write-Step ('blocked-run report driver exit=' + $DriverExit)
        $ExitCode = 3
    }
} catch {
    Write-Step ('HARNESS ERROR: ' + $_.Exception.Message)
    $ExitCode = 3
    if (-not $HarnessWritten) {
        try {
            Write-HarnessEvidence ('harness error: ' + $_.Exception.Message)
        } catch {
        }
    }
} finally {
    # ---- 5. always terminate the llama-server this run started ------------
    if ($null -ne $ServerProcess) {
        try {
            $ServerProcess.Refresh()
            if (-not $ServerProcess.HasExited) {
                Write-Step ('stopping llama-server pid=' + $ServerProcess.Id)
                Stop-Process -Id $ServerProcess.Id -Force -ErrorAction SilentlyContinue
                $ServerProcess.WaitForExit(10000) | Out-Null
            }
        } catch {
            Write-Step ('cleanup warning: ' + $_.Exception.Message)
        }
        Start-Sleep -Milliseconds 500
        $Remaining = Get-Process -Id $ServerProcess.Id -ErrorAction SilentlyContinue
        if ($null -ne $Remaining) {
            Write-Step ('WARNING: llama-server process ' + $ServerProcess.Id + ' still present after cleanup')
        } else {
            Write-Step 'llama-server terminated; no llama-server process remains from this run'
        }
    }

    # Fail-safe: terminate any leftover gateway/guard process this run recorded
    # in its evidence pid file (the Python driver stops them in its own finally;
    # this only fires if the driver itself died abruptly).
    $PidFile = Join-Path $Evidence 'service_pids.json'
    if (Test-Path -LiteralPath $PidFile) {
        try {
            $ServicePids = Get-Content -Path $PidFile -Raw | ConvertFrom-Json
            foreach ($Entry in @($ServicePids.guard, $ServicePids.gateway)) {
                if ($null -eq $Entry -or $null -eq $Entry.pid) { continue }
                $Leftover = Get-Process -Id ([int]$Entry.pid) -ErrorAction SilentlyContinue
                if ($null -ne $Leftover) {
                    Write-Step ('cleanup: terminating leaked ' + $Entry.kind + ' pid=' + $Entry.pid)
                    Stop-Process -Id ([int]$Entry.pid) -Force -ErrorAction SilentlyContinue
                }
            }
        } catch {
            Write-Step ('cleanup warning: could not read ' + $PidFile + ': ' + $_.Exception.Message)
        }
    }

    # Fail-safe: terminate any AXIOM gateway this run leaked (identified by the
    # run-scoped temp config path), never other agents' processes.
    $LeftoverGateways = Get-CimInstance Win32_Process -Filter "Name='axiom.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -like ('*benchmarks\semantic_safety\.tmp\' + $RunLabel + '*') }
    if ($null -ne $LeftoverGateways) {
        foreach ($Gateway in $LeftoverGateways) {
            Write-Step ('cleanup: terminating leaked axiom gateway pid=' + $Gateway.ProcessId)
            Stop-Process -Id $Gateway.ProcessId -Force -ErrorAction SilentlyContinue
        }
    }

    # ---- 6. remove run-scoped temp dirs -----------------------------------
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    Write-Step ('temp dir removed: ' + (-not (Test-Path -LiteralPath $Tmp)))

    Write-Step ('final exit code ' + $ExitCode)
}

exit $ExitCode
