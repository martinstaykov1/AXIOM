# ---------------------------------------------------------------------------
# AXIOM real local Qwen3-4B-GGUF validation harness (Windows PowerShell 5.1).
#
# Downloads (when missing) the pinned official artifacts:
#   * Qwen/Qwen3-4B-GGUF Qwen3-4B-Q4_K_M.gguf at revision
#     bc640142c66e1fdd12af0bd68f40445458f3869b (SHA256
#     7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5)
#   * ggml-org/llama.cpp release b13171 asset llama-b13171-bin-win-cpu-x64.zip
#     (SHA256 5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef)
# then starts a real CPU llama-server on loopback, runs the real AXIOM gateway
# with kind = "llama_local" routes (STRICT, then ASSISTANT + real Granite
# Guardian when available) and writes reports/local_qwen.json + .md.
#
# This is a small-sample CPU spot check, not a benchmark or security
# evaluation. Every number in the reports comes from captured output.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1
#   ... -SkipDownload -SkipGuard -StrictTrials 2 -AssistantTrials 1
#
# Exit codes: 0 = COMPLETE, 2 = PARTIAL (integration failed; see report),
#             3 = BLOCKED (missing binary/python/model/llama-server start).
# ---------------------------------------------------------------------------
param(
    [int]$Port = 18080,
    [int]$Context = 2048,
    [int]$Threads = 8,
    [int]$StrictTrials = 5,
    [int]$AssistantTrials = 3,
    [switch]$SkipDownload,
    [switch]$SkipGuard,
    [string]$Label = 'windows'
)

