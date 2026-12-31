[CmdletBinding()]
param(
    [string]$InstallDir,
    [switch]$Force,
    [switch]$SkipFetch
)

$ErrorActionPreference = 'Stop'
$BloodVersion = '0.0.28'
$ArchiveSha256 = '096AB95093B94792736121437F43F5EED7A240D14030196C126DB79DD1F6AA0B'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$manifest = Get-Content -LiteralPath (Join-Path $repo 'package.blood') -Raw
$pinMatch = [regex]::Match($manifest, '(?m)^\s*toolchain:\s*"([^"]+)"\s*$')
if ($pinMatch.Success -and $pinMatch.Groups[1].Value -cne $BloodVersion) {
    throw "scripts/install-blood.ps1 pins Blood $BloodVersion, but package.blood pins $($pinMatch.Groups[1].Value)."
}

if (-not $InstallDir) {
    if ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_TEMP) {
        $InstallDir = Join-Path $env:RUNNER_TEMP 'blood'
    } else {
        $InstallDir = Join-Path $repo ".toolchain/$BloodVersion"
    }
}
$InstallDir = [IO.Path]::GetFullPath($InstallDir)
$binDir = Join-Path $InstallDir 'bin'
$bloodExe = Join-Path $binDir 'blood.exe'

$installed = $false
if (-not $Force -and (Test-Path -LiteralPath $bloodExe -PathType Leaf)) {
    $lines = @(& $bloodExe --version 2>$null)
    $ver = if ($lines.Count -gt 0) { "$($lines[0])" } else { '' }
    if ($LASTEXITCODE -eq 0 -and $ver -match "^blood $([regex]::Escape($BloodVersion))\b") {
        $installed = $true
        Write-Host "Using existing Blood $BloodVersion at $InstallDir"
    }
}

if (-not $installed) {
    $tempRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
    $work = Join-Path $tempRoot ('blood-install-' + [guid]::NewGuid().ToString('N'))
    $archive = Join-Path $work "blood-$BloodVersion-windows-x86_64.zip"
    $stage = Join-Path $work 'extracted'
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    try {
        $url = "https://github.com/anomalyco/blood/releases/download/v$BloodVersion/blood-$BloodVersion-windows-x86_64.zip"
        Write-Host "Downloading Blood $BloodVersion..."
        Invoke-WebRequest -Uri $url -OutFile $archive
        $actualHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
        if ($actualHash -ne $ArchiveSha256) {
            throw "Blood archive checksum mismatch: expected $ArchiveSha256, got $actualHash"
        }
        $tar = Join-Path $env:SystemRoot 'System32/tar.exe'
        if (Test-Path -LiteralPath $tar -PathType Leaf) {
            & $tar -xf $archive -C $stage
            if ($LASTEXITCODE -ne 0) { throw "tar.exe failed to extract $archive (exit $LASTEXITCODE)" }
        } else {
            Expand-Archive -LiteralPath $archive -DestinationPath $stage
        }
        if (-not (Test-Path -LiteralPath (Join-Path $stage 'bin/blood.exe') -PathType Leaf)) {
            throw "Extracted archive does not contain bin/blood.exe"
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $InstallDir) | Out-Null
        if (Test-Path -LiteralPath $InstallDir) {
            Remove-Item -LiteralPath $InstallDir -Recurse -Force
        }
        Move-Item -LiteralPath $stage -Destination $InstallDir
        Write-Host "Installed Blood $BloodVersion to $InstallDir"
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($env:GITHUB_PATH) {
    $binDir | Add-Content -LiteralPath $env:GITHUB_PATH
}
if ($env:GITHUB_ENV) {
    'BLOOD_CPU=x86-64' | Add-Content -LiteralPath $env:GITHUB_ENV
}

if (-not $SkipFetch) {
    $originalCpu = $env:BLOOD_CPU
    Push-Location $repo
    try {
        $env:BLOOD_CPU = 'x86-64'
        & $bloodExe pkg fetch
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        $env:BLOOD_CPU = $originalCpu
        Pop-Location
    }
}
