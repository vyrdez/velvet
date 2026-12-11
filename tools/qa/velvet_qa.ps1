<#
.SYNOPSIS
Generalized live QA driver for Velvet native builds (`QUALITY_GATES.md` Layer 3).

.DESCRIPTION
Launches `Velvet.exe` with `VELVET_QA_DIR` set, drives keyboard/mouse steps
(`Send-Keys`, `Click-At`, `Wait-Ms`, `Capture`), captures `design-ref\qa\<Milestone>\NN-<Scenario>.png`,
gracefully closes via `WM_CLOSE` (falling back to `Kill`), diffs `%APPDATA%\Velvet\metrics.jsonl`,
and filters new `ERROR`/`panic` lines from `velvet.log`.
#>
[CmdletBinding()]
param(
    [string]$Milestone = "M5",
    [string]$Scenario = "smoke",
    [int]$Index = 1,
    [string]$ExePath = "",
    [string]$WorkingDir = "",
    [string]$OutDir = "",
    [string[]]$Steps = @(),
    [string]$StepsFile = "",
    [ValidateSet("Auto", "PrintWindow", "CopyFromScreen", "F12")]
    [string]$CaptureMethod = "Auto",
    [int]$LaunchWaitMs = 2500,
    [switch]$NoLaunch,
    [switch]$FailOnError
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

if (-not ("VelvetQaWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class VelvetQaWin32 {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT {
        public int X;
        public int Y;
    }

    public const uint WM_CLOSE = 0x0010;
    public const uint PW_RENDERFULLCONTENT = 0x00000002;
    public const int SW_RESTORE = 9;
    public const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    public const uint MOUSEEVENTF_LEFTUP = 0x0004;

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int X, int Y);

    [DllImport("user32.dll")]
    public static extern void mouse_event(uint dwFlags, int dx, int dy, uint dwData, UIntPtr dwExtraInfo);
}
"@
}

$script:QaState = @{
    Process       = $null
    Hwnd          = [IntPtr]::Zero
    OutDir        = ""
    CaptureIndex  = $Index
    CaptureMethod = $CaptureMethod
}

function Resolve-RepoRoot {
    $here = Split-Path -Parent $PSScriptRoot
    $candidate = Split-Path -Parent $here
    if (Test-Path (Join-Path $candidate "Cargo.toml")) {
        return $candidate
    }
    if (Test-Path "D:\AI\velvet\Cargo.toml") {
        return "D:\AI\velvet"
    }
    return (Get-Location).Path
}

function Resolve-VelvetWindow {
    param([int]$TimeoutMs = 15000)

    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $deadline) {
        if ($null -ne $script:QaState.Process) {
            if ($script:QaState.Process.HasExited) {
                throw "Velvet.exe exited unexpectedly with code $($script:QaState.Process.ExitCode)"
            }
            $script:QaState.Process.Refresh()
            $h = $script:QaState.Process.MainWindowHandle
            if ($h -ne [IntPtr]::Zero) {
                $script:QaState.Hwnd = $h
                return $h
            }
        } else {
            $proc = Get-Process -Name "Velvet", "velvet" -ErrorAction SilentlyContinue |
                Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } |
                Select-Object -First 1
            if ($null -ne $proc) {
                $script:QaState.Process = $proc
                $script:QaState.Hwnd = $proc.MainWindowHandle
                return $proc.MainWindowHandle
            }
        }
        Start-Sleep -Milliseconds 150
    }
    throw "Timed out waiting for Velvet main window handle"
}

function Focus-VelvetWindow {
    $hwnd = $script:QaState.Hwnd
    if ($hwnd -eq [IntPtr]::Zero) {
        $hwnd = Resolve-VelvetWindow
    }
    if ([VelvetQaWin32]::IsIconic($hwnd)) {
        [void][VelvetQaWin32]::ShowWindow($hwnd, [VelvetQaWin32]::SW_RESTORE)
    }
    [void][VelvetQaWin32]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 80
    return $hwnd
}

function Wait-Ms {
    param([Parameter(Mandatory = $true)][int]$Ms)
    if ($Ms -gt 0) {
        Start-Sleep -Milliseconds $Ms
    }
}

function Send-Keys {
    param(
        [Parameter(Mandatory = $true)][string]$Keys,
        [int]$DelayMs = 180
    )
    [void](Focus-VelvetWindow)
    [System.Windows.Forms.SendKeys]::SendWait($Keys)
    Wait-Ms -Ms $DelayMs
}

