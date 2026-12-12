<#
.SYNOPSIS
Builds Windows portable archive, SHA256SUMS.txt, and optional Inno Setup installer.
#>
[CmdletBinding()]
param(
    [string]$Version = "",
    [string]$DistDir = "",
    [string]$IsccPath = "",
    [switch]$SkipZip,
    [switch]$RequireInno
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Resolve-RepoRoot {
    $pkgDir = Split-Path -Parent $PSScriptRoot
    $candidate = Split-Path -Parent $pkgDir
    if (Test-Path (Join-Path $candidate "Cargo.toml")) {
        return $candidate
    }
    return (Get-Location).Path
}

function Resolve-AppVersion {
    param([string]$RepoRoot, [string]$ExplicitVersion)
    if (-not [string]::IsNullOrWhiteSpace($ExplicitVersion)) {
        return $ExplicitVersion.Trim()
    }
    $cargoToml = Join-Path $RepoRoot "Cargo.toml"
    if (Test-Path $cargoToml) {
        $raw = Get-Content -Path $cargoToml -Raw
        if ($raw -match '(?ms)\[workspace\.package\].*?^\s*version\s*=\s*"([^"]+)"') {
            return $Matches[1].Trim()
        }
    }
    return "0.1.0"
}

function Find-Iscc {
    param([string]$ExplicitPath)
    if (-not [string]::IsNullOrWhiteSpace($ExplicitPath)) {
        if (Test-Path $ExplicitPath) { return $ExplicitPath }
        throw "Specified ISCC.exe not found at $ExplicitPath"
    }
    $cmd = Get-Command "ISCC.exe", "iscc" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $cmd -and -not [string]::IsNullOrWhiteSpace($cmd.Source)) {
        return $cmd.Source
    }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
    )
    foreach ($c in $candidates) {
        if (-not [string]::IsNullOrWhiteSpace($c) -and (Test-Path $c)) {
            return $c
        }
    }
    return $null
}

function Format-Sha256Line {
    param([string]$FilePath)
    $hash = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $name = [System.IO.Path]::GetFileName($FilePath)
    return "$hash  $name"
}

$repoRoot = Resolve-RepoRoot
$Version = Resolve-AppVersion -RepoRoot $repoRoot -ExplicitVersion $Version
if ([string]::IsNullOrWhiteSpace($DistDir)) {
    $DistDir = Join-Path $repoRoot "dist"
}
if (-not (Test-Path $DistDir)) {
    throw "Distribution directory not found: $DistDir"
}

$requiredNames = @("Velvet.exe", "libmpv-2.dll", "yt-dlp.exe")
$missing = [System.Collections.Generic.List[string]]::new()
$verifiedPaths = [System.Collections.Generic.List[string]]::new()
foreach ($name in $requiredNames) {
    $full = Join-Path $DistDir $name
    if (-not (Test-Path $full)) {
        $missing.Add($full)
    } else {
        $verifiedPaths.Add($full)
    }
}
if ($missing.Count -gt 0) {
    throw ("Missing required distribution files:`n - " + ($missing -join "`n - "))
}

$sumLines = [System.Collections.Generic.List[string]]::new()
foreach ($path in $verifiedPaths) {
    $sumLines.Add((Format-Sha256Line -FilePath $path))
}

$sumsPath = Join-Path $DistDir "SHA256SUMS.txt"
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)
Write-Host "[packaging] Verified binaries and wrote initial $sumsPath"

if (-not $SkipZip) {
    $zipName = "Velvet-$Version-win64-portable.zip"
    $zipPath = Join-Path $DistDir $zipName
    $stageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("velvet_portable_" + [System.Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
    try {
        foreach ($path in $verifiedPaths) {
            Copy-Item -Path $path -Destination $stageDir -Force
        }
        $assetsDir = Join-Path $DistDir "assets"
        if (Test-Path $assetsDir) {
            Copy-Item -Path $assetsDir -Destination (Join-Path $stageDir "assets") -Recurse -Force
        }
        if (Test-Path $zipPath) {
            Remove-Item -Force $zipPath
        }
        Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal -Force
    } finally {
        Remove-Item -Path $stageDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    $zipLine = Format-Sha256Line -FilePath $zipPath
    $sumLines.Add($zipLine)
    [System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)
    Write-Host "[packaging] Built portable zip: $zipPath"
}

$issPath = Join-Path $PSScriptRoot "velvet.iss"
$iscc = Find-Iscc -ExplicitPath $IsccPath
if ($null -eq $iscc) {
    $msg = "[packaging] Inno Setup (ISCC.exe) not found; skipping Velvet-Setup-$Version.exe (portable zip + SHA256SUMS.txt generated)."
    if ($RequireInno) {
        throw $msg
    }
    Write-Warning $msg
} else {
    Write-Host "[packaging] Running Inno Setup compiler: $iscc"
    & $iscc "/DMyAppVersion=$Version" $issPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }
    $setupPath = Join-Path $DistDir "Velvet-Setup-$Version.exe"
    if (-not (Test-Path $setupPath)) {
        throw "Expected installer output not found: $setupPath"
    }
    $sumLines.Add((Format-Sha256Line -FilePath $setupPath))
    [System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)
    Write-Host "[packaging] Built installer: $setupPath"
}

Write-Host "[packaging] Updated checksums: $sumsPath"
