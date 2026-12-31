[CmdletBinding()]
param(
    [string]$OutputDirectory = 'target/release/bundle',
    [string]$Binary,
    [string]$VcRuntimePath,
    [string]$NsisRoot = $env:BETTER_SONAR_NSIS_ROOT,
    [string]$WixRoot = $env:BETTER_SONAR_WIX_ROOT,
    [string]$Tag
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with exit code $LASTEXITCODE" }
}

function Find-Tool([string]$Name, [string[]]$Directories) {
    $command = Get-Command "$Name.exe" -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($directory in $Directories) {
        if ($directory) {
            $path = Join-Path $directory "$Name.exe"
            if (Test-Path -LiteralPath $path -PathType Leaf) { return $path }
        }
    }
    throw "$Name.exe was not found. Install NSIS and WiX 3 or specify their tool directories."
}

function Find-Blood([string]$RepoRoot, [string]$ManifestText) {
    $pinMatch = [regex]::Match($ManifestText, '(?m)^\s*toolchain:\s*"([^"]+)"\s*$')
    if ($pinMatch.Success) {
        $local = Join-Path $RepoRoot ".toolchain/$($pinMatch.Groups[1].Value)/bin/blood.exe"
        if (Test-Path -LiteralPath $local -PathType Leaf) { return $local }
    }
    $cmd = Get-Command blood.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    throw 'blood.exe was not found. Run ./scripts/install-blood.ps1 first.'
}

function Find-VcRuntime([string]$ExplicitPath) {
    if ($ExplicitPath) {
        if (-not (Test-Path -LiteralPath $ExplicitPath -PathType Leaf)) {
            throw "vcruntime140.dll was not found at '$ExplicitPath'."
        }
        return (Resolve-Path -LiteralPath $ExplicitPath).Path
    }
    $candidates = @()
    foreach ($vswhere in @(
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe",
        "$env:ProgramFiles\Microsoft Visual Studio\Installer\vswhere.exe"
    )) {
        if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
            $found = & $vswhere -latest -products '*' -find 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll' 2>$null
            if ($LASTEXITCODE -eq 0 -and $found) {
                $candidates += @($found | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) })
            }
        }
    }
    if ($candidates.Count -eq 0) {
        foreach ($vsRoot in @(
            "$env:ProgramFiles\Microsoft Visual Studio",
            "${env:ProgramFiles(x86)}\Microsoft Visual Studio"
        )) {
            if (Test-Path -LiteralPath $vsRoot -PathType Container) {
                $found = Get-ChildItem -LiteralPath $vsRoot -Recurse -Filter 'vcruntime140.dll' -ErrorAction SilentlyContinue |
                    Where-Object { $_.FullName -match '\\VC\\Redist\\MSVC\\[^\\]+\\x64\\Microsoft\.VC[^\\]+\.CRT\\vcruntime140\.dll$' } |
                    Select-Object -ExpandProperty FullName
                if ($found) { $candidates += @($found) }
            }
        }
    }
    $selected = $candidates | Sort-Object -Unique | Select-Object -Last 1
    if (-not $selected) {
        throw 'MSVC x64 redistributable vcruntime140.dll was not found. Install Visual Studio C++ Build Tools or pass -VcRuntimePath.'
    }
    (Resolve-Path -LiteralPath $selected).Path
}

