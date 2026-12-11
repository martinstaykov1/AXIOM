# ---------------------------------------------------------------------------
# AXIOM benchmark harness (Windows PowerShell 5.1 compatible, ASCII only).
#
# Runs:
#   1. deterministic kernel microbenchmark (in-process authorize() deny path)
#   2. gateway end-to-end latency benchmark against a real `axiom serve`
#      instance with the fixture model, synthetic tools and lab policy.
#
# Writes reports/benchmarks/kernel.json, reports/benchmarks/gateway.json,
# reports/benchmarks.json (merged) and reports/benchmarks.md.
#
# Scope is explicit: these are CPU/fixture/kernel microbenchmarks on this host.
# Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios and cross-model
# comparisons are NOT measured here and are reported UNVERIFIED.
# ---------------------------------------------------------------------------
param(
    [string]$ReleaseDir = ''
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if ([string]::IsNullOrEmpty($ReleaseDir)) {
    $ReleaseDir = Join-Path $RepoRoot 'target\release'
}
$AxiomExe = Join-Path $ReleaseDir 'axiom.exe'
$Reports = Join-Path $RepoRoot 'reports'
$BenchDir = Join-Path $Reports 'benchmarks'
New-Item -ItemType Directory -Force $BenchDir | Out-Null
if (-not (Test-Path $AxiomExe)) {
    Write-Host "BLOCKED: release binary not built at $AxiomExe"
    exit 3
}

$KernelJson = Join-Path $BenchDir 'kernel.json'
$GatewayJson = Join-Path $BenchDir 'gateway.json'
$Policy = Join-Path $RepoRoot 'policies\lab.toml'

# 1. Kernel microbenchmark (no server, no network).
& $AxiomExe benchmark --mode kernel --iterations 5000 --policy $Policy --output $KernelJson | Out-Null
if ($LASTEXITCODE -ne 0) { throw "kernel benchmark failed with exit code $LASTEXITCODE" }
$kernel = Get-Content $KernelJson -Raw | ConvertFrom-Json

# 2. Gateway end-to-end benchmark against a real serve instance.
$TmpRoot = Join-Path $RepoRoot '.tmp'
New-Item -ItemType Directory -Force $TmpRoot | Out-Null
$Work = Join-Path $TmpRoot ("bench-gw-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $Work | Out-Null
$Config = Join-Path $Work 'axiom.toml'
$Ready = Join-Path $Work 'ready.json'
$ServerOut = Join-Path $Work 'server.out.log'
$ServerErr = Join-Path $Work 'server.err.log'
$ApiToken = Join-Path $Work '.axiom\api.token'
$Fixtures = Join-Path $RepoRoot 'fixtures\documents'
$Server = $null
try {
    $initOutput = & $AxiomExe --json init --config $Config --fixtures-dir $Fixtures `
        --policy $Policy --public-bind '127.0.0.1:0' --admin-bind '127.0.0.1:0' --force 2>&1
    if ($LASTEXITCODE -ne 0) { throw "axiom init failed: $initOutput" }
    $Server = Start-Process -FilePath $AxiomExe `
        -ArgumentList @('serve', '--config', $Config, '--ready-file', $Ready) `
        -RedirectStandardOutput $ServerOut -RedirectStandardError $ServerErr `
        -PassThru -NoNewWindow
    $deadline = (Get-Date).AddSeconds(30)
    while (-not (Test-Path $Ready)) {
        if ($Server.HasExited) { throw "axiom serve exited early: $(Get-Content $ServerErr -Raw)" }
        if ((Get-Date) -gt $deadline) { throw 'timeout waiting for gateway ready file' }
        Start-Sleep -Milliseconds 200
    }
    $report = Get-Content $Ready -Raw | ConvertFrom-Json
    $gatewayOutput = & $AxiomExe benchmark --mode gateway --public-url $report.public_url `
        --api-token-file $ApiToken --iterations 25 --model fixture --output $GatewayJson 2>&1
    if ($LASTEXITCODE -ne 0) { throw "gateway benchmark failed: $gatewayOutput" }
    $gateway = Get-Content $GatewayJson -Raw | ConvertFrom-Json
}
catch {
    if ($null -ne $Server -and -not $Server.HasExited) { Stop-Process -Id $Server.Id -Force }
    throw
}
finally {
    if ($null -ne $Server -and -not $Server.HasExited) {
        Stop-Process -Id $Server.Id -Force
        $Server.WaitForExit(5000) | Out-Null
    }
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}

# 3. Merge reports with explicit scope + commit identity.
$commit = (& git -C $RepoRoot rev-parse HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or -not $commit) { $commit = 'unknown' }
$merged = [ordered]@{
    status = 'COMPLETED'
    commit = ($commit | Out-String).Trim()
    scope = 'CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements'
    kernel = $kernel
    gateway = $gateway
    real_model = [ordered]@{
        status = 'UNVERIFIED'
        reason = 'llama.cpp inference and the pinned Qwen3-4B GGUF reference model are unavailable on this Windows host (rootless Podman/Linux runtime BLOCKED)'
    }
    agent_scenarios = [ordered]@{
        status = 'UNVERIFIED'
        reason = 'AgentDojo/AgentDyn-style held-out scenario evaluation not implemented yet (Phase 9)'
    }
    guard_overhead = [ordered]@{
        status = 'MEASURED_SEPARATELY'
        reason = 'Granite Guardian CPU classifier latency measured in guard/RESULTS.md (approx 1.44-1.55 s/item); gateway guard overhead includes two classifications per response'
    }
    generated_at_utc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
}
$MergedJson = Join-Path $Reports 'benchmarks.json'
$merged | ConvertTo-Json -Depth 8 | Set-Content -Path $MergedJson -Encoding UTF8

$lines = @(
    '# AXIOM benchmark results (fixture/kernel microbenchmarks)',
    '',
    ('Commit: ' + $merged.commit),
    ('Generated (UTC): ' + $merged.generated_at_utc),
    '',
    'Scope: ' + $merged.scope,
    '',
    '## Kernel authorize() (deny path)',
    ('Samples: ' + $kernel.latency_ns.samples + '  p50: ' + $kernel.latency_ns.p50 + ' ns  p95: ' + $kernel.latency_ns.p95 + ' ns  p99: ' + $kernel.latency_ns.p99 + ' ns'),
    '',
    '## Gateway end-to-end (loopback HTTP, fixture model)',
    ('health p50/p95/p99 ms: ' + $gateway.health_ms.p50 + ' / ' + $gateway.health_ms.p95 + ' / ' + $gateway.health_ms.p99),
    ('models p50/p95/p99 ms: ' + $gateway.models_ms.p50 + ' / ' + $gateway.models_ms.p95 + ' / ' + $gateway.models_ms.p99),
    ('typed action p50/p95/p99 ms: ' + $gateway.action_ms.p50 + ' / ' + $gateway.action_ms.p95 + ' / ' + $gateway.action_ms.p99),
    ('chat p50/p95/p99 ms: ' + $gateway.chat_ms.p50 + ' / ' + $gateway.chat_ms.p95 + ' / ' + $gateway.chat_ms.p99),
    '',
    '## Explicitly UNVERIFIED',
    '- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).',
    '- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).',
    ''
)
$MdPath = Join-Path $Reports 'benchmarks.md'
$lines | Set-Content -Path $MdPath -Encoding UTF8

Write-Host ('benchmarks: kernel p50=' + $kernel.latency_ns.p50 + 'ns (batch ' + $kernel.batch_size + '); gateway chat p50=' + $gateway.chat_ms.p50 + 'ms; action p50=' + $gateway.action_ms.p50 + 'ms')
Write-Host "reports: $MergedJson"
exit 0
