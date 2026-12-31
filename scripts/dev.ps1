[CmdletBinding()]
param([switch]$Mock, [switch]$NoBuild, [switch]$Watch)

$ErrorActionPreference = 'Stop'
if ($Watch -and $NoBuild) {
    throw 'Cannot combine -Watch with -NoBuild.'
}

$repo = Split-Path -Parent $PSScriptRoot
$profile = if ($Mock) { 'mock' } else { 'dev' }
$binary = Join-Path $repo "target/debug/better-sonar-$profile.exe"
$originalPath = $env:PATH
$originalCpu = $env:BLOOD_CPU
$originalCache = $env:BLOOD_CACHE_DIR
$fixture = $null
$server = $null
$app = $null

function Get-WatchFingerprint([string]$RepoRoot) {
    $items = @()
    $pkg = Get-Item -LiteralPath (Join-Path $RepoRoot 'package.blood') -ErrorAction SilentlyContinue
    if ($pkg) { $items += $pkg }
    $items += @(Get-ChildItem -LiteralPath (Join-Path $RepoRoot 'src') -Filter '*.blood' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -ne 'version.blood' -and $_.Name -ne 'tray_assets.blood' -and $_.Name -notlike '*_tests.blood' })
    $items += @(Get-ChildItem -LiteralPath (Join-Path $RepoRoot 'assets') -Filter 'tray-*.png' -File -ErrorAction SilentlyContinue)
    ($items | Sort-Object FullName | ForEach-Object { "$($_.FullName)|$($_.LastWriteTimeUtc.Ticks)|$($_.Length)" }) -join "`n"
}

function Stop-RunningProfile([string]$ProfileName, [string]$BinaryPath, [Diagnostics.Process]$Current) {
    if ($Current -and !$Current.HasExited) {
        $Current.Kill()
        $Current.WaitForExit()
    }
    foreach ($proc in @(Get-Process "better-sonar-$ProfileName" -ErrorAction SilentlyContinue | Where-Object Path -eq $BinaryPath)) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        $proc.WaitForExit(5000) | Out-Null
    }
}

function Invoke-ProfileBuild([string]$ProfileName, [string]$BinaryPath) {
    blood run tools/sync_version.blood
    if ($LASTEXITCODE) { throw 'Could not sync src/version.blood from package.blood' }
    blood run tools/sync_tray_icons.blood
    if ($LASTEXITCODE) { throw 'Could not sync src/tray_assets.blood from assets/tray-*.png' }
    blood build "sonar.$ProfileName.main" -o $BinaryPath
    if ($LASTEXITCODE) { throw "Could not build $ProfileName" }
}

function Start-ProfileApp([string]$BinaryPath, [string]$MockRoot) {
    $start = [Diagnostics.ProcessStartInfo]::new($BinaryPath)
    $start.UseShellExecute = $false
    if ($MockRoot) {
        $start.Environment['BETTER_SONAR_MOCK_ROOT'] = $MockRoot
    }
    [Diagnostics.Process]::Start($start)
}

Push-Location $repo
try {
    if (!$NoBuild) {
        if (Test-Path -LiteralPath (Join-Path $repo 'target/tools/blood')) {
            throw 'Remove legacy target/tools/blood (its bundled migrations/*.blood conflict with blood check) and run ./scripts/install-blood.ps1.'
        }
        $manifest = Get-Content -LiteralPath (Join-Path $repo 'package.blood') -Raw
        $pinMatch = [regex]::Match($manifest, '(?m)^\s*toolchain:\s*"([^"]+)"\s*$')
        $extraPaths = @()
        if ($pinMatch.Success) {
            $localBloodBin = Join-Path $repo ".toolchain/$($pinMatch.Groups[1].Value)/bin"
            if (Test-Path -LiteralPath (Join-Path $localBloodBin 'blood.exe') -PathType Leaf) {
                $extraPaths += $localBloodBin
            }
        }
        foreach ($llvmCandidate in @(
            (Join-Path $repo 'target/tools/llvm/bin'),
            "$env:ProgramFiles\LLVM\bin"
        )) {
            if (Test-Path -LiteralPath (Join-Path $llvmCandidate 'clang.exe') -PathType Leaf) {
                $extraPaths += $llvmCandidate
                break
            }
        }
        if ($extraPaths.Count -gt 0) {
            $env:PATH = ($extraPaths -join ';') + ';' + $env:PATH
        }
        if (-not (Get-Command blood -ErrorAction SilentlyContinue)) {
            throw 'Blood toolchain not found. Run ./scripts/install-blood.ps1 first.'
        }
        $env:BLOOD_CPU = 'x86-64'
        if (!$originalCache -and (Test-Path "$repo/target/tools/llvm/bin/clang.exe")) {
            # Blood caches absolute Clang header paths. Keep local LLVM separate from system builds.
            $env:BLOOD_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'blood/better-sonar-dev'
        }
        if (!$Watch -and (Get-Process "better-sonar-$profile" -ErrorAction SilentlyContinue | Where-Object Path -eq $binary)) {
            throw "Exit Better Sonar $profile from the tray before rebuilding, or use -NoBuild to reopen it."
        }
        $null = New-Item -ItemType Directory -Force (Split-Path -Parent $binary)
        blood pkg fetch
        if ($LASTEXITCODE) { throw 'Could not fetch Blood dependencies' }
        if ($Watch) { Stop-RunningProfile $profile $binary $null }
        Invoke-ProfileBuild $profile $binary
    }

    $mockRoot = ''
    if ($Mock) {
        . "$PSScriptRoot/fixture.ps1"
        $fixture = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("better-sonar-mock-" + [guid]::NewGuid()))
        $server = Start-SonarFixture $fixture.FullName
        $mockRoot = $fixture.FullName
    }

    $app = Start-ProfileApp $binary $mockRoot
    if ($Watch) {
        Write-Host "Watching src/*.blood and package.blood for $profile changes (Ctrl+C to stop)..."
        $stamp = Get-WatchFingerprint $repo
        while ($true) {
            Start-Sleep -Milliseconds 400
            if ($Mock -and $server.HasExited) { throw 'Mock server stopped unexpectedly' }
            $next = Get-WatchFingerprint $repo
            if ($next -ceq $stamp) { continue }
            $stamp = $next
            Write-Host 'Change detected; rebuilding...'
            Stop-RunningProfile $profile $binary $app
            $app = $null
            try {
                Invoke-ProfileBuild $profile $binary
                $app = Start-ProfileApp $binary $mockRoot
                Write-Host "Restarted Better Sonar $profile."
            } catch {
                Write-Warning $_.Exception.Message
            }
        }
    } elseif ($Mock) {
        while (!$app.WaitForExit(500)) { if ($server.HasExited) { throw 'Mock server stopped unexpectedly' } }
        if ($app.ExitCode) { throw "Mock exited with $($app.ExitCode)" }
    }
} finally {
    if ($Watch -and $app -and !$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    if ($server -and !$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    if ($fixture -and $fixture.Parent.FullName -eq (Get-Item $env:TEMP).FullName -and $fixture.Name -match '^better-sonar-mock-[a-f0-9-]{36}$') {
        Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
    }
    $env:PATH = $originalPath
    $env:BLOOD_CPU = $originalCpu
    $env:BLOOD_CACHE_DIR = $originalCache
    Pop-Location
}