function Click-At {
    param(
        [Parameter(Mandatory = $true)][double]$X,
        [Parameter(Mandatory = $true)][double]$Y,
        [int]$DelayMs = 180
    )
    $hwnd = Focus-VelvetWindow
    $client = New-Object VelvetQaWin32+RECT
    [void][VelvetQaWin32]::GetClientRect($hwnd, [ref]$client)
    $cw = [Math]::Max(1, $client.Right - $client.Left)
    $ch = [Math]::Max(1, $client.Bottom - $client.Top)

    $px = if ($X -ge 0.0 -and $X -le 1.0) { [int][Math]::Round($cw * $X) } else { [int][Math]::Round($X) }
    $py = if ($Y -ge 0.0 -and $Y -le 1.0) { [int][Math]::Round($ch * $Y) } else { [int][Math]::Round($Y) }

    $pt = New-Object VelvetQaWin32+POINT
    $pt.X = $px
    $pt.Y = $py
    [void][VelvetQaWin32]::ClientToScreen($hwnd, [ref]$pt)

    [void][VelvetQaWin32]::SetCursorPos($pt.X, $pt.Y)
    Start-Sleep -Milliseconds 40
    [VelvetQaWin32]::mouse_event([VelvetQaWin32]::MOUSEEVENTF_LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 35
    [VelvetQaWin32]::mouse_event([VelvetQaWin32]::MOUSEEVENTF_LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
    Wait-Ms -Ms $DelayMs
}

function Test-BitmapHasContent {
    param([System.Drawing.Bitmap]$Bitmap)
    $stepX = [Math]::Max(1, [int]($Bitmap.Width / 8))
    $stepY = [Math]::Max(1, [int]($Bitmap.Height / 8))
    for ($y = $stepY; $y -lt $Bitmap.Height; $y += $stepY) {
        for ($x = $stepX; $x -lt $Bitmap.Width; $x += $stepX) {
            $p = $Bitmap.GetPixel($x, $y)
            if (($p.R + $p.G + $p.B) -gt 12) {
                return $true
            }
        }
    }
    return $false
}

function Save-BitmapFromWindow {
    param(
        [IntPtr]$Hwnd,
        [string]$DestPath,
        [string]$Method
    )
    $rect = New-Object VelvetQaWin32+RECT
    [void][VelvetQaWin32]::GetWindowRect($Hwnd, [ref]$rect)
    $w = [Math]::Max(1, $rect.Right - $rect.Left)
    $h = [Math]::Max(1, $rect.Bottom - $rect.Top)

    if ($Method -eq "Auto" -or $Method -eq "PrintWindow") {
        $bmp = New-Object System.Drawing.Bitmap($w, $h)
        $gfx = [System.Drawing.Graphics]::FromImage($bmp)
        $ok = $false
        try {
            $hdc = $gfx.GetHdc()
            try {
                $ok = [VelvetQaWin32]::PrintWindow($Hwnd, $hdc, [VelvetQaWin32]::PW_RENDERFULLCONTENT)
            } finally {
                $gfx.ReleaseHdc($hdc)
            }
            if ($ok -and ($Method -eq "PrintWindow" -or (Test-BitmapHasContent -Bitmap $bmp))) {
                $bmp.Save($DestPath, [System.Drawing.Imaging.ImageFormat]::Png)
                return $true
            }
        } finally {
            $gfx.Dispose()
            $bmp.Dispose()
        }
        if ($Method -eq "PrintWindow") {
            throw "PrintWindow failed for $DestPath"
        }
    }

    # CopyFromScreen fallback (reliable for GPU-rendered OpenGL swapchains)
    [void](Focus-VelvetWindow)
    Start-Sleep -Milliseconds 120
    [void][VelvetQaWin32]::GetWindowRect($Hwnd, [ref]$rect)
    $w = [Math]::Max(1, $rect.Right - $rect.Left)
    $h = [Math]::Max(1, $rect.Bottom - $rect.Top)
    $screenBmp = New-Object System.Drawing.Bitmap($w, $h)
    $screenGfx = [System.Drawing.Graphics]::FromImage($screenBmp)
    try {
        $screenGfx.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
        $screenBmp.Save($DestPath, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $screenGfx.Dispose()
        $screenBmp.Dispose()
    }
    return $true
}

function Capture {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$Method = $script:QaState.CaptureMethod
    )
    if ([string]::IsNullOrWhiteSpace($script:QaState.OutDir)) {
        throw "OutDir is not initialized"
    }
    New-Item -ItemType Directory -Force -Path $script:QaState.OutDir | Out-Null

    $cleanName = ($Name -replace '[^a-zA-Z0-9_-]', '-').Trim('-')
    if ([string]::IsNullOrWhiteSpace($cleanName)) {
        $cleanName = "capture"
    }
    $fileName = if ($cleanName -match '^\d{2}-') {
        "$cleanName.png"
    } else {
        $n = "{0:D2}" -f $script:QaState.CaptureIndex
        $script:QaState.CaptureIndex++
        "$n-$cleanName.png"
    }
    $destPath = Join-Path $script:QaState.OutDir $fileName
    $hwnd = Focus-VelvetWindow

    if ($Method -eq "F12" -and -not [string]::IsNullOrWhiteSpace($env:VELVET_QA_DIR)) {
        $before = @(Get-ChildItem -Path $env:VELVET_QA_DIR -Filter "*.png" -ErrorAction SilentlyContinue |
            Select-Object -ExpandProperty FullName)
        Send-Keys -Keys "{F12}" -DelayMs 300
        $deadline = (Get-Date).AddMilliseconds(1500)
        $created = $null
        while ((Get-Date) -lt $deadline) {
            $created = Get-ChildItem -Path $env:VELVET_QA_DIR -Filter "*.png" -ErrorAction SilentlyContinue |
                Where-Object { $before -notcontains $_.FullName } |
                Sort-Object LastWriteTimeUtc -Descending |
                Select-Object -First 1
            if ($null -ne $created) { break }
            Start-Sleep -Milliseconds 100
        }
        if ($null -ne $created) {
            if ($created.FullName -ne $destPath) {
                Move-Item -Path $created.FullName -Destination $destPath -Force
            }
            Write-Host "[QA] Captured (F12): $destPath"
            return $destPath
        }
    }

    [void](Save-BitmapFromWindow -Hwnd $hwnd -DestPath $destPath -Method $Method)
    Write-Host "[QA] Captured ($Method): $destPath"
    return $destPath
}

function Invoke-QaStep {
    param([string]$StepSpec)
    $trimmed = $StepSpec.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed) -or $trimmed.StartsWith("#")) {
        return
    }
    $parts = $trimmed.Split(":", 2)
    $op = $parts[0].Trim()
    $arg = if ($parts.Length -gt 1) { $parts[1].Trim() } else { "" }

    switch ($op) {
        "Wait-Ms"   { Wait-Ms -Ms ([int]$arg) }
        "Send-Keys" { Send-Keys -Keys $arg }
        "Click-At"  {
            $xy = $arg.Split(",")
            if ($xy.Length -ne 2) { throw "Click-At expects 'x,y', got '$arg'" }
            Click-At -X ([double]$xy[0].Trim()) -Y ([double]$xy[1].Trim())
        }
        "Capture"   {
            $capName = if ([string]::IsNullOrWhiteSpace($arg)) { $Scenario } else { $arg }
            [void](Capture -Name $capName)
        }
        default { throw "Unknown QA step '$op' (expected Wait-Ms, Send-Keys, Click-At, Capture)" }
    }
}

