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
    public const uint KEYEVENTF_KEYUP = 0x0002;
    public const uint KEYEVENTF_EXTENDEDKEY = 0x0001;

    [DllImport("user32.dll")]
    public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

    public static void SendVk(byte vk, bool shift, bool ctrl, bool ext) {
        if (ctrl)  keybd_event(0x11, 0, 0, UIntPtr.Zero);
        if (shift) keybd_event(0x10, 0, 0, UIntPtr.Zero);
        uint downFlags = ext ? KEYEVENTF_EXTENDEDKEY : 0;
        uint upFlags = KEYEVENTF_KEYUP | (ext ? KEYEVENTF_EXTENDEDKEY : 0);
        keybd_event(vk, 0, downFlags, UIntPtr.Zero);
        System.Threading.Thread.Sleep(35);
        keybd_event(vk, 0, upFlags, UIntPtr.Zero);
        if (shift) keybd_event(0x10, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
        if (ctrl)  keybd_event(0x11, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
    }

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

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    public static IntPtr FindVelvetWindow(int targetPid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, _) => {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if ((targetPid <= 0 || pid == (uint)targetPid) && IsWindowVisible(h)) {
                var sb = new System.Text.StringBuilder(256);
                GetWindowText(h, sb, 256);
                RECT r;
                GetWindowRect(h, out r);
                if (sb.ToString() == "Velvet" && (r.Right - r.Left) >= 400) {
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
            $h = [VelvetQaWin32]::FindVelvetWindow($script:QaState.Process.Id)
            if ($h -ne [IntPtr]::Zero) {
                $script:QaState.Hwnd = $h
                return $h
            }
        } else {
            $h = [VelvetQaWin32]::FindVelvetWindow(0)
            if ($h -ne [IntPtr]::Zero) {
                $script:QaState.Hwnd = $h
                return $h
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
    $t = $Keys.Trim()
    $ctrl = $false
    $shift = $false
    while ($t.StartsWith("^") -or $t.StartsWith("+")) {
        if ($t.StartsWith("^")) { $ctrl = $true; $t = $t.Substring(1) }
        if ($t.StartsWith("+")) { $shift = $true; $t = $t.Substring(1) }
    }
    $vk = 0
    $ext = $false
    switch -Exact ($t) {
        "{F12}"       { $vk = 0x7B }
        "{RIGHT}"     { $vk = 0x27; $ext = $true }
        "{LEFT}"      { $vk = 0x25; $ext = $true }
        "{UP}"        { $vk = 0x26; $ext = $true }
        "{DOWN}"      { $vk = 0x28; $ext = $true }
        "{ESC}"       { $vk = 0x1B }
        "{ENTER}"     { $vk = 0x0D }
        "{SPACE}"     { $vk = 0x20 }
        "{BACKSPACE}" { $vk = 0x08 }
        "?"           { $vk = 0xBF; $shift = $true }
        "/"           { $vk = 0xBF }
        "["           { $vk = 0xDB }
        "]"           { $vk = 0xDD }
        ","           { $vk = 0xBC }
        "."           { $vk = 0xBE }
        default {
            if ($t.Length -eq 1) {
                $c = [char]::ToUpperInvariant($t[0])
                if ($c -ge 'A' -and $c -le 'Z') {
                    if ($t[0] -cmatch '[A-Z]') { $shift = $true }
                    $vk = [int]$c
                } elseif ($c -ge '0' -and $c -le '9') {
                    $vk = [int]$c
                }
            }
        }
    }
    if ($vk -ne 0) {
        [VelvetQaWin32]::SendVk([byte]$vk, $shift, $ctrl, $ext)
    } else {
        throw "Unsupported key token '$Keys'"
    }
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

function Drag-At {
    param(
        [Parameter(Mandatory = $true)][double]$X1,
        [Parameter(Mandatory = $true)][double]$Y1,
        [Parameter(Mandatory = $true)][double]$X2,
        [Parameter(Mandatory = $true)][double]$Y2,
        [int]$DelayMs = 350
    )
    $hwnd = Focus-VelvetWindow
    $client = New-Object VelvetQaWin32+RECT
    [void][VelvetQaWin32]::GetClientRect($hwnd, [ref]$client)
    $cw = [Math]::Max(1, $client.Right - $client.Left)
    $ch = [Math]::Max(1, $client.Bottom - $client.Top)

    $toScreen = {
        param([double]$rx, [double]$ry)
        $pt = New-Object VelvetQaWin32+POINT
        $pt.X = if ($rx -ge 0.0 -and $rx -le 1.0) { [int][Math]::Round($cw * $rx) } else { [int][Math]::Round($rx) }
        $pt.Y = if ($ry -ge 0.0 -and $ry -le 1.0) { [int][Math]::Round($ch * $ry) } else { [int][Math]::Round($ry) }
        [void][VelvetQaWin32]::ClientToScreen($hwnd, [ref]$pt)
        return $pt
    }

    $p1 = & $toScreen $X1 $Y1
    $p2 = & $toScreen $X2 $Y2
    [void][VelvetQaWin32]::SetCursorPos($p1.X, $p1.Y)
    Start-Sleep -Milliseconds 50
    [VelvetQaWin32]::mouse_event([VelvetQaWin32]::MOUSEEVENTF_LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    for ($step = 1; $step -le 10; $step++) {
        $ix = [int][Math]::Round($p1.X + ($p2.X - $p1.X) * ($step / 10.0))
        $iy = [int][Math]::Round($p1.Y + ($p2.Y - $p1.Y) * ($step / 10.0))
        [void][VelvetQaWin32]::SetCursorPos($ix, $iy)
        Start-Sleep -Milliseconds 25
    }
    [VelvetQaWin32]::mouse_event([VelvetQaWin32]::MOUSEEVENTF_LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
    Wait-Ms -Ms $DelayMs
}

function Test-BitmapHasContent {
    param([System.Drawing.Bitmap]$Bitmap)
    $stepX = [Math]::Max(1, [int]($Bitmap.Width / 8))
    $stepY = [Math]::Max(1, [int]($Bitmap.Height / 8))
    $nonWhite = $false
    $nonBlack = $false
    for ($y = $stepY; $y -lt $Bitmap.Height; $y += $stepY) {
        for ($x = $stepX; $x -lt $Bitmap.Width; $x += $stepX) {
            $p = $Bitmap.GetPixel($x, $y)
            $sum = $p.R + $p.G + $p.B
            if ($sum -gt 12) { $nonBlack = $true }
            if ($sum -lt 755) { $nonWhite = $true }
            if ($nonBlack -and $nonWhite) { return $true }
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

    if ($Method -eq "F12" -or $Method -eq "Auto") {
        $copiedOk = $false
        if ($Method -eq "Auto") {
            try {
                [void](Save-BitmapFromWindow -Hwnd $hwnd -DestPath $destPath -Method "CopyFromScreen")
                $copiedOk = $true
                Write-Host "[QA] Captured (CopyFromScreen): $destPath"
                return $destPath
            } catch {
                # Fall back to internal egui ViewportCommand::Screenshot trigger
            }
        }
        if (-not $copiedOk -and -not [string]::IsNullOrWhiteSpace($env:VELVET_QA_DIR)) {
            if (Test-Path $destPath) {
                Remove-Item -Force -ErrorAction SilentlyContinue $destPath
            }
            $before = @(Get-ChildItem -Path $env:VELVET_QA_DIR -Filter "*.png" -ErrorAction SilentlyContinue |
                Select-Object -ExpandProperty FullName)
            $stem = [System.IO.Path]::GetFileNameWithoutExtension($destPath)
            Qa-Cmd -Command "capture:$stem" -DelayMs 150
            $deadline = (Get-Date).AddMilliseconds(4000)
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
                Write-Host "[QA] Captured (ViewportScreenshot): $destPath"
                return $destPath
            }
        }
    }

    [void](Save-BitmapFromWindow -Hwnd $hwnd -DestPath $destPath -Method $Method)
    Write-Host "[QA] Captured ($Method): $destPath"
    return $destPath
}

function Qa-Cmd {
    param(
        [Parameter(Mandatory = $true)][string]$Command,
        [int]$DelayMs = 200
    )
    if ([string]::IsNullOrWhiteSpace($env:VELVET_QA_DIR)) {
        throw "Qa-Cmd requires VELVET_QA_DIR"
    }
    $cmdFile = Join-Path $env:VELVET_QA_DIR ".qa_cmd"
    [System.IO.File]::WriteAllText($cmdFile, $Command, [System.Text.UTF8Encoding]::new($false))
    $deadline = (Get-Date).AddMilliseconds(2500)
    while ((Test-Path $cmdFile) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 60
    }
    Wait-Ms -Ms $DelayMs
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
        "Drag-At"   {
            $segs = $arg.Split("->")
            if ($segs.Length -ne 2) { throw "Drag-At expects 'x1,y1 -> x2,y2', got '$arg'" }
            $p1 = $segs[0].Split(",")
            $p2 = $segs[1].Split(",")
            if ($p1.Length -ne 2 -or $p2.Length -ne 2) { throw "Drag-At expects 'x1,y1 -> x2,y2', got '$arg'" }
            Drag-At -X1 ([double]$p1[0].Trim()) -Y1 ([double]$p1[1].Trim()) -X2 ([double]$p2[0].Trim()) -Y2 ([double]$p2[1].Trim())
        }
        "Capture"   {
            $capName = if ([string]::IsNullOrWhiteSpace($arg)) { $Scenario } else { $arg }
            [void](Capture -Name $capName)
        }
        "Qa-Cmd"    { Qa-Cmd -Command $arg }
        default { throw "Unknown QA step '$op' (expected Wait-Ms, Send-Keys, Click-At, Drag-At, Qa-Cmd, Capture)" }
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
        $hwnd = $script:QaState.Hwnd
        if ($hwnd -eq [IntPtr]::Zero) {
            $hwnd = [VelvetQaWin32]::FindVelvetWindow($proc.Id)
        }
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
$prevCapEnv = $env:VELVET_QA_CAPTURE_FILE
$env:VELVET_QA_DIR = $OutDir
$env:VELVET_QA_CAPTURE_FILE = Join-Path $OutDir ".qa_capture_trigger"
Remove-Item -Force -ErrorAction SilentlyContinue $env:VELVET_QA_CAPTURE_FILE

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
    Remove-Item -Force -ErrorAction SilentlyContinue $env:VELVET_QA_CAPTURE_FILE
    if ($null -eq $prevQaEnv) {
        Remove-Item Env:VELVET_QA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:VELVET_QA_DIR = $prevQaEnv
    }
    if ($null -eq $prevCapEnv) {
        Remove-Item Env:VELVET_QA_CAPTURE_FILE -ErrorAction SilentlyContinue
    } else {
        $env:VELVET_QA_CAPTURE_FILE = $prevCapEnv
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