$originalCpu = $env:BLOOD_CPU
$originalEpoch = $env:SOURCE_DATE_EPOCH
Push-Location $repo
try {
    Write-Host '[1/5] Validating package version and updater signing key...'
    $manifest = Get-Content -LiteralPath 'package.blood' -Raw
    $versionMatch = [regex]::Match($manifest, '(?m)^\s*version:\s*"(\d+\.\d+\.\d+)"\s*$')
    if (-not $versionMatch.Success) { throw 'Could not read version from package.blood.' }
    $version = $versionMatch.Groups[1].Value
    if ($Tag -and $Tag -cne "v$version") { throw "Tag '$Tag' must match package.blood version '$version'" }
    $blood = Find-Blood $repo $manifest
    Invoke-Checked $blood @('run', 'tools/sync_version.blood', '--', '--check')
    Invoke-Checked $blood @('run', 'tools/sync_tray_icons.blood', '--', '--check')
    $versionSource = Get-Content -LiteralPath 'src/version.blood' -Raw
    $updater = Get-Content -LiteralPath 'src/update.blood' -Raw
    $key = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String((Get-Content 'scripts/windows/updater.pub' -Raw)))
    $publicKey = ($key.Trim() -split '\r?\n')[-1]
    if (!$versionSource.Contains("const VERSION: str = `"$version`"") -or !$updater.Contains("const PUBLIC_KEY: str = `"$publicKey`"")) {
        throw 'The Blood updater version and verification key must match package.blood and updater.pub.'
    }

    if (-not $Binary) {
        Write-Host "[2/5] Building release executable for Better Sonar $version..."
        $env:BLOOD_CPU = 'x86-64'
        if (-not $env:SOURCE_DATE_EPOCH) { $env:SOURCE_DATE_EPOCH = '1700000000' }
        $null = New-Item -ItemType Directory -Force 'target/release'
        Invoke-Checked $blood @('build', '--release', '-o', 'target/release/better-sonar.exe')
        $Binary = 'target/release/better-sonar.exe'
    } else {
        Write-Host "[2/5] Using prebuilt executable: $Binary"
    }
    $Binary = (Resolve-Path -LiteralPath $Binary).Path
    if ((Get-Item -LiteralPath $Binary).VersionInfo.ProductVersion -ne $version) {
        throw "The executable must report product version $version."
    }

    Write-Host '[3/5] Locating app-local vcruntime140.dll...'
    $vcRuntime = Find-VcRuntime $VcRuntimePath
    Write-Host "  vcruntime140.dll: $vcRuntime"

    $icon = (Resolve-Path 'assets/icon.ico').Path
    $output = (New-Item -Path $OutputDirectory -ItemType Directory -Force).FullName
    $nsis = Find-Tool makensis @($NsisRoot, "${env:ProgramFiles(x86)}\NSIS")
    $wix = @($WixRoot, "$env:WIX\bin", "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin")
    $candle = Find-Tool candle $wix
    $light = Find-Tool light $wix
    $setup = Join-Path $output "Better.Sonar_${version}_x64-setup.exe"
    $msi = Join-Path $output "Better.Sonar_${version}_x64_ko-KR.msi"

    Write-Host '[4/5] Building NSIS and MSI installers...'
    Push-Location (Join-Path $PSScriptRoot 'windows')
    try {
        Invoke-Checked $nsis @(
            "/DVERSION=$version",
            "/DOUTPUT=$setup",
            "/DBINARY=$Binary",
            "/DVCRUNTIME=$vcRuntime",
            "/DICON=$icon",
            'installer.nsi'
        )
        $object = Join-Path $output 'installer.wixobj'
        Invoke-Checked $candle @(
            '-nologo',
            '-arch', 'x64',
            "-dVersion=$version",
            "-dBinary=$Binary",
            "-dVcRuntime=$vcRuntime",
            "-dIcon=$icon",
            '-out', $object,
            'installer.wxs'
        )
        Invoke-Checked $light @('-nologo', '-cultures:ko-KR', '-spdb', '-out', $msi, $object)
        Remove-Item -LiteralPath $object
    } finally {
        Pop-Location
    }

    Write-Host '[5/5] Writing SHA256SUMS.txt...'
    $checksums = Join-Path $output 'SHA256SUMS.txt'
    $lines = @(Get-Item -LiteralPath @($setup, $msi) | ForEach-Object {
        $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($_.Name)"
    })
    [IO.File]::WriteAllText($checksums, ($lines -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
    $lines | ForEach-Object { Write-Host "  $_" }
} finally {
    $env:BLOOD_CPU = $originalCpu
    $env:SOURCE_DATE_EPOCH = $originalEpoch
    Pop-Location
}
