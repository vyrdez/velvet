param(
    [string]$Abi = "arm64-v8a",
    [string]$NdkPath = "",
    [string]$LibmpvRelease = "v1.1.7"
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
    }
}
if (-not $NdkPath -or -not (Test-Path $NdkPath)) {
    throw "Android NDK not found. Set ANDROID_NDK_HOME or pass -NdkPath."
}
$env:ANDROID_NDK_HOME = $NdkPath

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $version) { throw "Could not read workspace version from Cargo.toml" }

Write-Host "Building Velvet v$version Android APK ($Abi)..."

# 1. Fetch prebuilt libmpv.so if not already present
$jniAbiDir = Join-Path $RepoRoot "apps\android\app\src\main\jniLibs\$Abi"
New-Item -ItemType Directory -Force -Path $jniAbiDir | Out-Null
$libmpvDest = Join-Path $jniAbiDir "libmpv.so"
if (-not (Test-Path $libmpvDest)) {
    $cacheDir = Join-Path $env:TEMP "velvet-android-deps"
    New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
    $jar = Join-Path $cacheDir "default-$Abi.jar"
    if (-not (Test-Path $jar)) {
        $url = "https://github.com/media-kit/libmpv-android-video-build/releases/download/$LibmpvRelease/default-$Abi.jar"
        Write-Host "Downloading $url ..."
        curl.exe -fsSL -L -o $jar $url
    }
    $extractDir = Join-Path $cacheDir "extract-$Abi"
    if (Test-Path $extractDir) { Remove-Item -Recurse -Force $extractDir }
    Expand-Archive -Path $jar -DestinationPath $extractDir -Force
    $mpvSo = Get-ChildItem -Path $extractDir -Recurse -Filter "libmpv.so" | Select-Object -First 1
    if (-not $mpvSo) { throw "libmpv.so not found inside $jar" }
    Copy-Item -Force $mpvSo.FullName $libmpvDest
}

# 2. Ensure launcher icon assets exist (adaptive black background + foreground)
$iconDir = Join-Path $RepoRoot "apps\android\app\src\main\res\mipmap-xxxhdpi"
if (-not (Test-Path (Join-Path $iconDir "ic_launcher.png"))) {
    New-Item -ItemType Directory -Force -Path $iconDir | Out-Null
    Copy-Item -Force (Join-Path $RepoRoot "crates\velvet-native\assets\icon.png") (Join-Path $iconDir "ic_launcher.png")
}

# 3. Build Rust cdylib (libvelvet.so)
cargo ndk -t $Abi -P 26 -o "apps\android\app\src\main\jniLibs" build --release -p velvet-native --lib
if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed with exit code $LASTEXITCODE" }

# 4. Assemble signed release APK
Push-Location (Join-Path $RepoRoot "apps\android")
try {
    & ".\gradlew.bat" assembleRelease "-PabiFilter=$Abi" --no-daemon
    if ($LASTEXITCODE -ne 0) { throw "Gradle assembleRelease failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

# 5. Copy APK and write SHA256
$apkSrc = Join-Path $RepoRoot "apps\android\app\build\outputs\apk\release\app-release.apk"
if (-not (Test-Path $apkSrc)) {
    throw "Expected APK not found at $apkSrc"
}
$distDir = Join-Path $RepoRoot "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
$abiTag = if ($Abi -eq "arm64-v8a") { "arm64" } else { $Abi }
$apkName = "Velvet-$version-android-$abiTag.apk"
$apkDst = Join-Path $distDir $apkName
Copy-Item -Force $apkSrc $apkDst

$hash = (Get-FileHash -Path $apkDst -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $apkName" | Set-Content -Path "$apkDst.sha256" -Encoding ASCII -NoNewline

$sizeMb = [math]::Round((Get-Item $apkDst).Length / 1MB, 2)
Write-Host "Built: $apkDst ($sizeMb MB)"
Write-Host "SHA256: $hash"
