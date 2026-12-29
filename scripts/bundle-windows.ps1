[CmdletBinding()]
param(
    [string]$OutputDirectory = 'target/release/bundle',
    [string]$Binary,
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

Push-Location $repo
try {
    $version = (Get-Content package.blood | Select-String '^\s*version: "(\d+\.\d+\.\d+)"\s*$').Matches[0].Groups[1].Value
    if ($Tag -and $Tag -cne "v$version") { throw "Tag '$Tag' must match package.blood version '$version'" }
    $updater = Get-Content -LiteralPath src/update.blood -Raw
    $key = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String((Get-Content scripts/windows/updater.pub -Raw)))
    $publicKey = ($key.Trim() -split '\r?\n')[-1]
    if (!$updater.Contains("const VERSION: str = `"$version`"") -or !$updater.Contains("const PUBLIC_KEY: str = `"$publicKey`"")) {
        throw 'The Blood updater version and verification key must match package.blood and updater.pub.'
    }
    if (-not $Binary) {
        $null = New-Item -ItemType Directory -Force target/release
        Invoke-Checked blood @('build', '--release', '-o', 'target/release/better-sonar.exe')
        $Binary = 'target/release/better-sonar.exe'
    }
    $Binary = (Resolve-Path -LiteralPath $Binary).Path
    if ((Get-Item -LiteralPath $Binary).VersionInfo.ProductVersion -ne $version) {
        throw "The executable must report product version $version."
    }
    $icon = (Resolve-Path assets/icon.ico).Path
    $output = (New-Item -Path $OutputDirectory -ItemType Directory -Force).FullName
    $nsis = Find-Tool makensis @($NsisRoot, "${env:ProgramFiles(x86)}\NSIS")
    $wix = @($WixRoot, "$env:WIX\bin", "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin")
    $candle = Find-Tool candle $wix
    $light = Find-Tool light $wix
    $setup = Join-Path $output "Better.Sonar_${version}_x64-setup.exe"
    $msi = Join-Path $output "Better.Sonar_${version}_x64_ko-KR.msi"

    Push-Location (Join-Path $PSScriptRoot 'windows')
    try {
        Invoke-Checked $nsis @("/DVERSION=$version", "/DOUTPUT=$setup", "/DBINARY=$Binary", "/DICON=$icon", 'installer.nsi')
        $object = Join-Path $output 'installer.wixobj'
        Invoke-Checked $candle @('-nologo', '-arch', 'x64', "-dVersion=$version", "-dBinary=$Binary", "-dIcon=$icon", '-out', $object, 'installer.wxs')
        Invoke-Checked $light @('-nologo', '-cultures:ko-KR', '-spdb', '-out', $msi, $object)
        Remove-Item -LiteralPath $object
    } finally {
        Pop-Location
    }
} finally {
    Pop-Location
}
