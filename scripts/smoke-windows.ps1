[CmdletBinding()]
param([string]$Binary = 'target/debug/better-sonar.exe')

$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if (Get-Process -Name better-sonar -ErrorAction SilentlyContinue) {
    throw 'Close Better Sonar before running this test to isolate the fixture.'
}
if (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $Binary) 'installer-kind')) {
    throw 'Use an unpackaged build to keep the installed app settings isolated.'
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SonarWindow {
    [DllImport("user32.dll")]
    public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")]
    public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@

function Start-App([bool]$Autostart) {
    $start = [Diagnostics.ProcessStartInfo]::new($Binary)
    $start.UseShellExecute = $false
    $start.Environment['PROGRAMDATA'] = $fixture.FullName
    $start.Environment['APPDATA'] = $fixture.FullName
    if ($Autostart) { $start.ArgumentList.Add('--autostart') }
    [Diagnostics.Process]::Start($start)
}

function Wait-ForWindow([Diagnostics.Process]$App, [bool]$Visible) {
    for ($i = 0; $i -lt 100; $i++) {
        $App.Refresh()
        if ($App.HasExited) { throw "Blood application exited with $($App.ExitCode)" }
        if (($App.MainWindowHandle -ne [IntPtr]::Zero) -eq $Visible) {
            return $App.MainWindowHandle
        }
        Start-Sleep -Milliseconds 100
    }
    throw "The Blood window did not reach the expected visibility ($Visible)"
}

$fixture = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('better-sonar-smoke-' + [guid]::NewGuid()))
$app = $null
$second = $null
$server = $null
try {
    $rsa = [Security.Cryptography.RSA]::Create(2048)
    $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=localhost', $rsa, 'SHA256', [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $cert = $request.CreateSelfSigned([DateTimeOffset]::Now.AddMinutes(-1), [DateTimeOffset]::Now.AddHours(1))
    $cert.ExportCertificatePem() | Set-Content (Join-Path $fixture.FullName 'cert.pem')
    $rsa.ExportRSAPrivateKeyPem() | Set-Content (Join-Path $fixture.FullName 'key.pem')
    $rsa.Dispose()
    $cert.Dispose()
    $server = Start-Process node -ArgumentList "`"$PSScriptRoot/sonar-fixture.cjs`"" -WindowStyle Hidden -WorkingDirectory $fixture.FullName -PassThru
    $props = Join-Path $fixture.FullName 'SteelSeries/GG/coreProps.json'
    for ($i = 0; $i -lt 100 -and !(Test-Path $props); $i++) { Start-Sleep -Milliseconds 50 }
    if (!(Test-Path $props)) { throw 'Local GG fixture did not start' }
    $settings = New-Item -Path (Join-Path $fixture.FullName 'dev.wooseong.better-sonar.dev') -ItemType Directory
    '{"headsetDeviceId":"d0","speakerDeviceId":"d1","shortcut":"Ctrl+Alt+Shift+F12","autostart":false,"mediaKeysEnabled":false}' |
        Set-Content -LiteralPath (Join-Path $settings.FullName 'settings.json')
    $app = Start-App $true
    Start-Sleep -Milliseconds 700
    $null = Wait-ForWindow $app $false
    $second = Start-App $false
    if (-not $second.WaitForExit(10000) -or $second.ExitCode -ne 0) {
        throw 'The second instance did not exit successfully'
    }
    $window = Wait-ForWindow $app $true
    if ($app.MainWindowTitle -ne 'Better Sonar') { throw "Unexpected window title: $($app.MainWindowTitle)" }

    if (-not [SonarWindow]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'Could not request window close'
    }
    $null = Wait-ForWindow $app $false
    $second = Start-App $false
    if (-not $second.WaitForExit(10000) -or $second.ExitCode -ne 0) {
        throw 'The instance launched after closing the window did not exit successfully'
    }
    $window = Wait-ForWindow $app $true
    $slider = [SonarWindow]::GetDlgItem($window, 30)
    for ($i = 0; $i -lt 100; $i++) {
        if ([SonarWindow]::SendMessageW($slider, 1024, 0, 0).ToInt64() -eq 60) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100) { throw 'Master slider did not load 60% from Sonar' }
    $null = [SonarWindow]::SendMessageW($slider, 1029, 1, 35)
    $null = [SonarWindow]::SendMessageW($window, 276, 8, $slider)
    foreach ($id in 50, 93, 10) {
        $null = [SonarWindow]::SendMessageW([SonarWindow]::GetDlgItem($window, $id), 245, 0, 0)
    }
    $output = [SonarWindow]::GetDlgItem($window, 80)
    $file = Join-Path $settings.FullName 'settings.json'
    for ($i = 0; $i -lt 100; $i++) {
        $saved = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
        if ($saved.layout -and !$saved.layout.visible[0] -and
            [SonarWindow]::SendMessageW($output, 327, 0, 0).ToInt64() -eq 1) { break }
        Start-Sleep -Milliseconds 50
    }
    $requests = Get-Content (Join-Path $fixture.FullName 'requests.txt')
    if ($i -eq 100 -or $saved.headsetDeviceId -ne 'd0') {
        throw "Settings or output selection did not update. Saved $(ConvertTo-Json $saved -Compress) after $requests"
    }
    $expected = @(
        '/volumeSettings/streamer/monitoring/master/volume/0.35'
        '/volumeSettings/streamer/monitoring/master/isMuted/true'
        '/streamRedirections/monitoring/deviceId/d1'
    )
    if (($requests -join ',') -cne ($expected -join ',')) { throw "Unexpected Sonar requests $requests" }
    'Tray lifecycle, volume, mute, output switching and settings passed.'
} finally {
    foreach ($process in @($second, $app, $server)) {
        if ($null -ne $process -and -not $process.HasExited) { Stop-Process -Id $process.Id; $process.WaitForExit() }
    }
    Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
}
