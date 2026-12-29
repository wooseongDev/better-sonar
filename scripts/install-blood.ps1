$ErrorActionPreference = 'Stop'
$root = Join-Path $env:RUNNER_TEMP 'blood'
$archive = "$root.zip"
Invoke-WebRequest 'https://github.com/anomalyco/blood/releases/download/v0.0.26/blood-0.0.26-windows-x86_64.zip' -OutFile $archive
if ((Get-FileHash $archive).Hash -ne '99CE754484151E748BB0A02D67C5E2889C25BA56F1B1A805A28BC4D96D3F3CBB') {
    throw 'Blood archive checksum mismatch'
}
Expand-Archive -LiteralPath $archive -DestinationPath $root
Join-Path $root 'bin' | Add-Content -LiteralPath $env:GITHUB_PATH
'BLOOD_CPU=x86-64' | Add-Content -LiteralPath $env:GITHUB_ENV
& "$root/bin/blood.exe" pkg fetch
if ($LASTEXITCODE) { exit $LASTEXITCODE }
