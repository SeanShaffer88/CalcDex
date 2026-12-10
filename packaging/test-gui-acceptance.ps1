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
$data = Join-Path $env:TEMP "calcdex-gui-acceptance-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $data | Out-Null
$oldData = $env:CALCDEX_DATA_DIR
$gui = $null
try {
    $env:CALCDEX_DATA_DIR = $data

    # Configure the persisted GUI setting without changing the executable's
    # calculator/CLI implementation. The following process is only the
    # settings command; the calculation below is made by the GUI window.
    $projection = Start-Process -FilePath $exe `
        -ArgumentList @('--projection', 'on') `
        -WorkingDirectory (Split-Path -Parent $exe) `
        -PassThru -Wait
    if ($projection.ExitCode -ne 0) {
        throw "Could not enable Projection for the GUI acceptance run (exit code $($projection.ExitCode))."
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

    # Ctrl+K and Enter use the product's existing keyboard search path to
    # choose a numeric calculator. The repeated Tab sequence then reaches
    # its numeric field without relying on fragile screen coordinates; each
    # attempt enters 5 and presses Enter, the same keyboard calculation a user
    # performs. A fresh data directory makes the history record conclusive.
    [System.Windows.Forms.SendKeys]::SendWait('^k')
    Start-Sleep -Milliseconds 150
    [System.Windows.Forms.SendKeys]::SendWait('circle')
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 250

    $history = Join-Path $data 'history.txt'
    $calculated = $false
    for ($tab = 0; $tab -lt 64; $tab++) {
        [System.Windows.Forms.SendKeys]::SendWait('{TAB}')
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        [System.Windows.Forms.SendKeys]::SendWait('5')
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 120
        if (Test-Path -LiteralPath $history -PathType Leaf) {
            $historyText = Get-Content -LiteralPath $history -Raw
            if ($historyText -match '(?i)circle') {
                $calculated = $true
                Write-Host "Keyboard calculation completed after $($tab + 1) focus step(s)."
                break
            }
        }
    }
    if (-not $calculated) {
        throw 'The GUI did not record a Circle calculation after keyboard input at minimum size with Projection enabled.'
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
    Remove-Item -LiteralPath $data -Recurse -Force -ErrorAction SilentlyContinue
    if ($transcriptStarted) {
        Stop-Transcript | Out-Null
    }
}