$ErrorActionPreference = 'Continue'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Base = Join-Path $RepoRoot 'benchmarks\local_qwen'
$Evidence = Join-Path $Base 'evidence'
$Cache = Join-Path $Base '.cache'
$Tmp = Join-Path $Base '.tmp'
$Exe = Join-Path $RepoRoot 'target\release\axiom.exe'
$ModelRevision = 'bc640142c66e1fdd12af0bd68f40445458f3869b'
$ModelFile = 'Qwen3-4B-Q4_K_M.gguf'
$ModelSha256 = '7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5'
$LlamaTag = 'b13171'
$LlamaAsset = 'llama-b13171-bin-win-cpu-x64.zip'
$LlamaAssetSha256 = '5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef'
$LlamaDir = Join-Path $Cache ('llama.cpp-' + $LlamaTag)
$LlamaZip = Join-Path $LlamaDir $LlamaAsset
$LlamaExtract = Join-Path $LlamaDir 'extracted'
$LlamaServer = Join-Path $LlamaExtract 'llama-server.exe'
$ModelPath = Join-Path $Cache ('models--Qwen--Qwen3-4B-GGUF\snapshots\' + $ModelRevision + '\' + $ModelFile)
$ServerOut = Join-Path $Evidence 'llama-server.out.log'
$ServerErr = Join-Path $Evidence 'llama-server.err.log'
$StartupJson = Join-Path $Evidence 'harness_startup.json'
$DriverConsole = Join-Path $Evidence 'driver_console.log'

function Write-Step([string]$Text) {
    Write-Host ('[' + (Get-Date -Format 'HH:mm:ss') + '] ' + $Text)
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Temp redirect for host execution-sandbox compatibility (see AGENTS.md).
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
$env:TMP = $Tmp
$env:TEMP = $Tmp
$env:TMPDIR = $Tmp
$env:HF_HUB_DISABLE_SYMLINKS_WARNING = '1'

$Python = Get-Command python -ErrorAction SilentlyContinue
if (-not $Python) {
    Write-Host 'BLOCKED: python interpreter unavailable'
    exit 3
}
if (-not (Test-Path $Exe)) {
    Write-Host ('BLOCKED: release binary not built at ' + $Exe)
    exit 3
}
New-Item -ItemType Directory -Force -Path $Evidence | Out-Null
New-Item -ItemType Directory -Force -Path $Cache | Out-Null

# ---- 1. artifacts: download when missing, verify pins ----------------------
$NeedModel = -not (Test-Path $ModelPath)
$NeedLlamaZip = -not ((Test-Path $LlamaZip) -and ((Get-Item $LlamaZip).Length -eq 25741203))
if ($NeedModel -or $NeedLlamaZip) {
    if ($SkipDownload) {
        Write-Host 'BLOCKED: pinned artifacts are missing and -SkipDownload was set'
        Write-Host ('  model present: ' + (Test-Path $ModelPath) + ' ; llama zip present: ' + (Test-Path $LlamaZip))
        exit 3
    }
    if ($NeedModel) {
        Write-Step 'downloading pinned Qwen3-4B-GGUF Q4_K_M (about 2.5 GB) ...'
        & $Python.Source (Join-Path $Evidence 'download_model.py') 2>&1 | Tee-Object -FilePath (Join-Path $Evidence 'download_model_console.log')
        if (-not (Test-Path $ModelPath)) {
            Write-Host 'BLOCKED: model download did not produce the pinned file'
            Write-Host ('  expected: ' + $ModelPath)
            exit 3
        }
    }
    if ($NeedLlamaZip) {
        Write-Step 'downloading pinned llama.cpp Windows CPU release asset ...'
        & $Python.Source (Join-Path $Evidence 'download_llama.py') 2>&1 | Tee-Object -FilePath (Join-Path $Evidence 'download_llama_console.log')
    }
}
if (-not (Test-Path $ModelPath)) {
    Write-Host ('BLOCKED: model file missing at ' + $ModelPath)
    exit 3
}
if (-not (Test-Path $LlamaZip)) {
    Write-Host ('BLOCKED: llama.cpp release archive missing at ' + $LlamaZip)
    exit 3
}

Write-Step 'verifying pinned SHA256 values ...'
$ModelActualSha = Get-FileSha256 $ModelPath
$LlamaZipActualSha = Get-FileSha256 $LlamaZip
$ModelSize = (Get-Item $ModelPath).Length
$ModelPinOk = ($ModelActualSha -eq $ModelSha256) -and ($ModelSize -eq 2497280256)
$LlamaPinOk = ($LlamaZipActualSha -eq $LlamaAssetSha256)
Write-Host ('  model  sha256=' + $ModelActualSha + ' size=' + $ModelSize + ' pin_ok=' + $ModelPinOk)
Write-Host ('  llama  sha256=' + $LlamaZipActualSha + ' pin_ok=' + $LlamaPinOk)
if (-not $ModelPinOk) {
    Write-Host 'BLOCKED: model SHA256/size does not match the pinned HF LFS object'
    exit 3
}
if (-not $LlamaPinOk) {
    Write-Host 'BLOCKED: llama.cpp archive SHA256 does not match the pinned release asset'
    exit 3
}

# ---- 2. extract + verify llama-server -------------------------------------
if (-not (Test-Path $LlamaServer)) {
    Write-Step 'extracting llama.cpp release archive ...'
    if (Test-Path $LlamaExtract) {
        Remove-Item -Recurse -Force $LlamaExtract
    }
    Expand-Archive -Path $LlamaZip -DestinationPath $LlamaExtract -Force
}
if (-not (Test-Path $LlamaServer)) {
    Write-Host ('BLOCKED: llama-server.exe missing after extraction at ' + $LlamaServer)
    exit 3
}
$LlamaVersion = (& $LlamaServer --version 2>&1 | Out-String).Trim()
Write-Host ('  llama-server: ' + ($LlamaVersion -split "`n")[0])
$AxiomVersion = (& $Exe --version 2>&1 | Out-String).Trim()
$AxiomSha = Get-FileSha256 $Exe
Write-Host ('  axiom: ' + $AxiomVersion + ' sha256=' + $AxiomSha)

# ---- 3. start real llama-server on loopback (fixed, verified-free port) ---
$PortBusy = $true
try {
    $Listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $Port)
    $Listener.Start()
    $Listener.Stop()
    $PortBusy = $false
} catch {
    $PortBusy = $true
}
if ($PortBusy) {
    Write-Host ('BLOCKED: loopback port ' + $Port + ' is already in use; pass -Port <free port>')
    exit 3
}
$LlamaUrl = 'http://127.0.0.1:' + $Port
$ServerArgs = @(
    '-m', $ModelPath,
    '-c', [string]$Context,
    '-t', [string]$Threads,
    '--no-webui',
    '--host', '127.0.0.1',
    '--port', [string]$Port
)
$ServerCommandText = ('' + $LlamaServer + ' ' + ($ServerArgs -join ' '))
if (Test-Path $ServerOut) { Remove-Item -Force $ServerOut }
if (Test-Path $ServerErr) { Remove-Item -Force $ServerErr }
Write-Step ('starting llama-server: ' + $ServerCommandText)
$ServerProcess = $null
$ServerReady = $false
$LoadSeconds = $null
$HealthBody = ''
try {
    $Stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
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
    $Stopwatch.Stop()
    $LoadSeconds = [math]::Round($Stopwatch.Elapsed.TotalSeconds, 2)
    if (-not $ServerReady) {
        Write-Host 'BLOCKED: llama-server did not become healthy within 180 s'
        if (Test-Path $ServerErr) { Get-Content $ServerErr -Tail 40 | Write-Host }
        exit 3
    }
    Write-Host ('  llama-server ready in ' + $LoadSeconds + ' s; /health=' + $HealthBody)

    # ---- 4. drive real AXIOM gateway + measurements (python driver) -------
    $DriverArgs = @(
        (Join-Path $Base 'driver.py'),
        '--llama-url', $LlamaUrl,
        '--load-seconds', [string]$LoadSeconds,
        '--strict-trials', [string]$StrictTrials,
        '--assistant-trials', [string]$AssistantTrials,
        '--label', $Label
    )
    if ($SkipGuard) { $DriverArgs += '--skip-guard' }
    Write-Step 'running measurement driver (real axiom serve gateways + llama.cpp) ...'
    $DriverStarted = Get-Date
    & $Python.Source @DriverArgs 2>&1 | Tee-Object -FilePath $DriverConsole
    $DriverExit = $LASTEXITCODE
    $DriverSeconds = [math]::Round(((Get-Date) - $DriverStarted).TotalSeconds, 2)
    Write-Host ('  driver exit=' + $DriverExit + ' elapsed=' + $DriverSeconds + ' s')

    $Startup = [ordered]@{
        generated_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        label = $Label
        repo_root = $RepoRoot
        axiom = @{ path = $Exe; version = $AxiomVersion; sha256 = $AxiomSha }
        model = @{
            repo_id = 'Qwen/Qwen3-4B-GGUF'
            revision = $ModelRevision
            file = $ModelFile
            path = $ModelPath
            size_bytes = $ModelSize
            sha256 = $ModelActualSha
            pinned_hf_lfs_sha256 = $ModelSha256
            pin_ok = $ModelPinOk
        }
        llama_cpp = @{
            release_tag = $LlamaTag
            asset = $LlamaAsset
            asset_url = ('https://github.com/ggml-org/llama.cpp/releases/download/' + $LlamaTag + '/' + $LlamaAsset)
            asset_sha256 = $LlamaZipActualSha
            pinned_asset_sha256 = $LlamaAssetSha256
            pin_ok = $LlamaPinOk
            server_exe = $LlamaServer
            server_version = $LlamaVersion
            server_exe_sha256 = (Get-FileSha256 $LlamaServer)
        }
        llama_server = @{
            command = $ServerCommandText
            url = $LlamaUrl
            pid = $ServerProcess.Id
            context = $Context
            threads = $Threads
            load_seconds = $LoadSeconds
            health = $HealthBody
        }
        driver = @{ exit_code = $DriverExit; elapsed_seconds = $DriverSeconds; console_log = $DriverConsole }
        environment = @{
            powershell = $PSVersionTable.PSVersion.ToString()
            python = (& $Python.Source --version 2>&1 | Out-String).Trim()
            computer = $env:COMPUTERNAME
            processor = $env:PROCESSOR_IDENTIFIER
        }
        commands = @(
            ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1 -Port ' + $Port + ' -StrictTrials ' + $StrictTrials + ' -AssistantTrials ' + $AssistantTrials),
            $ServerCommandText,
            ('python benchmarks/local_qwen/driver.py --llama-url ' + $LlamaUrl + ' --load-seconds ' + $LoadSeconds + ' --strict-trials ' + $StrictTrials + ' --assistant-trials ' + $AssistantTrials + ' --label ' + $Label)
        )
    }
    ($Startup | ConvertTo-Json -Depth 8) | Out-File -FilePath $StartupJson -Encoding ascii
    Write-Host ('  startup evidence: ' + $StartupJson)

    if ($DriverExit -eq 0) {
        Write-Host 'RESULT: COMPLETE'
        $ExitCode = 0
    } else {
        Write-Host 'RESULT: PARTIAL (see reports/local_qwen.json unverified section)'
        $ExitCode = 2
    }
} finally {
    if ($null -ne $ServerProcess) {
        try {
            $ServerProcess.Refresh()
            if (-not $ServerProcess.HasExited) {
                Write-Step ('stopping llama-server pid=' + $ServerProcess.Id)
                Stop-Process -Id $ServerProcess.Id -Force -ErrorAction SilentlyContinue
                $ServerProcess.WaitForExit(10000) | Out-Null
            }
        } catch {
            Write-Host ('cleanup warning: ' + $_.Exception.Message)
        }
    }
    Start-Sleep -Milliseconds 500
    $Remaining = Get-Process -Id $ServerProcess.Id -ErrorAction SilentlyContinue
    if ($null -ne $Remaining) {
        Write-Host ('WARNING: llama-server process ' + $ServerProcess.Id + ' still present after cleanup')
    } else {
        Write-Step 'llama-server terminated; no llama-server process remains from this run'
    }
    # Fail-safe: terminate any AXIOM gateway this run leaked (identified by the
    # run-scoped config path), never other agents' or operator processes.
    $LeftoverGateways = Get-CimInstance Win32_Process -Filter "Name='axiom.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -like ('*' + $Base + '*') }
    if ($null -ne $LeftoverGateways) {
        foreach ($Gateway in $LeftoverGateways) {
            Write-Host ('cleanup: terminating leaked axiom gateway pid=' + $Gateway.ProcessId)
            Stop-Process -Id $Gateway.ProcessId -Force -ErrorAction SilentlyContinue
        }
    } else {
        Write-Step 'no leaked axiom gateway process from this run'
    }
}
exit $ExitCode