function Stop-VelvetProcess {
    $proc = $script:QaState.Process
    if ($null -eq $proc) {
        return
    }
    try {
        $proc.Refresh()
        if ($proc.HasExited) {
            return
        }
        $hwnd = $proc.MainWindowHandle
        if ($hwnd -ne [IntPtr]::Zero) {
            [void][VelvetQaWin32]::PostMessage($hwnd, [VelvetQaWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
            if ($proc.WaitForExit(3000)) {
                return
            }
        }
        if (-not $proc.HasExited) {
            $proc.Kill()
            [void]$proc.WaitForExit(2000)
            Write-Host "[QA] Fallback Kill() applied to Velvet PID $($proc.Id)"
        }
    } catch {
        Write-Warning "[QA] Cleanup error: $_"
    }
}

function Get-LineCount {
    param([string]$Path)
    if (Test-Path $Path) {
        return @(Get-Content -Path $Path -ErrorAction SilentlyContinue).Count
    }
    return 0
}

if ($MyInvocation.InvocationName -eq ".") {
    # Dot-sourced mode: helpers (Send-Keys, Click-At, Wait-Ms, Capture) ready for caller scripts.
    return
}

$repoRoot = Resolve-RepoRoot
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $repoRoot "dist\Velvet.exe"
    if (-not (Test-Path $ExePath)) {
        $ExePath = "D:\AI\velvet\dist\Velvet.exe"
    }
}
if ([string]::IsNullOrWhiteSpace($WorkingDir)) {
    $WorkingDir = Split-Path -Parent $ExePath
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path (Join-Path (Join-Path $repoRoot "design-ref") "qa") $Milestone
}
$script:QaState.OutDir = $OutDir
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$metricsPath = Join-Path $env:APPDATA "Velvet\metrics.jsonl"
$logPaths = @(
    (Join-Path $env:APPDATA "Velvet\velvet.log"),
    (Join-Path $repoRoot "velvet.log")
) | Select-Object -Unique

$metricsBefore = Get-LineCount -Path $metricsPath
$logsBefore = @{}
foreach ($lp in $logPaths) {
    $logsBefore[$lp] = Get-LineCount -Path $lp
}

$allSteps = [System.Collections.Generic.List[string]]::new()
if (-not [string]::IsNullOrWhiteSpace($StepsFile)) {
    $rawFile = Get-Content -Path $StepsFile -Raw
    if ($StepsFile.EndsWith(".json", [System.StringComparison]::OrdinalIgnoreCase)) {
        foreach ($item in (ConvertFrom-Json -InputObject $rawFile)) {
            $allSteps.Add([string]$item)
        }
    } else {
        foreach ($line in ($rawFile -split "`r?`n")) {
            $allSteps.Add($line)
        }
    }
}
foreach ($s in $Steps) {
    $allSteps.Add($s)
}
if ($allSteps.Count -eq 0) {
    $allSteps.Add("Wait-Ms:$LaunchWaitMs")
    $allSteps.Add("Capture:$Scenario")
}

$prevQaEnv = $env:VELVET_QA_DIR
$env:VELVET_QA_DIR = $OutDir

try {
    if (-not $NoLaunch) {
        if (-not (Test-Path $ExePath)) {
            throw "Velvet executable not found at $ExePath"
        }
        Get-Process -Name "Velvet", "velvet" -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 200
        $script:QaState.Process = Start-Process -FilePath $ExePath -WorkingDirectory $WorkingDir -PassThru
    }
    [void](Resolve-VelvetWindow -TimeoutMs 15000)

    foreach ($step in $allSteps) {
        Invoke-QaStep -StepSpec $step
    }
} finally {
    if (-not $NoLaunch) {
        Stop-VelvetProcess
    }
    if ($null -eq $prevQaEnv) {
        Remove-Item Env:VELVET_QA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:VELVET_QA_DIR = $prevQaEnv
    }
}

Write-Host "[QA] --- New metrics.jsonl lines ---"
if (Test-Path $metricsPath) {
    $newMetrics = @(Get-Content -Path $metricsPath -ErrorAction SilentlyContinue | Select-Object -Skip $metricsBefore)
    if ($newMetrics.Count -eq 0) {
        Write-Host "(none)"
    } else {
        $newMetrics | ForEach-Object { Write-Host $_ }
    }
} else {
    Write-Host "(metrics.jsonl not found at $metricsPath)"
}

Write-Host "[QA] --- Filtered velvet.log ERROR/panic lines ---"
$panicFound = $false
$errorFound = $false
foreach ($lp in $logPaths) {
    if (-not (Test-Path $lp)) { continue }
    $skip = $logsBefore[$lp]
    $newLines = @(Get-Content -Path $lp -ErrorAction SilentlyContinue | Select-Object -Skip $skip)
    if ($newLines.Count -eq 0) { continue }
    $hits = @($newLines | Select-String -Pattern "ERROR|panic|PANIC")
    foreach ($hit in $hits) {
        Write-Host "${lp}: $($hit.Line)"
        if ($hit.Line -match "panic|PANIC") { $panicFound = $true }
        if ($hit.Line -match "ERROR") { $errorFound = $true }
    }
}
if (-not $panicFound -and -not $errorFound) {
    Write-Host "(none)"
}

if ($panicFound -or ($FailOnError -and $errorFound)) {
    exit 1
}
