#Requires -Version 5.1
<#
.SYNOPSIS
    Provision AXIOM's pinned, repo-local TLA+ / TLC toolchain on Windows.

.DESCRIPTION
    Downloads and verifies two pinned artifacts into the repository-local,
    git-ignored .tools/ directory:

      * Eclipse Temurin JDK 21 LTS (Windows x64 zip)  -> .tools/jdk-<version>/
      * tla2tools.jar (TLA+ tools / TLC) v1.7.4       -> .tools/tla2tools.jar

    All downloads are checked against pinned SHA-256 hashes (and, for
    tla2tools.jar, the SHA-1 published in the official TLA+ release notes).
    Nothing is installed system-wide: no PATH change, no registry change, no
    administrator rights, no dependence on system Java.

    Re-running the script verifies the existing installation and is a fast
    no-op; pass -Force to re-download and re-extract everything.

.PARAMETER Force
    Re-download and re-extract every artifact even when a verified copy exists.

.NOTES
    Pins and verification evidence are documented in formal/README.md.
    Windows PowerShell 5.1 and PowerShell 7 are both supported; the script
    deliberately avoids PowerShell-7-only syntax so it can run on any
    supported Windows host.
#>
[CmdletBinding()]
param(
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if (-not ([System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT)) {
    throw 'scripts/setup_formal.ps1 is the Windows installer. Use scripts/setup_formal.sh on Linux/macOS/WSL.'
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ToolsDir = Join-Path $RepoRoot '.tools'
$DownloadsDir = Join-Path $ToolsDir 'downloads'

# ---------------------------------------------------------------------------
# Pinned artifacts.  A version/hash change here must be mirrored in
# scripts/setup_formal.sh and formal/README.md.
# ---------------------------------------------------------------------------
$JdkVersion = '21.0.13.1+2'                       # Eclipse Temurin LTS
$JdkDirName = 'jdk-21.0.13.1+2'                   # top-level dir inside the zip
$JdkVersionMarker = '21.0.13.1'                   # must appear in `java -version`
$JdkArchiveName = 'OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip'
$JdkArchiveSize = 205447663
$JdkArchiveSha256 = 'bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2'
$JdkUrl = 'https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip'

$TlaTag = 'v1.7.4'                                # github.com/tlaplus/tlaplus release
$TlaJarName = 'tla2tools.jar'
$TlaJarSize = 2274532
# The TLA+ project publishes SHA-1 (not SHA-256) checksums in its release notes,
# so the SHA-256 below is pinned trace-on-first-use and cross-checked against the
# official SHA-1 on every download.  See formal/README.md.
$TlaJarSha256 = '936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88'
$TlaJarSha1 = 'bee4a54f3ee3d4afc347c3240ec2d9e93b075104'   # official release-notes checksum
# TLC banner version.  (The jar manifest's Implementation-Version field says
# '2.0 2024-08-08', which is the TLA+ tools internal version; TLC itself reports 2.19.)
$TlcVersion = '2.19 of 08 August 2024'
$TlaJarUrl = 'https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar'

$JdkHome = Join-Path $ToolsDir $JdkDirName
$JavaExe = Join-Path $JdkHome 'bin\java.exe'
$TlaJar = Join-Path $ToolsDir $TlaJarName

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
function Write-Section {
    param([Parameter(Mandatory)][string]$Text)
    Write-Host ''
    Write-Host "==> $Text" -ForegroundColor Cyan
}

function Write-Info {
    param([Parameter(Mandatory)][string]$Text)
    Write-Host "    $Text"
}

function Write-Ok {
    param([Parameter(Mandatory)][string]$Text)
    Write-Host "    [ok] $Text" -ForegroundColor Green
}

function Assert-PathInsideTools {
    param([Parameter(Mandatory)][string]$Path)
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    $toolsRoot = [System.IO.Path]::GetFullPath($ToolsDir).TrimEnd([System.IO.Path]::DirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
    if (-not $fullPath.StartsWith($toolsRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to modify path outside '$ToolsDir': $fullPath"
    }
}

function Get-Sha256 {
    param([Parameter(Mandatory)][string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Invoke-Download {
    param(
        [Parameter(Mandatory)][string]$Url,
        [Parameter(Mandatory)][string]$OutFile
    )
    $attempts = 2
    for ($attempt = 1; $attempt -le $attempts; $attempt++) {
        try {
            if (Test-Path -LiteralPath $OutFile) {
                Remove-Item -LiteralPath $OutFile -Force
            }
            Write-Info "downloading $Url"
            Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing
            return
        } catch {
            if ($attempt -ge $attempts) {
                throw "download failed after $attempts attempts: $Url`n$($_.Exception.Message)"
            }
            Write-Host "    attempt $attempt/$attempts failed ($($_.Exception.Message)); retrying in 5s" -ForegroundColor Yellow
            Start-Sleep -Seconds 5
        }
    }
}

function Get-VerifiedFile {
    param(
        [Parameter(Mandatory)][string]$Url,
        [Parameter(Mandatory)][string]$Destination,
        [Parameter(Mandatory)][long]$Size,
        [Parameter(Mandatory)][string]$Sha256,
        [string]$Sha1
    )
    if ((Test-Path -LiteralPath $Destination) -and -not $Force) {
        $item = Get-Item -LiteralPath $Destination
        if ($item.Length -eq $Size -and (Get-Sha256 -Path $Destination) -eq $Sha256) {
            Write-Ok "using cached verified download: $Destination"
            return
        }
        Write-Info "cached download is incomplete or corrupt; re-downloading"
    }

    Invoke-Download -Url $Url -OutFile $Destination

    $item = Get-Item -LiteralPath $Destination
    if ($item.Length -ne $Size) {
        Remove-Item -LiteralPath $Destination -Force -ErrorAction SilentlyContinue
        throw "size mismatch for $Url (got $($item.Length) bytes, expected $Size)"
    }

    $actualSha256 = Get-Sha256 -Path $Destination
    if ($actualSha256 -ne $Sha256) {
        Remove-Item -LiteralPath $Destination -Force -ErrorAction SilentlyContinue
        throw "SHA-256 checksum mismatch for $Url`n  expected: $Sha256`n  actual:   $actualSha256"
    }
    Write-Ok "SHA-256 verified: $Sha256"

    if ($Sha1) {
        $actualSha1 = (Get-FileHash -LiteralPath $Destination -Algorithm SHA1).Hash.ToLowerInvariant()
        if ($actualSha1 -ne $Sha1) {
            Remove-Item -LiteralPath $Destination -Force -ErrorAction SilentlyContinue
            throw "SHA-1 cross-check mismatch (official checksum) for $Url`n  expected: $Sha1`n  actual:   $actualSha1"
        }
        Write-Ok "SHA-1 matches official published checksum: $Sha1"
    }
}

function Get-JavaVersionLine {
    param([Parameter(Mandatory)][string]$Java)
    # Windows PowerShell 5.1 turns stderr output from native commands into
    # terminating NativeCommandError records while $ErrorActionPreference is
    # 'Stop' (and `java -version` writes to stderr), so relax it locally.
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $Java -version 2>&1
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    return [string]($output | Select-Object -First 1)
}

function Install-Jdk {
    if (-not $Force -and (Test-Path -LiteralPath $JavaExe)) {
        $line = Get-JavaVersionLine -Java $JavaExe
        if ($line -like "*$JdkVersionMarker*") {
            Write-Section "Eclipse Temurin JDK $JdkVersion"
            Write-Ok "already installed and verified: $JdkHome"
            return
        }
        Write-Info "existing JDK does not report $JdkVersionMarker (found: $line); reinstalling"
    }

    Get-ChildItem -LiteralPath $ToolsDir -Directory -Filter 'jdk-*' -ErrorAction SilentlyContinue | ForEach-Object {
        Assert-PathInsideTools -Path $_.FullName
        Write-Info "removing stale toolchain directory: $($_.Name)"
        Remove-Item -LiteralPath $_.FullName -Recurse -Force
    }

    Write-Section "Eclipse Temurin JDK $JdkVersion (Windows x64)"
    $archive = Join-Path $DownloadsDir $JdkArchiveName
    Get-VerifiedFile -Url $JdkUrl -Destination $archive -Size $JdkArchiveSize -Sha256 $JdkArchiveSha256

    Write-Section 'Extracting JDK'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($archive, $ToolsDir)
    if (-not (Test-Path -LiteralPath $JavaExe)) {
        $found = (Get-ChildItem -LiteralPath $ToolsDir -Directory | Select-Object -ExpandProperty Name) -join ', '
        throw "JDK extraction did not produce the expected path '$JavaExe'. .tools now contains: $found"
    }
    $line = Get-JavaVersionLine -Java $JavaExe
    if ($line -notlike "*$JdkVersionMarker*") {
        throw "extracted JDK does not report expected version $JdkVersionMarker (got: $line)"
    }
    Write-Ok "installed $line"
}

function Install-Tla2Tools {
    if (-not $Force -and (Test-Path -LiteralPath $TlaJar)) {
        if ((Get-Sha256 -Path $TlaJar) -eq $TlaJarSha256) {
            Write-Section "TLA+ tools $TlaTag"
            Write-Ok "already installed and verified: $TlaJar"
            return
        }
        Write-Info 'existing .tools/tla2tools.jar fails verification; reinstalling'
    }

    Write-Section "TLA+ tools $TlaTag (tla2tools.jar)"
    $archive = Join-Path $DownloadsDir "tla2tools-$TlaTag.jar"
    Get-VerifiedFile -Url $TlaJarUrl -Destination $archive -Size $TlaJarSize -Sha256 $TlaJarSha256 -Sha1 $TlaJarSha1

    Copy-Item -LiteralPath $archive -Destination $TlaJar -Force
    if ((Get-Sha256 -Path $TlaJar) -ne $TlaJarSha256) {
        throw "installed tla2tools.jar does not match the pinned SHA-256"
    }
    Write-Ok "installed tla2tools.jar $TlaTag"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
Write-Host 'AXIOM pinned formal toolchain setup (Windows)'
Write-Host "  repo root: $RepoRoot"
Write-Host "  tools dir: $ToolsDir (git-ignored, no system changes)"
if ($Force) {
    Write-Host '  -Force: re-downloading and re-extracting all artifacts' -ForegroundColor Yellow
}

if (-not (Test-Path -LiteralPath $ToolsDir)) {
    New-Item -ItemType Directory -Path $ToolsDir | Out-Null
}
if (-not (Test-Path -LiteralPath $DownloadsDir)) {
    New-Item -ItemType Directory -Path $DownloadsDir | Out-Null
}

try {
    Install-Jdk
    Install-Tla2Tools
} catch {
    Write-Host ''
    Write-Host "SETUP FAILED: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}

$javaLine = Get-JavaVersionLine -Java $JavaExe

Write-Host ''
Write-Host '==> Installed formal toolchain' -ForegroundColor Cyan
Write-Host "  Java:        $javaLine"
Write-Host "               Eclipse Temurin JDK $JdkVersion (Windows x64)"
Write-Host "               $JavaExe"
Write-Host "  TLC:         tla2tools.jar $TlaTag (TLC $TlcVersion)"
Write-Host "               $TlaJar"
Write-Host "  Pins:        JDK zip SHA-256     $JdkArchiveSha256"
Write-Host "               tla2tools SHA-256   $TlaJarSha256"
Write-Host "               tla2tools SHA-1     $TlaJarSha1 (official)"
Write-Host ''
Write-Host "  Smoke test:  pwsh -File formal/smoke/run_smoke.ps1"
Write-Host ''
exit 0
