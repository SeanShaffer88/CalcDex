# Run a real PortableApps.com installer upgrade and verify that the
# installed application's Data folder survives it. This is deliberately
# separate from the package build: a green build/preflight cannot prove
# that an older installed package preserves a user's settings and history.
#
# Example:
#   pwsh -File packaging/test-paf-upgrade.ps1 `
#     -OldPackage .\CalcDexPortable_0.10.2.paf.exe `
#     -NewPackage .\CalcDexPortable_0.10.3.paf.exe
#
# Both installers are executed. The old package creates real user data
# through its launcher; the new package is then installed over the same
# directory. The test intentionally leaves a failed installation behind
# so the Windows filesystem state can be inspected.

[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$OldPackage,

    [Parameter(Mandatory = $true)]
    [string]$NewPackage,

    # Use a fresh directory by default. Pass -Keep to inspect it after a
    # successful run too.
    [string]$InstallRoot,

    [switch]$Keep
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Invoke-PafInstaller([string]$package, [string]$destination) {
    $resolved = (Resolve-Path -LiteralPath $package).Path
    Write-Host "Installing $resolved into $destination"
    # PAF installers are NSIS programs. Use the fully silent switches so
    # the GitHub runner cannot leave a hidden license/confirmation dialog
    # waiting forever, and keep an explicit timeout around the real
    # installer process so a packaging regression becomes a failed test.
    $process = Start-Process -FilePath $resolved `
        -ArgumentList @(
            "/DESTINATION=$destination",
            '/VERYSILENT',
            '/SUPPRESSMSGBOXES',
            '/NOCANCEL',
            '/NORESTART'
        ) `
        -PassThru
    if (-not $process.WaitForExit(600000)) {
        try { $process.Kill($true) } catch { }
        throw "PortableApps installer timed out after 10 minutes: $resolved"
    }
    if ($process.ExitCode -ne 0) {
        throw "PortableApps installer failed for $resolved with exit code $($process.ExitCode)."
    }
}

function Find-PafRoot([string]$destination) {
    $direct = Join-Path $destination 'CalcDexPortable.exe'
    if (Test-Path -LiteralPath $direct -PathType Leaf) {
        return (Resolve-Path -LiteralPath $destination).Path
    }
    $found = Get-ChildItem -LiteralPath $destination -Filter 'CalcDexPortable.exe' `
        -File -Recurse | Select-Object -First 1
    if (-not $found) {
        throw "The PortableApps installer completed but no CalcDexPortable.exe was found below $destination."
    }
    return $found.Directory.FullName
}

function Invoke-CalcDex([string]$root, [string[]]$arguments) {
    $launcher = Join-Path $root 'CalcDexPortable.exe'
    if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
        throw "Portable launcher is missing: $launcher"
    }
    & $launcher @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "CalcDexPortable.exe $($arguments -join ' ') failed with exit code $LASTEXITCODE."
    }
}

if (-not (Test-Path -LiteralPath $OldPackage -PathType Leaf)) {
    throw "Old package does not exist: $OldPackage"
}
if (-not (Test-Path -LiteralPath $NewPackage -PathType Leaf)) {
    throw "New package does not exist: $NewPackage"
}

if ([string]::IsNullOrWhiteSpace($InstallRoot)) {
    $InstallRoot = Join-Path $env:TEMP "calcdex-paf-upgrade-$([guid]::NewGuid().ToString('N'))"
}
$InstallRoot = [IO.Path]::GetFullPath($InstallRoot)
if (Test-Path -LiteralPath $InstallRoot) {
    throw "InstallRoot already exists; choose a fresh test directory: $InstallRoot"
}
New-Item -ItemType Directory -Path $InstallRoot | Out-Null

$completed = $false
try {
    # This is the actual old-package install, not a copy of a staged tree.
    Invoke-PafInstaller $OldPackage $InstallRoot
    $root = Find-PafRoot $InstallRoot
    $data = Join-Path $root 'Data'
    if (-not (Test-Path -LiteralPath $data -PathType Container)) {
        throw "The old package did not create its Data directory: $data"
    }

    # Create pre-existing user data through the old launcher's real CLI.
    Invoke-CalcDex $root @('--define', 'upgrade_probe=17')
    Invoke-CalcDex $root @('circle', '5')
    $settings = Join-Path $data 'settings.txt'
    $history = Join-Path $data 'history.txt'
    if (-not (Test-Path -LiteralPath $settings -PathType Leaf)) {
        throw "The old package did not persist settings in Data: $settings"
    }
    if (-not (Test-Path -LiteralPath $history -PathType Leaf)) {
        throw "The old package did not persist history in Data: $history"
    }
    $settingsHashBefore = (Get-FileHash -LiteralPath $settings -Algorithm SHA256).Hash
    $historyHashBefore = (Get-FileHash -LiteralPath $history -Algorithm SHA256).Hash
    $settingsTextBefore = Get-Content -LiteralPath $settings -Raw
    $historyTextBefore = Get-Content -LiteralPath $history -Raw
    if ($settingsTextBefore -notmatch 'upgrade_probe') {
        throw 'The old package settings fixture was not written.'
    }
    if ($historyTextBefore -notmatch 'Circle') {
        throw 'The old package history fixture was not written.'
    }

    # This is the actual upgrade over the same installation parent. The
    # package's installer.ini must preserve Data while replacing App/Other.
    # Passing the parent mirrors the destination selected for the first
    # install and lets the PAF installer resolve the existing AppID.
    Invoke-PafInstaller $NewPackage $InstallRoot
    $root = Find-PafRoot $InstallRoot
    $data = Join-Path $root 'Data'
    $settings = Join-Path $data 'settings.txt'
    $history = Join-Path $data 'history.txt'
    if (-not (Test-Path -LiteralPath $settings -PathType Leaf)) {
        throw 'Settings disappeared during the PortableApps upgrade.'
    }
    if (-not (Test-Path -LiteralPath $history -PathType Leaf)) {
        throw 'History disappeared during the PortableApps upgrade.'
    }
    $settingsHashAfter = (Get-FileHash -LiteralPath $settings -Algorithm SHA256).Hash
    $historyHashAfter = (Get-FileHash -LiteralPath $history -Algorithm SHA256).Hash
    if ($settingsHashAfter -ne $settingsHashBefore) {
        throw 'Settings changed or were replaced during the PortableApps upgrade.'
    }
    if ($historyHashAfter -ne $historyHashBefore) {
        throw 'History changed or was replaced during the PortableApps upgrade.'
    }

    # Read the preserved data with the new package as a final end-to-end
    # check, not just a byte comparison.
    $constantsOutput = (& (Join-Path $root 'CalcDexPortable.exe') '--constants' 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0 -or $constantsOutput -notmatch 'upgrade_probe') {
        throw "The upgraded package could not read the preserved setting. Output: $constantsOutput"
    }
    $logOutput = (& (Join-Path $root 'CalcDexPortable.exe') '--log' 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0 -or $logOutput -notmatch 'Circle') {
        throw "The upgraded package could not read the preserved history. Output: $logOutput"
    }

    Write-Host 'PASS: a real older PortableApps package was upgraded in place.'
    Write-Host 'PASS: pre-existing settings and history survived byte-for-byte and were readable by the new package.'
    Write-Host 'NOTE: this is an upgrade-preservation test only; it is not evidence that the historical intermittent Windows cleanup failure is fixed.'
    $completed = $true
}
finally {
    if ($Keep -or -not $completed) {
        Write-Host "Keeping upgrade test directory for inspection: $InstallRoot"
    } else {
        try {
            Remove-Item -LiteralPath $InstallRoot -Recurse -Force -ErrorAction Stop
            Write-Host "Removed temporary upgrade test directory: $InstallRoot"
        } catch {
            Write-Warning "The upgrade passed, but test-directory cleanup failed: $($_.Exception.Message)"
            Write-Warning 'This cleanup result is intentionally not treated as proof that the historical migration cleanup race is fixed.'
        }
    }
}
