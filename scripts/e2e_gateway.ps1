# ---------------------------------------------------------------------------
# AXIOM end-to-end gateway test (Windows PowerShell 5.1 compatible, ASCII only).
#
# Starts a real `axiom serve` gateway on ephemeral loopback ports with the
# committed lab policy, fixture model, bootstrap API token and synthetic tool
# fixtures; issues a scoped token over the admin plane; runs the Python SDK E2E
# script; checks CLI status/stop; asserts secrets are not logged; then shuts the
# process down. Exit 0 only if every assertion passes.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e_gateway.ps1
# ---------------------------------------------------------------------------
param(
    [string]$ReleaseDir = ''
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Python = Get-Command python -ErrorAction SilentlyContinue
if (-not $Python) {
    Write-Host 'BLOCKED: python interpreter unavailable'
    exit 3
}
if ([string]::IsNullOrEmpty($ReleaseDir)) {
    $ReleaseDir = Join-Path $RepoRoot 'target\release'
}
$AxiomExe = Join-Path $ReleaseDir 'axiom.exe'
if (-not (Test-Path $AxiomExe)) {
    Write-Host "BLOCKED: release binary not built at $AxiomExe (run cargo build --workspace --release --locked)"
    exit 3
}

$TmpRoot = Join-Path $RepoRoot '.tmp'
New-Item -ItemType Directory -Force $TmpRoot | Out-Null
$Work = Join-Path $TmpRoot ("e2e-gw-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $Work | Out-Null
$Config = Join-Path $Work 'axiom.toml'
$Ready = Join-Path $Work 'ready.json'
$ServerOut = Join-Path $Work 'server.out.log'
$ServerErr = Join-Path $Work 'server.err.log'
$AdminTokenFile = Join-Path $Work '.axiom\admin.token'
$ApiTokenFile = Join-Path $Work '.axiom\api.token'
$Policy = Join-Path $RepoRoot 'policies\lab.toml'
$Fixtures = Join-Path $RepoRoot 'fixtures\documents'
$PreviousPythonPath = $env:PYTHONPATH
$Server = $null
$Checks = @()

function Add-Check([string]$Name, [bool]$Ok, [string]$Detail = '') {
    $script:Checks += [ordered]@{ name = $Name; ok = $Ok; detail = $Detail }
    if (-not $Ok) { throw "check failed: $Name $Detail" }
}

try {
    $env:PYTHONPATH = (Join-Path $RepoRoot 'sdk\python')

    # 1. Generate a real configuration + secrets with ephemeral ports.
    $initOutput = & $AxiomExe --json init --config $Config --fixtures-dir $Fixtures `
        --policy $Policy --public-bind '127.0.0.1:0' --admin-bind '127.0.0.1:0' --force 2>&1
    if ($LASTEXITCODE -ne 0) { throw "axiom init failed: $initOutput" }
    Add-Check 'axiom_init' $true ''

    # 2. Start the gateway and wait for the ready report.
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
    $PublicUrl = $report.public_url
    $AdminUrl = $report.admin_url
    Add-Check 'gateway_ready' ([bool]$PublicUrl -and [bool]$AdminUrl) "$PublicUrl $AdminUrl"
    Add-Check 'profile_strict' ($report.profile -eq 'strict') $report.profile

    # 3. Health reachable before issuing tokens.
    $health = Invoke-RestMethod -Uri ($PublicUrl + '/healthz') -Method Get -TimeoutSec 10
    Add-Check 'healthz' ($health.status -eq 'ok') $health.status

    # 4. Issue a scoped API token over the admin plane using the CLI.
    $tokenOutput = & $AxiomExe --json token issue --tenant acme --principal alice `
        --scope chat --scope actions --scope audit `
        --admin-url $AdminUrl --admin-token-file $AdminTokenFile 2>&1
    if ($LASTEXITCODE -ne 0) { throw "axiom token issue failed: $tokenOutput" }
    $tokenJson = $tokenOutput | ConvertFrom-Json
    $rawToken = $tokenJson.token
    if (-not $rawToken -or $rawToken.Length -ne 64) { throw 'issued token has unexpected shape' }
    [System.IO.File]::WriteAllText($ApiTokenFile, $rawToken + "`n")
    Add-Check 'token_issued' $true '64-hex token via admin plane'

    # 5. Python SDK end-to-end (chat, session, typed action, receipt, audit, stop).
    $pythonOutput = & python (Join-Path $RepoRoot 'scripts\e2e_gateway.py') `
        --public-url $PublicUrl --admin-url $AdminUrl --api-token-file $ApiTokenFile 2>&1
    if ($LASTEXITCODE -ne 0) { throw "python SDK E2E failed: $pythonOutput" }
    Add-Check 'python_sdk_e2e' $true 'OK'

    # 6. CLI status must report the gateway/broker state.
    $statusOutput = & $AxiomExe --json status --admin-url $AdminUrl `
        --admin-token-file $AdminTokenFile --public-url $PublicUrl 2>&1
    if ($LASTEXITCODE -ne 0) { throw "axiom status failed: $statusOutput" }
    $status = $statusOutput | ConvertFrom-Json
    Add-Check 'cli_status' ([bool]$status.admin.broker.policy_version) $status.admin.broker.policy_version

    # 7. Emergency stop is already acknowledged by the SDK; CLI status/stop must
    #    reflect a safe shutdown state without new effects being admitted.
    $stopOutput = & $AxiomExe --json stop --yes --admin-url $AdminUrl `
        --admin-token-file $AdminTokenFile 2>&1
    if ($LASTEXITCODE -ne 0) { throw "axiom stop failed: $stopOutput" }
    $stop = $stopOutput | ConvertFrom-Json
    Add-Check 'cli_emergency_stop' ($stop.shutdown -eq 'acknowledged') $stop.shutdown

    # 8. Server logs must not contain either bearer token.
    $serverLogs = (Get-Content $ServerOut -Raw -ErrorAction SilentlyContinue) + `
        (Get-Content $ServerErr -Raw -ErrorAction SilentlyContinue)
    $adminToken = (Get-Content $AdminTokenFile -Raw).Trim()
    Add-Check 'no_token_in_logs' ((-not $serverLogs.Contains($adminToken)) -and (-not $serverLogs.Contains($rawToken)))

    # 9. Terminate the gateway process cleanly.
    if (-not $Server.HasExited) {
        Stop-Process -Id $Server.Id -Force
        $Server.WaitForExit(5000) | Out-Null
    }
    Add-Check 'server_terminated' $true ''

    $result = [ordered]@{
        status = 'PASS'
        public_url = $PublicUrl
        admin_url = $AdminUrl
        checks = $Checks
    }
    $result | ConvertTo-Json -Depth 6
    exit 0
}
catch {
    $message = $_.Exception.Message
    $result = [ordered]@{
        status = 'FAIL'
        error = $message
        checks = $Checks
    }
    $result | ConvertTo-Json -Depth 6
    if ($null -ne $Server -and -not $Server.HasExited) {
        Stop-Process -Id $Server.Id -Force
    }
    exit 1
}
finally {
    if ($null -eq $PreviousPythonPath) {
        Remove-Item Env:PYTHONPATH -ErrorAction SilentlyContinue
    } else {
        $env:PYTHONPATH = $PreviousPythonPath
    }
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}
