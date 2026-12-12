# ---------------------------------------------------------------------------
# AXIOM GPU inference validation harness (Windows PowerShell 5.1, ASCII only).
#
# Runs the *official* llama.cpp CUDA build b13171 (Windows x64, CUDA 12.4) on
# this host's NVIDIA GeForce RTX 4070 SUPER 12 GB and drives it from:
#   (a) direct llama.cpp OpenAI-compatible HTTP (GPU baseline), and
#   (b) a real `axiom serve` gateway whose only model route is
#       kind = "llama_local" pointing back at the same GPU llama-server
#       (STRICT profile, 3 JSON-contract trials).
#
# Pinned artifacts (downloaded when missing, SHA256 + size verified):
#   * Qwen/Qwen3-4B-GGUF Qwen3-4B-Q4_K_M.gguf at revision
#     bc640142c66e1fdd12af0bd68f40445458f3869b (SHA256 7485fe6f...)
#   * ggml-org/llama.cpp release tag b13171 asset
#     llama-b13171-bin-win-cuda-12.4-x64.zip      (SHA256 eeb76673...)
#     cudart-llama-bin-win-cuda-12.4-x64.zip      (SHA256 8c79a9b2...)
# The model comes from the existing CPU-harness cache; the CUDA prebuilt and
# its cudart/cuBLAS DLL bundle are downloaded into
# benchmarks/local_qwen/.cache/llama.cpp-b13171-cuda/ (git-ignored cache).
#
# SCOPE / NON-CLAIMS:
#   * Windows-native GPU execution (WDDM). GPU isolation, containerization and
#     GPU device isolation are NOT exercised and NOT claimed.
#   * One host, one GPU, one model, one llama.cpp build, small n.
#   * Every reported number comes from captured command output in
#     benchmarks/gpu/evidence/ and reports/gpu.json + reports/gpu.md.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1
#   ... -SkipDownload -Port 18300 -DirectRounds 2 -StrictTrials 3
#
# Exit codes: 0 = COMPLETE (CUDA offload + direct + AXIOM GPU trials verified),
#             2 = PARTIAL (measurement ran but an integration check failed),
#             3 = BLOCKED (missing binary/python/model/artifact or no healthy
#                 CUDA llama-server).
# ---------------------------------------------------------------------------
param(
    [int]$Port = 18300,
    [int]$Context = 4096,
    [int]$Threads = 8,
    [int]$NGpuLayers = 99,
    [int]$DirectRounds = 2,
    [int]$StrictTrials = 3,
    [int]$MaxTokens = 32,
    [int]$LongMaxTokens = 128,
    [int]$StrictMaxTokens = 256,
    [switch]$SkipDownload,
    [string]$JsonOut = '',
    [string]$MdOut = '',
    [string]$Label = 'windows-gpu'
)

