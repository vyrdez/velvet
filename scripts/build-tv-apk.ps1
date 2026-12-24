param(
    [ValidateSet("x86_64", "arm64-v8a", "both")]
    [string]$Abi = "both",
    [switch]$Release,
    [string]$NdkPath = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $RepoRoot

if (-not $NdkPath) {
    if ($env:ANDROID_NDK_HOME) {
        $NdkPath = $env:ANDROID_NDK_HOME
    } elseif ($env:ANDROID_HOME) {
        $ndkRoot = Join-Path $env:ANDROID_HOME "ndk"
        $latest = Get-ChildItem -Path $ndkRoot -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
        if ($latest) { $NdkPath = $latest.FullName }
    } elseif ($env:LOCALAPPDATA) {
        $ndkRoot = Join-Path $env:LOCALAPPDATA "Android\Sdk\ndk"
        $latest = Get-ChildItem -Path $ndkRoot -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
        if ($latest) { $NdkPath = $latest.FullName }
    }
}
if (-not $NdkPath -or -not (Test-Path $NdkPath)) {
    throw "Android NDK not found. Set ANDROID_NDK_HOME or pass -NdkPath."
}
$env:ANDROID_NDK_HOME = $NdkPath

# Load TMDB_API_KEY from repo .env if not already set
if (-not $env:TMDB_API_KEY) {
    $envFile = Join-Path $RepoRoot ".env"
    if (Test-Path $envFile) {
        $match = Select-String -Path $envFile -Pattern '^\s*TMDB_API_KEY\s*=\s*(.+?)\s*$' | Select-Object -First 1
        if ($match) {
            $env:TMDB_API_KEY = $match.Matches.Groups[1].Value.Trim('"').Trim("'")
        }
    }
}

$abis = if ($Abi -eq "both") { @("x86_64", "arm64-v8a") } else { @($Abi) }
$jniOut = Join-Path $RepoRoot "apps\tv\app\src\main\jniLibs"
New-Item -ItemType Directory -Force -Path $jniOut | Out-Null

foreach ($targetAbi in $abis) {
    Write-Host "Building libvelvet_core.so ($targetAbi)..."
    cargo ndk -t $targetAbi -P 26 -o $jniOut build --release -p velvet-tv-jni
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk ($targetAbi) failed with exit code $LASTEXITCODE" }
}

$gradleTask = if ($Release) { "assembleRelease" } else { "assembleDebug" }
$gradleArgs = @($gradleTask, "-PabiFilter=$Abi", "--console=plain", "-q", "--no-daemon")
if ($env:TMDB_API_KEY) {
    $gradleArgs += "-PTMDB_API_KEY=$($env:TMDB_API_KEY)"
}

Push-Location (Join-Path $RepoRoot "apps\tv")
try {
    Write-Host "Running Gradle $gradleTask ($Abi)..."
    & ".\gradlew.bat" @gradleArgs
    if ($LASTEXITCODE -ne 0) { throw "Gradle $gradleTask failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$variant = if ($Release) { "release" } else { "debug" }
$apkSrc = Join-Path $RepoRoot "apps\tv\app\build\outputs\apk\$variant\app-$variant.apk"
if (-not (Test-Path $apkSrc)) {
    throw "Expected APK not found at $apkSrc"
}
$sizeMb = [math]::Round((Get-Item $apkSrc).Length / 1MB, 2)
Write-Host "Built: $apkSrc ($sizeMb MB)"
