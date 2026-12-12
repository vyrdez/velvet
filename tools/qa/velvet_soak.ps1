<#
.SYNOPSIS
Configurable long-run soak QA harness for Velvet.exe (`-Minutes 480` default or `-Minutes 2` smoke).

.DESCRIPTION
Launches Velvet.exe with `VELVET_QA_DIR`, cycles browse -> detail -> player -> seek -> settings -> browse
via `.qa_cmd`, periodically samples `%APPDATA%\Velvet\metrics.jsonl` `ram_rss` (with process RSS fallback),
verifies `%TEMP%\velvet-cache` cleanup after exit, and fails on crashes or new `ERROR`/`panic` lines in `velvet.log`.
#>
[CmdletBinding()]
param(
    [int]$Minutes = 480,
    [int]$CyclePauseMs = 1500,
    [int]$SampleIntervalSecs = 15,
    [string]$ExePath = "",
    [string]$WorkingDir = "",
    [string]$QaDir = "",
    [double]$MaxRamGrowthMb = 250.0,
    [switch]$NoLaunch,
    [switch]$AllowErrors
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not ("VelvetSoakWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class VelvetSoakWin32 {
    public const uint WM_CLOSE = 0x0010;
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    public static IntPtr FindVelvetWindow(int targetPid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, _) => {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if ((targetPid <= 0 || pid == (uint)targetPid) && IsWindowVisible(h)) {
                var sb = new StringBuilder(256);
                GetWindowText(h, sb, 256);
                if (sb.ToString() == "Velvet") {
                    found = h;
                    return false;
                }
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@
}

function Resolve-RepoRoot {
    $qaParent = Split-Path -Parent $PSScriptRoot
    $candidate = Split-Path -Parent $qaParent
    if (Test-Path (Join-Path $candidate "Cargo.toml")) {
        return $candidate
    }
    return (Get-Location).Path
}

function Get-LineCount {
    param([string]$Path)
    if (Test-Path $Path) {
        return @(Get-Content -Path $Path -ErrorAction SilentlyContinue).Count
    }
    return 0
}

function Send-QaCmd {
    param(
        [Parameter(Mandatory = $true)][string]$Dir,
        [Parameter(Mandatory = $true)][string]$Command,
        [int]$DelayMs = 250
    )
    $cmdFile = Join-Path $Dir ".qa_cmd"
    [System.IO.File]::WriteAllText($cmdFile, $Command, [System.Text.UTF8Encoding]::new($false))
    $deadline = (Get-Date).AddMilliseconds(2500)
    while ((Test-Path $cmdFile) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 60
    }
    if ($DelayMs -gt 0) {
        Start-Sleep -Milliseconds $DelayMs
    }
}

function Stop-SoakProcess {
    param([System.Diagnostics.Process]$Process)
    if ($null -eq $Process) { return }
    try {
        $Process.Refresh()
        if ($Process.HasExited) { return }
        $hwnd = [VelvetSoakWin32]::FindVelvetWindow($Process.Id)
        if ($hwnd -ne [IntPtr]::Zero) {
            [void][VelvetSoakWin32]::PostMessage($hwnd, [VelvetSoakWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
            if ($Process.WaitForExit(5000)) { return }
        }
        if (-not $Process.HasExited) {
            $Process.Kill()
            [void]$Process.WaitForExit(3000)
            Write-Warning "[SOAK] Fallback Kill() applied to PID $($Process.Id)"
        }
    } catch {
        Write-Warning "[SOAK] Process shutdown warning: $_"
    }
}

function Read-RamMetricsAfter {
    param([string]$MetricsPath, [int]$SkipLines)
    $samples = [System.Collections.Generic.List[double]]::new()
    if (-not (Test-Path $MetricsPath)) { return $samples }
    $lines = @(Get-Content -Path $MetricsPath -ErrorAction SilentlyContinue | Select-Object -Skip $SkipLines)
    foreach ($line in $lines) {
        if ($line -match '"event"\s*:\s*"ram_rss"') {
            try {
                $obj = $line | ConvertFrom-Json
                if ($null -ne $obj.rss_mb) {
                    $samples.Add([double]$obj.rss_mb)
                }
            } catch { }
        }
    }
    return $samples
}

function Get-TempCacheStats {
    param([string]$CachePath)
    if (-not (Test-Path $CachePath)) {
        return [pscustomobject]@{ Exists = $false; FileCount = 0; TotalBytes = 0 }
    }
    $files = @(Get-ChildItem -Path $CachePath -Recurse -File -ErrorAction SilentlyContinue)
    $bytes = ($files | Measure-Object -Property Length -Sum).Sum
    if ($null -eq $bytes) { $bytes = 0 }
    return [pscustomobject]@{ Exists = $true; FileCount = $files.Count; TotalBytes = [int64]$bytes }
}

if ($Minutes -lt 1) {
    throw "-Minutes must be >= 1"
}

$repoRoot = Resolve-RepoRoot
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $repoRoot "dist\Velvet.exe"
}
if ([string]::IsNullOrWhiteSpace($WorkingDir)) {
    $WorkingDir = Split-Path -Parent $ExePath
}
if ([string]::IsNullOrWhiteSpace($QaDir)) {
    $QaDir = Join-Path $repoRoot "design-ref\qa\soak"
}
New-Item -ItemType Directory -Force -Path $QaDir | Out-Null

$metricsPath = Join-Path $env:APPDATA "Velvet\metrics.jsonl"
$tempCachePath = Join-Path $env:TEMP "velvet-cache"
$logPaths = @(
    (Join-Path $env:APPDATA "Velvet\velvet.log"),
    (Join-Path $repoRoot "velvet.log")
) | Select-Object -Unique

$metricsBefore = Get-LineCount -Path $metricsPath
$logsBefore = @{}
foreach ($lp in $logPaths) {
    $logsBefore[$lp] = Get-LineCount -Path $lp
}

$prevQaDir = $env:VELVET_QA_DIR
$env:VELVET_QA_DIR = $QaDir
$proc = $null
$ramSamples = [System.Collections.Generic.List[double]]::new()
$cyclesCompleted = 0
$crashed = $false
$crashReason = ""

try {
    if (-not $NoLaunch) {
        if (-not (Test-Path $ExePath)) {
            throw "Velvet executable not found at $ExePath"
        }
        Get-Process -Name "Velvet", "velvet" -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 300
        $proc = Start-Process -FilePath $ExePath -WorkingDirectory $WorkingDir -PassThru
    } else {
        $proc = Get-Process -Name "Velvet", "velvet" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($null -eq $proc) {
            throw "-NoLaunch passed but no running Velvet process found"
        }
    }

    $hwndDeadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $hwndDeadline) {
        $proc.Refresh()
        if ($proc.HasExited) {
            throw "Velvet.exe exited during startup with code $($proc.ExitCode)"
        }
        if ([VelvetSoakWin32]::FindVelvetWindow($proc.Id) -ne [IntPtr]::Zero) {
            break
        }
        Start-Sleep -Milliseconds 150
    }

    Write-Host "[SOAK] Started PID $($proc.Id) for $Minutes minute(s) (QaDir=$QaDir)"
    $endTime = (Get-Date).AddMinutes($Minutes)
    $nextSampleAt = Get-Date
    $commands = @(
        "open_profile_picker",
        "open_settings",
        "close_settings",
        "play_first_movie",
        "osd_wake",
        "drawer:Stats",
        "shortcut:SeekRight",
        "drawer:None",
        "osd_hide",
        "open_settings",
        "close_settings"
    )

    while ((Get-Date) -lt $endTime) {
        foreach ($cmd in $commands) {
            if ((Get-Date) -ge $endTime) { break }
            $proc.Refresh()
            if ($proc.HasExited) {
                $crashed = $true
                $crashReason = "Velvet.exe exited unexpectedly mid-soak with code $($proc.ExitCode)"
                break
            }
            Send-QaCmd -Dir $QaDir -Command $cmd -DelayMs $CyclePauseMs

            if ((Get-Date) -ge $nextSampleAt) {
                $nextSampleAt = (Get-Date).AddSeconds($SampleIntervalSecs)
                $jsonlRss = @(Read-RamMetricsAfter -MetricsPath $metricsPath -SkipLines $metricsBefore)
                if ($jsonlRss.Count -gt 0) {
                    $latestRss = $jsonlRss[$jsonlRss.Count - 1]
                } else {
                    $proc.Refresh()
                    $latestRss = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
                }
                $ramSamples.Add($latestRss)
                Write-Host ("[SOAK] cycle={0} rss={1:N1} MB" -f $cyclesCompleted, $latestRss)
            }
        }
        if ($crashed) { break }
        $cyclesCompleted++
    }
} finally {
    if (-not $NoLaunch) {
        Stop-SoakProcess -Process $proc
        Start-Sleep -Milliseconds 600
    }
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $QaDir ".qa_cmd")
    if ($null -eq $prevQaDir) {
        Remove-Item Env:VELVET_QA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:VELVET_QA_DIR = $prevQaDir
    }
}

$jsonlFinal = @(Read-RamMetricsAfter -MetricsPath $metricsPath -SkipLines $metricsBefore)
$effectiveRss = if ($jsonlFinal.Count -gt 0) { $jsonlFinal } else { @($ramSamples) }

$ramSummary = "no samples"
$ramGrowthMb = 0.0
if ($effectiveRss.Count -gt 0) {
    $firstRss = $effectiveRss[0]
    $warmIdx = if ($effectiveRss.Count -ge 4) { 2 } elseif ($effectiveRss.Count -ge 2) { 1 } else { 0 }
    $warmRss = $effectiveRss[$warmIdx]
    $lastRss = $effectiveRss[$effectiveRss.Count - 1]
    $maxRss = ($effectiveRss | Measure-Object -Maximum).Maximum
    $ramGrowthMb = [Math]::Round($lastRss - $warmRss, 2)
    $ramSummary = ("samples={0} first={1:N1}MB warm={2:N1}MB last={3:N1}MB max={4:N1}MB steady_delta={5:N1}MB" -f $effectiveRss.Count, $firstRss, $warmRss, $lastRss, $maxRss, $ramGrowthMb)
}

$cacheStats = Get-TempCacheStats -CachePath $tempCachePath
Write-Host "[SOAK] Cycles completed: $cyclesCompleted"
Write-Host "[SOAK] RAM ($metricsPath): $ramSummary"
Write-Host ("[SOAK] Cache (%TEMP%\velvet-cache): exists={0} files={1} bytes={2}" -f $cacheStats.Exists, $cacheStats.FileCount, $cacheStats.TotalBytes)

$panicFound = $false
$errorFound = $false
foreach ($lp in $logPaths) {
    if (-not (Test-Path $lp)) { continue }
    $skip = $logsBefore[$lp]
    $newLines = @(Get-Content -Path $lp -ErrorAction SilentlyContinue | Select-Object -Skip $skip)
    if ($newLines.Count -eq 0) { continue }
    $hits = @($newLines | Select-String -Pattern "\bERROR\b|panic|PANIC")
    foreach ($hit in $hits) {
        Write-Host "[SOAK] LOG HIT (${lp}): $($hit.Line)"
        if ($hit.Line -match "panic|PANIC") { $panicFound = $true }
        if ($hit.Line -match "\bERROR\b") { $errorFound = $true }
    }
}

$ramExceeded = ($MaxRamGrowthMb -gt 0) -and ($ramGrowthMb -gt $MaxRamGrowthMb)
if ($ramExceeded) {
    Write-Warning "[SOAK] RAM growth ${ramGrowthMb} MB exceeded threshold ${MaxRamGrowthMb} MB"
}

if ($crashed) {
    Write-Error $crashReason
    exit 1
}
if ($panicFound -or ($errorFound -and -not $AllowErrors) -or $ramExceeded) {
    exit 1
}

Write-Host "[SOAK] PASS"
