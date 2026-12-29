function Start-SonarFixture([string]$Directory) {
    $rsa = [Security.Cryptography.RSA]::Create(2048)
    $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=localhost', $rsa, 'SHA256', [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $cert = $request.CreateSelfSigned([DateTimeOffset]::Now.AddMinutes(-1), [DateTimeOffset]::Now.AddHours(1))
    $cert.ExportCertificatePem() | Set-Content (Join-Path $Directory 'cert.pem')
    $rsa.ExportRSAPrivateKeyPem() | Set-Content (Join-Path $Directory 'key.pem')
    $rsa.Dispose()
    $cert.Dispose()
    $server = Start-Process node -ArgumentList "`"$PSScriptRoot/sonar-fixture.cjs`"" -WindowStyle Hidden -WorkingDirectory $Directory -PassThru
    $props = Join-Path $Directory 'SteelSeries/GG/coreProps.json'
    for ($i = 0; $i -lt 100 -and !(Test-Path $props); $i++) { Start-Sleep -Milliseconds 50 }
    if (!(Test-Path $props)) {
        if (!$server.HasExited) { $server.Kill(); $server.WaitForExit() }
        throw 'Local GG fixture did not start'
    }
    return $server
}
