function Start-SonarFixture([string]$Directory) {
    $rsa = [Security.Cryptography.RSA]::Create(2048)
    $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=localhost', $rsa, 'SHA256', [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $cert = $request.CreateSelfSigned([DateTimeOffset]::Now.AddMinutes(-1), [DateTimeOffset]::Now.AddHours(1))
    $cert.ExportCertificatePem() | Set-Content (Join-Path $Directory 'cert.pem')
    $rsa.ExportRSAPrivateKeyPem() | Set-Content (Join-Path $Directory 'key.pem')
    $rsa.Dispose()
    $cert.Dispose()
    $log = Join-Path $Directory 'fixture.stderr.log'
    $server = Start-Process node -ArgumentList "`"$PSScriptRoot/sonar-fixture.cjs`"" -WindowStyle Hidden -WorkingDirectory $Directory -PassThru -RedirectStandardError $log
    $props = Join-Path $Directory 'SteelSeries/GG/coreProps.json'
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (!(Test-Path -LiteralPath $props)) {
        if ($server.WaitForExit(50)) {
            $server.WaitForExit()
            throw "GG fixture in $Directory exited with $($server.ExitCode). $(Get-Content -LiteralPath $log -Raw)"
        }
        if ($timer.Elapsed.TotalSeconds -ge 30) {
            $server.Kill()
            $server.WaitForExit()
            throw "GG fixture in $Directory timed out after 30s. $(Get-Content -LiteralPath $log -Raw)"
        }
    }
    return $server
}