$ErrorActionPreference = 'Continue'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Base = Join-Path $RepoRoot 'benchmarks\gpu'
$Evidence = Join-Path $Base 'evidence'
$Tmp = Join-Path $Base '.tmp'
$Exe = Join-Path $RepoRoot 'target\release\axiom.exe'
$ModelRevision = 'bc640142c66e1fdd12af0bd68f40445458f3869b'
$ModelFile = 'Qwen3-4B-Q4_K_M.gguf'
$ModelSha256 = '7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5'
$ModelSizeBytes = 2497280256
$LlamaTag = 'b13171'
$LlamaAsset = 'llama-b13171-bin-win-cuda-12.4-x64.zip'
$LlamaAssetSize = 377856069
$LlamaAssetSha256 = 'eeb76673d161f9711eccc069628d922ed2e21447f9204908a8b51c48bf07207b'
$CudartAsset = 'cudart-llama-bin-win-cuda-12.4-x64.zip'
$CudartAssetSize = 391443627
$CudartAssetSha256 = '8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6'
$LlamaCache = Join-Path $RepoRoot 'benchmarks\local_qwen\.cache\llama.cpp-b13171-cuda'
$LlamaZip = Join-Path $LlamaCache $LlamaAsset
$CudartZip = Join-Path $LlamaCache $CudartAsset
$LlamaExtract = Join-Path $LlamaCache 'extracted'
$LlamaServer = Join-Path $LlamaExtract 'llama-server.exe'
$ModelPath = Join-Path $RepoRoot ('benchmarks\local_qwen\.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\' + $ModelRevision + '\' + $ModelFile)
$ServerOut = Join-Path $Evidence 'llama-server.out.log'
$ServerErr = Join-Path $Evidence 'llama-server.err.log'
$PreRunCsv = Join-Path $Evidence 'nvidia-smi-pre-run.csv'
$StartupJson = Join-Path $Evidence 'harness_startup.json'
$CompletionJson = Join-Path $Evidence 'harness_completion.json'
$DriverConsole = Join-Path $Evidence 'driver_console.log'

function Write-Step([string]$Text) {
    Write-Host ('[' + (Get-Date -Format 'HH:mm:ss') + '] ' + $Text)
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Test-LoopbackPortFree([int]$PortToTest) {
    $listener = $null
    try {
        $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $PortToTest)
        $listener.Start()
        return $true
    } catch {
        return $false
    } finally {
        if ($null -ne $listener) {
            try { $listener.Stop() } catch { }
        }
    }
}

function Get-CurlPath {
    $curl = Get-Command curl.exe -ErrorAction SilentlyContinue
    if ($null -ne $curl) { return $curl.Source }
    return $null
}

function Invoke-PinnedDownload([string]$Url, [string]$Destination, [int64]$ExpectedSize) {
    $partial = $Destination + '.part'
    if (Test-Path $partial) { Remove-Item -Force $partial }
    $curl = Get-CurlPath
    if ($null -ne $curl) {
        & $curl '-sS' '-L' '--fail' '--retry' '3' '--retry-delay' '2' '-o' $partial $Url
        if ($LASTEXITCODE -ne 0) {
            if (Test-Path $partial) { Remove-Item -Force $partial }
            throw ('curl download failed with exit ' + $LASTEXITCODE + ': ' + $Url)
        }
    } else {
        Write-Step 'curl.exe not found; falling back to Invoke-WebRequest'
        $previousProgress = $ProgressPreference
        $ProgressPreference = 'SilentlyContinue'
        try {
            Invoke-WebRequest -Uri $Url -OutFile $partial -UseBasicParsing -TimeoutSec 3600
        } finally {
            $ProgressPreference = $previousProgress
        }
    }
    $actualSize = (Get-Item $partial).Length
    if ($actualSize -ne $ExpectedSize) {
        Remove-Item -Force $partial
        throw ('downloaded size mismatch: got ' + $actualSize + ' expected ' + $ExpectedSize + ' for ' + $Url)
    }
    Move-Item -Force $partial $Destination
}

# ---- 0. prerequisites and scratch space -----------------------------------
if (-not (Test-Path $Tmp)) {
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
} else {
    # Only this harness's own scratch directory is cleaned; never other agents'.
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
}
New-Item -ItemType Directory -Force -Path $Evidence | Out-Null
# Temp redirect for host execution-sandbox compatibility (see AGENTS.md).
$env:TMP = $Tmp
$env:TEMP = $Tmp
$env:TMPDIR = $Tmp

# Capture this harness's own console output as evidence.
$ConsoleLog = Join-Path $Evidence 'run_gpu_validation_console.log'
try {
    Start-Transcript -Path $ConsoleLog -Force | Out-Null
    $TranscriptActive = $true
} catch {
    $TranscriptActive = $false
    Write-Host ('WARNING: could not start transcript: ' + $_.Exception.Message)
}

$Python = Get-Command python -ErrorAction SilentlyContinue
if (-not $Python) {
    Write-Host 'BLOCKED: python interpreter unavailable'
    exit 3
}
if (-not (Test-Path $Exe)) {
    Write-Host ('BLOCKED: release binary not built at ' + $Exe)
    exit 3
}
if (-not (Test-Path $ModelPath)) {
    Write-Host ('BLOCKED: pinned GGUF model file missing at ' + $ModelPath)
    Write-Host '  Populate the model cache with benchmarks/local_qwen/evidence/download_model.py first.'
    exit 3
}

# ---- 1. pinned artifact download / verification ---------------------------
New-Item -ItemType Directory -Force -Path $LlamaCache | Out-Null
$Downloads = @(
    @{ Name = $LlamaAsset; Url = ('https://github.com/ggml-org/llama.cpp/releases/download/' + $LlamaTag + '/' + $LlamaAsset); Size = $LlamaAssetSize; Sha256 = $LlamaAssetSha256; Path = $LlamaZip },
    @{ Name = $CudartAsset; Url = ('https://github.com/ggml-org/llama.cpp/releases/download/' + $LlamaTag + '/' + $CudartAsset); Size = $CudartAssetSize; Sha256 = $CudartAssetSha256; Path = $CudartZip }
)
foreach ($Download in $Downloads) {
    $needsDownload = $true
    if (Test-Path $Download.Path) {
        if ((Get-Item $Download.Path).Length -eq $Download.Size) { $needsDownload = $false }
    }
    if ($needsDownload) {
        if ($SkipDownload) {
            Write-Host ('BLOCKED: CUDA artifact missing and -SkipDownload was set: ' + $Download.Path)
            exit 3
        }
        Write-Step ('downloading official llama.cpp CUDA asset ' + $Download.Name + ' (' + $Download.Size + ' bytes) ...')
        try {
            Invoke-PinnedDownload -Url $Download.Url -Destination $Download.Path -ExpectedSize $Download.Size
        } catch {
            Write-Host ('BLOCKED: ' + $_.Exception.Message)
            exit 3
        }
    }
}

Write-Step 'verifying pinned SHA256 values ...'
$ModelActualSha = Get-FileSha256 $ModelPath
$ModelActualSize = (Get-Item $ModelPath).Length
$ModelPinOk = ($ModelActualSha -eq $ModelSha256) -and ($ModelActualSize -eq $ModelSizeBytes)
Write-Host ('  model   sha256=' + $ModelActualSha + ' size=' + $ModelActualSize + ' pin_ok=' + $ModelPinOk)
if (-not $ModelPinOk) {
    Write-Host 'BLOCKED: model SHA256/size does not match the pinned HF LFS object'
    exit 3
}
$LlamaZipSha = Get-FileSha256 $LlamaZip
$CudartZipSha = Get-FileSha256 $CudartZip
$LlamaPinOk = ($LlamaZipSha -eq $LlamaAssetSha256) -and ((Get-Item $LlamaZip).Length -eq $LlamaAssetSize)
$CudartPinOk = ($CudartZipSha -eq $CudartAssetSha256) -and ((Get-Item $CudartZip).Length -eq $CudartAssetSize)
Write-Host ('  cuda    sha256=' + $LlamaZipSha + ' pin_ok=' + $LlamaPinOk)
Write-Host ('  cudart  sha256=' + $CudartZipSha + ' pin_ok=' + $CudartPinOk)
if (-not $LlamaPinOk) {
    Write-Host 'BLOCKED: llama.cpp CUDA archive SHA256/size does not match the pinned release asset'
    exit 3
}
if (-not $CudartPinOk) {
    Write-Host 'BLOCKED: cudart archive SHA256/size does not match the pinned release asset'
    exit 3
}

# ---- 2. extract + verify CUDA llama-server --------------------------------
$NeedExtract = $false
if (-not (Test-Path $LlamaServer)) { $NeedExtract = $true }
foreach ($Dll in @('cudart64_12.dll', 'cublas64_12.dll', 'cublasLt64_12.dll', 'ggml-cuda.dll')) {
    if (-not (Test-Path (Join-Path $LlamaExtract $Dll))) { $NeedExtract = $true }
}
if ($NeedExtract) {
    Write-Step 'extracting pinned CUDA llama.cpp archive + CUDA runtime DLL bundle ...'
    if (Test-Path $LlamaExtract) { Remove-Item -Recurse -Force $LlamaExtract }
    New-Item -ItemType Directory -Force -Path $LlamaExtract | Out-Null
    Expand-Archive -Path $LlamaZip -DestinationPath $LlamaExtract -Force
    Expand-Archive -Path $CudartZip -DestinationPath $LlamaExtract -Force
}
if (-not (Test-Path $LlamaServer)) {
    Write-Host ('BLOCKED: llama-server.exe missing after extraction at ' + $LlamaServer)
    exit 3
}
foreach ($Dll in @('cudart64_12.dll', 'cublas64_12.dll', 'cublasLt64_12.dll', 'ggml-cuda.dll')) {
    if (-not (Test-Path (Join-Path $LlamaExtract $Dll))) {
        Write-Host ('BLOCKED: CUDA runtime DLL missing after extraction: ' + $Dll)
        exit 3
    }
}
$LlamaVersionFile = Join-Path $Tmp 'llama-version.txt'
& cmd.exe /c ('"' + $LlamaServer + '" --version > "' + $LlamaVersionFile + '" 2>&1')
$LlamaVersion = ''
if (Test-Path $LlamaVersionFile) { $LlamaVersion = (Get-Content $LlamaVersionFile -Raw).Trim() }
$ServerExeSha = Get-FileSha256 $LlamaServer
$GgmlCudaSha = Get-FileSha256 (Join-Path $LlamaExtract 'ggml-cuda.dll')
$CudartDllSha = Get-FileSha256 (Join-Path $LlamaExtract 'cudart64_12.dll')
$AxiomVersion = (& $Exe --version 2>&1 | Out-String).Trim()
$AxiomSha = Get-FileSha256 $Exe

# Official device enumeration (proves the CUDA backend is visible to the build).
$ListDevicesFile = Join-Path $Tmp 'cuda-list-devices.txt'
& cmd.exe /c ('"' + $LlamaServer + '" --list-devices > "' + $ListDevicesFile + '" 2>&1')
$ListDevices = ''
if (Test-Path $ListDevicesFile) { $ListDevices = (Get-Content $ListDevicesFile -Raw).Trim() }
$ListDevices | Out-File -FilePath (Join-Path $Evidence 'cuda_list_devices.txt') -Encoding ascii
Write-Host ('  llama-server: ' + (($LlamaVersion -split "`n")[0]))
Write-Host ('  cuda devices: ' + (($ListDevices -split "`n") -join ' / '))
Write-Host ('  axiom: ' + $AxiomVersion + ' sha256=' + $AxiomSha)

# Pre-run GPU state (captured before the model is loaded).
& nvidia-smi '--query-gpu=name,driver_version,memory.total,memory.used,memory.free,utilization.gpu,temperature.gpu,power.draw' '--format=csv' 2>&1 | Out-File -FilePath $PreRunCsv -Encoding ascii

# ---- 3. start the CUDA llama-server on loopback --------------------------
if (-not (Test-LoopbackPortFree $Port)) {
    Write-Host ('BLOCKED: loopback port ' + $Port + ' is already in use; pass -Port <free port>')
    exit 3
}
$LlamaUrl = 'http://127.0.0.1:' + $Port
$ServerArgs = @(
    '-m', $ModelPath,
    '-ngl', [string]$NGpuLayers,
    '-c', [string]$Context,
    '-t', [string]$Threads,
    '--no-webui',
    '-lv', '4',
    '--host', '127.0.0.1',
    '--port', [string]$Port
)
$ServerCommandText = (('' + $LlamaServer + ' ' + ($ServerArgs -join ' ')))
if (Test-Path $ServerOut) { Remove-Item -Force $ServerOut }
if (Test-Path $ServerErr) { Remove-Item -Force $ServerErr }
Write-Step ('starting CUDA llama-server: ' + $ServerCommandText)
$ServerProcess = $null
$ServerReady = $false
$LoadSeconds = $null
$HealthBody = ''
$ExitCode = 3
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
        Write-Host 'BLOCKED: CUDA llama-server did not become healthy within 180 s'
        if (Test-Path $ServerErr) { Get-Content $ServerErr -Tail 40 | Write-Host }
        exit 3
    }
    Write-Host ('  llama-server ready in ' + $LoadSeconds + ' s; /health=' + $HealthBody)
    Write-Host '  CUDA offload evidence lines:'
    Get-Content $ServerErr | Select-String -Pattern 'CUDA0|offloaded|using device CUDA0|device_info' | Select-Object -First 8 | ForEach-Object { Write-Host ('    ' + $_.Line.Trim()) }

    # ---- 4. measurements: direct GPU baseline + real AXIOM gateway --------
    $Startup = [ordered]@{
        generated_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        label = $Label
        repo_root = $RepoRoot
        scope = 'Windows-native CUDA GPU, loopback only. GPU isolation/containerization not exercised and not claimed. Small-sample spot check.'
        axiom = [ordered]@{ path = $Exe; version = $AxiomVersion; sha256 = $AxiomSha }
        model = [ordered]@{
            repo_id = 'Qwen/Qwen3-4B-GGUF'
            revision = $ModelRevision
            file = $ModelFile
            path = $ModelPath
            size_bytes = $ModelActualSize
            sha256 = $ModelActualSha
            pinned_sha256 = $ModelSha256
            pin_ok = $ModelPinOk
        }
        llama_cpp = [ordered]@{
            release_tag = $LlamaTag
            asset = $LlamaAsset
            url = ('https://github.com/ggml-org/llama.cpp/releases/download/' + $LlamaTag + '/' + $LlamaAsset)
            asset_size_bytes = (Get-Item $LlamaZip).Length
            asset_sha256 = $LlamaZipSha
            pinned_asset_sha256 = $LlamaAssetSha256
            pin_ok = $LlamaPinOk
            cudart_asset = $CudartAsset
            cudart_url = ('https://github.com/ggml-org/llama.cpp/releases/download/' + $LlamaTag + '/' + $CudartAsset)
            cudart_size_bytes = (Get-Item $CudartZip).Length
            cudart_sha256 = $CudartZipSha
            cudart_pinned_sha256 = $CudartAssetSha256
            cudart_pin_ok = $CudartPinOk
            extracted_dir = $LlamaExtract
            server_exe = $LlamaServer
            server_exe_sha256 = $ServerExeSha
            server_version = $LlamaVersion
            ggml_cuda_dll_sha256 = $GgmlCudaSha
            cudart_dll_sha256 = $CudartDllSha
        }
        llama_server = [ordered]@{
            command = $ServerArgs
            command_text = $ServerCommandText
            url = $LlamaUrl
            pid = $ServerProcess.Id
            context = $Context
            threads = $Threads
            n_gpu_layers = $NGpuLayers
            log_verbosity = 4
            load_seconds = $LoadSeconds
            health_body = $HealthBody
            stdout_log = $ServerOut
            stderr_log = $ServerErr
            cuda_list_devices = $ListDevices
        }
        environment = [ordered]@{
            powershell = $PSVersionTable.PSVersion.ToString()
            python = (& $Python.Source --version 2>&1 | Out-String).Trim()
            computer = $env:COMPUTERNAME
            processor = $env:PROCESSOR_IDENTIFIER
            date_local = (Get-Date).ToString('o')
        }
        commands = @(
            ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1 -Port ' + $Port + ' -Context ' + $Context + ' -Threads ' + $Threads + ' -NGpuLayers ' + $NGpuLayers + ' -DirectRounds ' + $DirectRounds + ' -StrictTrials ' + $StrictTrials + ' -MaxTokens ' + $MaxTokens + ' -LongMaxTokens ' + $LongMaxTokens + ' -Label ' + $Label),
            $ServerCommandText,
            ('python benchmarks/gpu/driver.py --llama-url ' + $LlamaUrl + ' --startup-json ' + $StartupJson + ' --label ' + $Label + ' --direct-rounds ' + $DirectRounds + ' --strict-trials ' + $StrictTrials + ' --max-tokens ' + $MaxTokens + ' --long-max-tokens ' + $LongMaxTokens + ' --strict-max-tokens ' + $StrictMaxTokens + $(if ($JsonOut) { ' --json-out ' + $JsonOut } else { '' }) + $(if ($MdOut) { ' --md-out ' + $MdOut } else { '' }))
        )
    }
    ($Startup | ConvertTo-Json -Depth 10) | Out-File -FilePath $StartupJson -Encoding ascii
    Write-Host ('  startup evidence: ' + $StartupJson)

    $DriverArgs = @(
        (Join-Path $Base 'driver.py'),
        '--llama-url', $LlamaUrl,
        '--startup-json', $StartupJson,
        '--label', $Label,
        '--direct-rounds', [string]$DirectRounds,
        '--strict-trials', [string]$StrictTrials,
        '--max-tokens', [string]$MaxTokens,
        '--long-max-tokens', [string]$LongMaxTokens,
        '--strict-max-tokens', [string]$StrictMaxTokens
    )
    if ($JsonOut) { $DriverArgs += @('--json-out', $JsonOut) }
    if ($MdOut) { $DriverArgs += @('--md-out', $MdOut) }
    Write-Step 'running measurement driver (direct GPU baseline + real axiom serve gateway) ...'
    $DriverStarted = Get-Date
    & $Python.Source @DriverArgs 2>&1 | Tee-Object -FilePath $DriverConsole
    $DriverExit = $LASTEXITCODE
    $DriverSeconds = [math]::Round(((Get-Date) - $DriverStarted).TotalSeconds, 2)
    Write-Host ('  driver exit=' + $DriverExit + ' elapsed=' + $DriverSeconds + ' s')

    $Completion = [ordered]@{
        generated_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        driver_exit_code = $DriverExit
        driver_elapsed_seconds = $DriverSeconds
        driver_console_log = $DriverConsole
        llama_server_pid = $ServerProcess.Id
        load_seconds = $LoadSeconds
        reports = @('reports/gpu.json', 'reports/gpu.md')
        result = $(if ($DriverExit -eq 0) { 'COMPLETE' } else { 'PARTIAL' })
    }
    ($Completion | ConvertTo-Json -Depth 6) | Out-File -FilePath $CompletionJson -Encoding ascii

    if ($DriverExit -eq 0) {
        Write-Host 'RESULT: COMPLETE'
        $ExitCode = 0
    } else {
        Write-Host 'RESULT: PARTIAL (see reports/gpu.json status and evidence)'
        $ExitCode = 2
    }
} finally {
    if ($null -ne $ServerProcess) {
        try {
            $ServerProcess.Refresh()
            if (-not $ServerProcess.HasExited) {
                Write-Step ('stopping CUDA llama-server pid=' + $ServerProcess.Id)
                Stop-Process -Id $ServerProcess.Id -Force -ErrorAction SilentlyContinue
                $ServerProcess.WaitForExit(10000) | Out-Null
            }
        } catch {
            Write-Host ('cleanup warning: ' + $_.Exception.Message)
        }
        Start-Sleep -Milliseconds 500
        $Remaining = Get-Process -Id $ServerProcess.Id -ErrorAction SilentlyContinue
        if ($null -ne $Remaining) {
            Write-Host ('WARNING: llama-server process ' + $ServerProcess.Id + ' still present after cleanup')
        } else {
            Write-Step 'CUDA llama-server terminated; no llama-server process remains from this run'
        }
    }
    # Fail-safe: terminate only gateways this run leaked (identified by this
    # harness's scratch directory in the command line), never another agent's.
    $LeftoverGateways = Get-CimInstance Win32_Process -Filter "Name='axiom.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -like ('*' + $Tmp + '*') }
    if ($null -ne $LeftoverGateways) {
        foreach ($Gateway in $LeftoverGateways) {
            Write-Host ('cleanup: terminating leaked axiom gateway pid=' + $Gateway.ProcessId)
            Stop-Process -Id $Gateway.ProcessId -Force -ErrorAction SilentlyContinue
        }
    } else {
        Write-Step 'no leaked axiom gateway process from this run'
    }
    # Remove only this harness's scratch dir; the multi-GB artifact cache stays.
    if (Test-Path $Tmp) {
        Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
        if (Test-Path $Tmp) {
            Write-Host ('WARNING: scratch directory could not be fully removed: ' + $Tmp)
        } else {
            Write-Step 'scratch temp directory removed (artifact cache kept)'
        }
    }
    if ($TranscriptActive) {
        try { Stop-Transcript | Out-Null } catch { }
    }
}
exit $ExitCode
