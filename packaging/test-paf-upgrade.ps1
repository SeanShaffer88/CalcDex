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
# through its CLI payload with the launcher's Data and migration environment;
# the new package is then installed over the same directory. The test builds
# a test-only PortableApps.com Platform marker
# so the real installers can take their documented unattended path, and
# intentionally leaves a failed installation behind so the Windows
# filesystem state can be inspected.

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

function Find-TestTool([string]$name, [string[]]$candidates, [string[]]$searchRoots) {
    $command = @(Get-Command $name -ErrorAction SilentlyContinue | Select-Object -First 1)
    if ($command.Count -gt 0) {
        return $command[0].Source
    }
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            return $candidate
        }
    }
    foreach ($root in $searchRoots) {
        if ($root -and (Test-Path -LiteralPath $root -PathType Container)) {
            $found = @(Get-ChildItem -LiteralPath $root -Filter $name -File -Recurse `
                -ErrorAction SilentlyContinue)
            # The Windows SDK tree also contains arm64 and x86 copies. The
            # hosted runner is x64, so prefer that tool before falling back
            # to the first match.
            $preferred = $found | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
            if ($preferred) {
                return $preferred.FullName
            }
            if ($found.Count -gt 0) {
                return $found[0].FullName
            }
        }
    }
    return $null
}

function Start-TestPortableAppsPlatform([string]$installRoot) {
    # PortableApps.com Installer only honours /SILENT=true when it sees the
    # real platform's marker executable and a running process with that name.
    # A hosted runner has neither, so compile the test-only stand-in with the
    # Windows SDK and C# compiler already present on windows-latest. This still
    # exercises both real PAF installers, including their own upgrade rules;
    # the stand-in only unlocks the installer's documented unattended path.
    $programFilesX86 = ${env:ProgramFiles(x86)}
    $programFiles = $env:ProgramFiles
    $windowsKits = @(
        if ($programFilesX86) { Join-Path $programFilesX86 'Windows Kits\10\bin' }
        if ($programFiles) { Join-Path $programFiles 'Windows Kits\10\bin' }
    )
    $visualStudio = @(
        if ($programFilesX86) { Join-Path $programFilesX86 'Microsoft Visual Studio' }
        if ($programFiles) { Join-Path $programFiles 'Microsoft Visual Studio' }
    )
    $rc = Find-TestTool 'rc.exe' @() $windowsKits
    $csc = Find-TestTool 'csc.exe' @(
        if ($env:WINDIR) { Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe' }
        if ($env:WINDIR) { Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe' }
    ) $visualStudio
    if ([string]::IsNullOrWhiteSpace($rc) -or [string]::IsNullOrWhiteSpace($csc)) {
        throw "The Windows runner has no Windows resource compiler and C# compiler for the test-only PortableApps platform stand-in (rc=$rc, csc=$csc)."
    }

    # The PAF installer looks for this marker directly below the
    # /DESTINATION= directory: <destination>\PortableApps.com\.
    $platformDir = Join-Path $installRoot 'PortableApps.com'
    $buildDir = Join-Path $platformDir 'test-platform-build'
    New-Item -ItemType Directory -Force -Path $buildDir | Out-Null
    $stub = Join-Path $platformDir 'PortableAppsPlatform.exe'
    $resource = Join-Path $buildDir 'fake-portableapps-platform.res'
    $resourceSource = Join-Path $PSScriptRoot 'fake-portableapps-platform.rc'
    $programSource = Join-Path $PSScriptRoot 'fake-portableapps-platform.cs'
    foreach ($source in @($resourceSource, $programSource)) {
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            throw "The test-only PortableApps platform source is missing: $source"
        }
    }

    Write-Host "Building test-only PortableApps platform marker with $rc and $csc"
    # Invoke the Windows SDK tools through Start-Process with explicit output
    # files. PowerShell 7 can fail before launching rc.exe when its native
    # command redirection is used with the Windows SDK's console settings.
    $rcStdout = Join-Path $buildDir 'rc.stdout.txt'
    $rcStderr = Join-Path $buildDir 'rc.stderr.txt'
    $rcProcess = Start-Process -FilePath $rc `
        -ArgumentList @('/nologo', '/fo', $resource, $resourceSource) `
        -WorkingDirectory $buildDir `
        -RedirectStandardOutput $rcStdout `
        -RedirectStandardError $rcStderr `
        -Wait -PassThru
    $resourceOutput = @()
    if (Test-Path -LiteralPath $rcStdout) { $resourceOutput += Get-Content -LiteralPath $rcStdout }
    if (Test-Path -LiteralPath $rcStderr) { $resourceOutput += Get-Content -LiteralPath $rcStderr }
    if ($rcProcess.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $resource -PathType Leaf)) {
        throw "Could not compile the test-only PortableApps platform version resource. rc output: $($resourceOutput -join "`n")"
    }

    $cscStdout = Join-Path $buildDir 'csc.stdout.txt'
    $cscStderr = Join-Path $buildDir 'csc.stderr.txt'
    $cscProcess = Start-Process -FilePath $csc `
        -ArgumentList @('/nologo', '/target:winexe', "/out:$stub", "/win32res:$resource", $programSource) `
        -WorkingDirectory $buildDir `
        -RedirectStandardOutput $cscStdout `
        -RedirectStandardError $cscStderr `
        -Wait -PassThru
    $programOutput = @()
    if (Test-Path -LiteralPath $cscStdout) { $programOutput += Get-Content -LiteralPath $cscStdout }
    if (Test-Path -LiteralPath $cscStderr) { $programOutput += Get-Content -LiteralPath $cscStderr }
    if ($cscProcess.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $stub -PathType Leaf)) {
        throw "Could not compile the test-only PortableApps platform marker. csc output: $($programOutput -join "`n")"
    }
    $versionInfo = [Diagnostics.FileVersionInfo]::GetVersionInfo($stub)
    Write-Host "Test-only platform metadata: ProductName='$($versionInfo.ProductName)' CompanyName='$($versionInfo.CompanyName)'"
    if ($versionInfo.ProductName -ne 'PortableApps.com Platform' -or $versionInfo.CompanyName -ne 'PortableApps.com') {
        throw "The test-only PortableApps platform marker has incorrect version metadata (ProductName='$($versionInfo.ProductName)', CompanyName='$($versionInfo.CompanyName)')."
    }

    $platform = Start-Process -FilePath $stub -WorkingDirectory $platformDir -PassThru
    Start-Sleep -Milliseconds 250
    if ($platform.HasExited) {
        throw "The test-only PortableApps platform marker exited immediately with code $($platform.ExitCode)."
    }
    return $platform
}

function Stop-TestPortableAppsPlatform($platform) {
    if ($null -eq $platform) {
        return
    }
    try {
        if (-not $platform.HasExited) {
            $platform.Kill($true)
        }
        $platform.WaitForExit()
    } catch {
        try {
            Stop-Process -Id $platform.Id -Force -ErrorAction SilentlyContinue
        } catch { }
    }
}

function Invoke-PafInstaller([string]$package, [string]$destination) {
    $resolved = (Resolve-Path -LiteralPath $package).Path
    Write-Host "Installing $resolved into $destination"
    # PAF installers are NSIS programs. /SILENT=true is the PortableApps
    # installer's own unattended switch; /VERYSILENT alone is not sufficient
    # because the installer resets NSIS silent mode while it checks for the
    # running platform. The PAF /DESTINATION= option expects a trailing
    # separator because it appends the package AppID itself. Keep an explicit
    # timeout around the real installer process so a packaging regression
    # becomes a failed test.
    $destinationArgument = $destination
    if (-not $destinationArgument.EndsWith('\')) {
        $destinationArgument += '\'
    }
    $process = Start-Process -FilePath $resolved `
        -ArgumentList @(
            "/DESTINATION=$destinationArgument",
            '/SILENT=true',
            '/AUTOCLOSE=true',
            '/HIDEINSTALLER=true',
            '/SILENTLANGUAGEMODE=never',
            '/SILENT32BITMODE=never',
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

function Get-CalcDexPayload([string]$root, [string]$data) {
    $launcher = Join-Path $root 'CalcDexPortable.exe'
    if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
        throw "Portable launcher is missing: $launcher"
    }
    $payload = Join-Path $root 'App\CalcDex\CalcDex.exe'
    if (-not (Test-Path -LiteralPath $payload -PathType Leaf)) {
        throw "CalcDex payload is missing: $payload"
    }
    return $payload
}

function Set-CalcDexEnvironment([string]$root, [string]$data) {
    # Mirror the two environment values generated by the PAL launcher while
    # invoking the payload directly. The generated GUI launcher can outlive
    # its child on a headless runner, but the payload's CLI is deterministic
    # and this still exercises the exact Data directory the launcher selects.
    $env:CALCDEX_DATA_DIR = $data
    $env:CALCDEX_MIGRATE_FROM = $root
}

function Invoke-CalcDex([string]$root, [string]$data, [string[]]$arguments) {
    $payload = Get-CalcDexPayload $root $data
    $oldData = $env:CALCDEX_DATA_DIR
    $oldMigration = $env:CALCDEX_MIGRATE_FROM
    try {
        Set-CalcDexEnvironment $root $data
        $process = Start-Process -FilePath $payload `
            -ArgumentList $arguments `
            -WorkingDirectory $root `
            -PassThru
        if (-not $process.WaitForExit(120000)) {
            try { $process.Kill($true) } catch { }
            throw "CalcDex payload timed out after two minutes: $payload"
        }
        if ($process.ExitCode -ne 0) {
            throw "CalcDex payload $($arguments -join ' ') failed with exit code $($process.ExitCode)."
        }
    } finally {
        if ($null -eq $oldData) { Remove-Item Env:CALCDEX_DATA_DIR -ErrorAction SilentlyContinue } else { $env:CALCDEX_DATA_DIR = $oldData }
        if ($null -eq $oldMigration) { Remove-Item Env:CALCDEX_MIGRATE_FROM -ErrorAction SilentlyContinue } else { $env:CALCDEX_MIGRATE_FROM = $oldMigration }
    }
}

function Invoke-CalcDexCapture([string]$root, [string]$data, [string[]]$arguments) {
    $payload = Get-CalcDexPayload $root $data
    $captureRoot = Join-Path $env:TEMP "calcdex-upgrade-capture-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Path $captureRoot | Out-Null
    $stdoutPath = Join-Path $captureRoot 'stdout.txt'
    $stderrPath = Join-Path $captureRoot 'stderr.txt'
    $oldData = $env:CALCDEX_DATA_DIR
    $oldMigration = $env:CALCDEX_MIGRATE_FROM
    try {
        Set-CalcDexEnvironment $root $data
        $process = Start-Process -FilePath $payload `
            -ArgumentList $arguments `
            -WorkingDirectory $root `
            -RedirectStandardOutput $stdoutPath `
            -RedirectStandardError $stderrPath `
            -PassThru
        if (-not $process.WaitForExit(120000)) {
            try { $process.Kill($true) } catch { }
            throw "CalcDex payload timed out after two minutes: $payload"
        }
        $output = @()
        if (Test-Path -LiteralPath $stdoutPath) { $output += Get-Content -LiteralPath $stdoutPath }
        if (Test-Path -LiteralPath $stderrPath) { $output += Get-Content -LiteralPath $stderrPath }
        $text = $output -join "`n"
        if ($process.ExitCode -ne 0) {
            throw "CalcDex payload $($arguments -join ' ') failed with exit code $($process.ExitCode). Output: $text"
        }
        return $text
    } finally {
        if ($null -eq $oldData) { Remove-Item Env:CALCDEX_DATA_DIR -ErrorAction SilentlyContinue } else { $env:CALCDEX_DATA_DIR = $oldData }
        if ($null -eq $oldMigration) { Remove-Item Env:CALCDEX_MIGRATE_FROM -ErrorAction SilentlyContinue } else { $env:CALCDEX_MIGRATE_FROM = $oldMigration }
        Remove-Item -LiteralPath $captureRoot -Recurse -Force -ErrorAction SilentlyContinue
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
$transcriptPath = Join-Path $InstallRoot 'upgrade-test-transcript.txt'
try {
    Start-Transcript -Path $transcriptPath -Force | Out-Null
} catch {
    Write-Warning "Could not start the upgrade-test transcript: $($_.Exception.Message)"
}

$completed = $false
$platformProcess = $null
try {
    # PAF's unattended mode is enabled only when the PortableApps.com
    # Platform is present and running. The marker is test-only; the two
    # processes below are still the real downloaded PAF installers.
    $platformProcess = Start-TestPortableAppsPlatform $InstallRoot

    # This is the actual old-package install, not a copy of a staged tree.
    Invoke-PafInstaller $OldPackage $InstallRoot
    $root = Find-PafRoot $InstallRoot
    $data = Join-Path $root 'Data'
    if (-not (Test-Path -LiteralPath $data -PathType Container)) {
        throw "The old package did not create its Data directory: $data"
    }

    # Create pre-existing user data through the old package's CLI payload,
    # with the exact Data and migration environment the PAL launcher sets.
    Invoke-CalcDex $root $data @('--define', 'upgrade_probe=17')
    Invoke-CalcDex $root $data @('circle', '5')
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
    $constantsOutput = Invoke-CalcDexCapture $root $data @('--constants')
    if ($constantsOutput -notmatch 'upgrade_probe') {
        throw "The upgraded package could not read the preserved setting. Output: $constantsOutput"
    }
    $logOutput = Invoke-CalcDexCapture $root $data @('--log')
    if ($logOutput -notmatch 'Circle') {
        throw "The upgraded package could not read the preserved history. Output: $logOutput"
    }

    Write-Host 'PASS: a real older PortableApps package was upgraded in place.'
    Write-Host 'PASS: pre-existing settings and history survived byte-for-byte and were readable by the new package.'
    Write-Host 'NOTE: this is an upgrade-preservation test only; it is not evidence that the historical intermittent Windows cleanup failure is fixed.'
    $completed = $true
}
finally {
    Stop-TestPortableAppsPlatform $platformProcess
    try {
        Stop-Transcript | Out-Null
    } catch { }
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
