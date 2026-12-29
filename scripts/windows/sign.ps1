param([string]$Version, [string[]]$Installers)
$ErrorActionPreference = 'Stop'
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
try {
    $zip = Join-Path $work.FullName 'minisign.zip'
    Invoke-WebRequest 'https://github.com/jedisct1/minisign/releases/download/0.12/minisign-0.12-win64.zip' -OutFile $zip
    if ((Get-FileHash $zip).Hash -ne '37B600344E20C19314B2E82813DB2BFDCC408B77B876F7727889DBD46D539479') {
        throw 'Minisign checksum mismatch'
    }
    Expand-Archive $zip $work.FullName
    $tool = Join-Path $work.FullName 'minisign-win64/x86_64/minisign.exe'
    $key = Join-Path $work.FullName 'sign.key'
    $public = Join-Path $work.FullName 'sign.pub'
    $secret = $env:BETTER_SONAR_SIGNING_KEY.Trim()
    if (!$secret.StartsWith('untrusted comment: ')) {
        $secret = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($secret))
    }
    [IO.File]::WriteAllText($key, $secret.Trim() + "`n")
    [IO.File]::WriteAllBytes($public, [Convert]::FromBase64String((Get-Content "$PSScriptRoot/updater.pub" -Raw)))
    foreach ($file in $Installers) {
        $sig = Join-Path $work.FullName 'installer.minisig'
        ([string]$env:BETTER_SONAR_SIGNING_KEY_PASSWORD) | & $tool -S -s $key -t "version:$Version" -m $file -x $sig
        if ($LASTEXITCODE) { throw 'Installer signing failed' }
        & $tool -V -H -p $public -m $file -x $sig
        if ($LASTEXITCODE) { throw 'Installer verification failed' }
        [IO.File]::WriteAllText("$file.sig", [Convert]::ToBase64String([IO.File]::ReadAllBytes($sig)))
    }
} finally {
    Remove-Item -LiteralPath $work.FullName -Recurse -Force
}
