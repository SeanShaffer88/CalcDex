# Windows GUI acceptance for the primary calculator workflow.
#
# This deliberately launches the desktop executable (not the CLI), enables
# Projection through the same settings file the GUI reads, resizes the real
# window to the product minimum, and uses keyboard input to run the Circle
# calculator. The history record is the observable result because egui owns
# one native window rather than exposing child edit controls to UI Automation.
#
# Example:
#   pwsh -NoProfile -File packaging/test-gui-acceptance.ps1 `
#     -ExePath .\target\release\CalcDex.exe

[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;

public static class CalcDexGuiAcceptanceWin32
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool SetWindowPos(
        IntPtr hWnd,
        IntPtr hWndInsertAfter,
        int X,
        int Y,
        int cx,
        int cy,
        uint uFlags);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool GetWindowRect(IntPtr hWnd, out Rect rect);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool GetClientRect(IntPtr hWnd, out Rect rect);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
}
'@

$exe = (Resolve-Path -LiteralPath $ExePath).Path
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "CalcDex executable does not exist: $ExePath"
}

$transcriptPath = Join-Path (Get-Location) 'gui-acceptance-transcript.txt'
$transcriptStarted = $false
try {
    Start-Transcript -Path $transcriptPath -Force | Out-Null
    $transcriptStarted = $true
} catch {
    Write-Warning "Could not start the GUI acceptance transcript: $($_.Exception.Message)"
}
$tempRoot = (Get-Item -LiteralPath $env:TEMP).FullName
$data = Join-Path $tempRoot "calcdex-gui-acceptance-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $data | Out-Null
$oldData = $env:CALCDEX_DATA_DIR
$gui = $null
try {
    $env:CALCDEX_DATA_DIR = $data

    # Configure the persisted GUI setting without changing the executable's
    # calculator/CLI implementation. The following process is only the
    # settings command; the calculation below is made by the GUI window.
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $exe
    $startInfo.Arguments = '--projection on'
    $startInfo.WorkingDirectory = Split-Path -Parent $exe
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $projection = [System.Diagnostics.Process]::Start($startInfo)
    try {
        # Retain the process handle before waiting for a fast command to exit.
        $null = $projection.Handle
        if (-not $projection.WaitForExit(15000)) {
            $projection.Kill()
            throw 'CalcDex did not enable Projection within 15 seconds.'
        }
        if ($projection.ExitCode -ne 0) {
            throw "Could not enable Projection for the GUI acceptance run (exit code $($projection.ExitCode))."
        }
    } finally {
        $projection.Dispose()
    }
    $settings = Join-Path $data 'settings.txt'
    if (-not (Test-Path -LiteralPath $settings -PathType Leaf) -or
        (Get-Content -LiteralPath $settings -Raw) -notmatch '(?m)^projection=on$') {
        throw "Projection was not enabled in the GUI settings file: $settings"
    }

    $gui = Start-Process -FilePath $exe `
        -WorkingDirectory (Split-Path -Parent $exe) `
        -PassThru
    $hwnd = [IntPtr]::Zero
    for ($attempt = 0; $attempt -lt 120; $attempt++) {
        $gui.Refresh()
        if ($gui.MainWindowHandle -ne [IntPtr]::Zero) {
            $hwnd = $gui.MainWindowHandle
            break
        }
        Start-Sleep -Milliseconds 100
    }
    if ($hwnd -eq [IntPtr]::Zero) {
        throw 'CalcDex did not expose a desktop window within 12 seconds.'
    }

    # SWP_NOMOVE | SWP_NOZORDER: retain the runner desktop position while
    # forcing the product's declared 760 by 520 minimum-size boundary.
    $sized = [CalcDexGuiAcceptanceWin32]::SetWindowPos(
        $hwnd,
        [IntPtr]::Zero,
        0,
        0,
        760,
        520,
        0x0002 -bor 0x0004)
    if (-not $sized) {
        throw "Could not size CalcDex to its minimum window boundary (Win32 $([Runtime.InteropServices.Marshal]::GetLastWin32Error()))."
    }
    [CalcDexGuiAcceptanceWin32]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 500

    $windowRect = New-Object CalcDexGuiAcceptanceWin32.Rect
    $clientRect = New-Object CalcDexGuiAcceptanceWin32.Rect
    [CalcDexGuiAcceptanceWin32]::GetWindowRect($hwnd, [ref]$windowRect) | Out-Null
    [CalcDexGuiAcceptanceWin32]::GetClientRect($hwnd, [ref]$clientRect) | Out-Null
    $outerWidth = $windowRect.Right - $windowRect.Left
    $outerHeight = $windowRect.Bottom - $windowRect.Top
    $clientWidth = $clientRect.Right - $clientRect.Left
    $clientHeight = $clientRect.Bottom - $clientRect.Top
    Write-Host "GUI window: outer ${outerWidth}x${outerHeight}, client ${clientWidth}x${clientHeight}; Projection=on"
    if ($clientWidth -lt 700 -or $clientHeight -lt 440) {
        throw "The GUI did not retain a usable minimum-sized client area: ${clientWidth}x${clientHeight}."
    }

    # The Search result moves focus to Radius. Test that exact path instead
    # of guessing at the number of Tab presses or accepting any Circle run.
    foreach ($keys in @('^k', 'circle', '{ENTER}', '^a', '5', '{ENTER}')) {
        if ([CalcDexGuiAcceptanceWin32]::GetForegroundWindow() -ne $hwnd) {
            throw 'CalcDex lost focus. No further keys were sent.'
        }
        [System.Windows.Forms.SendKeys]::SendWait($keys)
        Start-Sleep -Milliseconds 150
    }

    $history = Join-Path $data 'history.txt'
    $historyText = if (Test-Path -LiteralPath $history -PathType Leaf) {
        Get-Content -LiteralPath $history -Raw
    } else { '' }
    if ($historyText -notmatch '(?i)circle' -or $historyText -notmatch '78\.539816') {
        throw "The GUI did not save the Circle area for radius 5 at minimum size with Projection enabled. History: $historyText"
    }
    if ((Get-Content -LiteralPath $settings -Raw) -notmatch '(?m)^projection=on$') {
        throw 'The GUI acceptance run lost Projection mode before it completed.'
    }
    Write-Host 'GUI acceptance passed: minimum-size window, Projection mode, keyboard input, and calculation history.'
}
catch {
    $failure = "GUI acceptance failed: $($_.Exception.Message)`n$($_.ScriptStackTrace)"
    Add-Content -LiteralPath $transcriptPath -Value $failure -ErrorAction SilentlyContinue
    Write-Host $failure
    throw
}
finally {
    if ($null -ne $gui) {
        try {
            if (-not $gui.HasExited) {
                $gui.CloseMainWindow() | Out-Null
                if (-not $gui.WaitForExit(3000)) {
                    $gui.Kill($true)
                    $gui.WaitForExit()
                }
            }
        } catch {
            try { Stop-Process -Id $gui.Id -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
    if ($null -eq $oldData) {
        Remove-Item Env:CALCDEX_DATA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:CALCDEX_DATA_DIR = $oldData
    }
    $fixture = Get-Item -LiteralPath $data -ErrorAction SilentlyContinue
    if ($fixture -and $fixture.FullName -eq $data -and
        $fixture.Parent.FullName -eq $tempRoot -and
        -not ($fixture.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $fixture.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($transcriptStarted) {
        Stop-Transcript | Out-Null
    }
}
