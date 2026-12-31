[CmdletBinding()]
param([switch]$Mock, [switch]$NoBuild)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$profile = if ($Mock) { 'mock' } else { 'dev' }
$binary = Join-Path $repo "target/debug/better-sonar-$profile.exe"
$originalPath = $env:PATH
$originalCpu = $env:BLOOD_CPU
$originalCache = $env:BLOOD_CACHE_DIR
$fixture = $null
$server = $null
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
        if (Get-Process "better-sonar-$profile" -ErrorAction SilentlyContinue | Where-Object Path -eq $binary) {
            throw "Exit Better Sonar $profile from the tray before rebuilding, or use -NoBuild to reopen it."
        }
        $null = New-Item -ItemType Directory -Force (Split-Path -Parent $binary)
        blood pkg fetch
        if ($LASTEXITCODE) { throw 'Could not fetch Blood dependencies' }
        blood build "sonar.$profile.main" -o $binary
        if ($LASTEXITCODE) { throw "Could not build $profile" }
    }
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    if ($Mock) {
        . "$PSScriptRoot/fixture.ps1"
        $fixture = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("better-sonar-mock-" + [guid]::NewGuid()))
        $server = Start-SonarFixture $fixture.FullName
        $start.Environment['BETTER_SONAR_MOCK_ROOT'] = $fixture.FullName
    }
    $app = [Diagnostics.Process]::Start($start)
    if ($Mock) {
        while (!$app.WaitForExit(500)) { if ($server.HasExited) { throw "Mock server stopped unexpectedly" } }
        if ($app.ExitCode) { throw "Mock exited with $($app.ExitCode)" }
    }
} finally {
    if ($server -and !$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    if ($fixture -and $fixture.Parent.FullName -eq (Get-Item $env:TEMP).FullName -and $fixture.Name -match '^better-sonar-mock-[a-f0-9-]{36}$') {
        Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
    }
    $env:PATH = $originalPath
    $env:BLOOD_CPU = $originalCpu
    $env:BLOOD_CACHE_DIR = $originalCache
    Pop-Location
}
