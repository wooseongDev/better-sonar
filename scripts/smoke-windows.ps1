[CmdletBinding()]
param([string]$Binary = 'target/debug/better-sonar.exe', [string]$MockBinary)

$ErrorActionPreference = 'Stop'
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $Binary) 'installer-kind')) {
    throw 'Use an unpackaged build to keep the installed app settings isolated.'
}

Add-Type -AssemblyName UIAutomationClient
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SonarWindow {
    [DllImport("user32.dll")]
    public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")]
    public static extern uint GetDoubleClickTime();
    public static bool HasMenu(IntPtr owner) {
        var thread = GetWindowThreadProcessId(owner, out _);
        var menu = IntPtr.Zero;
        while ((menu = FindWindowExW(IntPtr.Zero, menu, "#32768", null)) != IntPtr.Zero) {
            if (IsWindowVisible(menu) && GetWindowThreadProcessId(menu, out _) == thread) return true;
        }
        return false;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string className, string title);
    public struct Point { public int X, Y; }
    [DllImport("user32.dll")]
    public static extern bool ScreenToClient(IntPtr window, ref Point point);
    [DllImport("user32.dll")]
    public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@

function Find-Control([string]$Name) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    $panel.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Wait-Control([string]$Name) {
    for ($i = 0; $i -lt 100; $i++) {
        $item = Find-Control $Name
        if ($item) { return $item }
        Start-Sleep -Milliseconds 50
    }
    throw "Missing control $Name"
}

function Invoke-Control([string]$Name) {
    $item = Wait-Control $Name
    $item.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

function Show-MixerControl([IntPtr]$Window, [string]$Name, [int]$Direction) {
    $bounds = $panel.Current.BoundingRectangle
    $center = ([int]($bounds.Top + $bounds.Height / 2) -shl 16) -bor [int]($bounds.Left + $bounds.Width / 2)
    $footer = (Wait-Control '종료').Current.BoundingRectangle
    $header = (Wait-Control '다시 연결').Current.BoundingRectangle
    for ($i = 0; $i -lt 30; $i++) {
        $rect = (Wait-Control $Name).Current.BoundingRectangle
        if ($rect.Top -ge $header.Bottom + 45 -and $rect.Bottom -le $footer.Top - 10) { return }
        $null = [SonarWindow]::SendMessageW($Window, 0x020A, (($Direction * 120) -shl 16), $center)
        Start-Sleep -Milliseconds 100
    }
    throw "Could not scroll to $Name ($rect) between $header and $footer"
}

function Set-Volume([IntPtr]$window, [string]$Name) {
    $slider = (Wait-Control $Name).Current.BoundingRectangle
    $point = [SonarWindow+Point]::new()
    # Blood's slider reserves half the thumb width at each end of the track.
    $scale = $slider.Height / 24
    $point.X = [Math]::Floor($slider.Left + 8 * $scale + ($slider.Width - 16 * $scale) * 0.35)
    $point.Y = $slider.Top + $slider.Height / 2
    if (![SonarWindow]::ScreenToClient($window, [ref]$point)) { throw 'Slider coordinates unavailable' }
    $position = ($point.Y -shl 16) -bor $point.X
    $null = [SonarWindow]::SendMessageW($window, 0x201, 1, $position)
    $null = [SonarWindow]::SendMessageW($window, 0x202, 0, $position)
}

function Start-App([bool]$Autostart) {
    $start = [Diagnostics.ProcessStartInfo]::new($Binary)
    $start.UseShellExecute = $false
    $start.Environment['PROGRAMDATA'] = $fixture.FullName
    $start.Environment['APPDATA'] = $fixture.FullName
    $start.Environment['BETTER_SONAR_INSTANCE_SUFFIX'] = $fixture.Name
    if ($Autostart) { $start.ArgumentList.Add('--autostart') }
    [Diagnostics.Process]::Start($start)
}

function Wait-ForWindow([Diagnostics.Process]$App, [bool]$Visible) {
    for ($i = 0; $i -lt 100; $i++) {
        $App.Refresh()
        if ($App.HasExited) { throw "Blood application exited with $($App.ExitCode)" }
        if (($App.MainWindowHandle -ne [IntPtr]::Zero) -eq $Visible) {
            # Exercise scrolling even on large desktops.
            if ($Visible) {
                $scale = [SonarWindow]::GetDpiForWindow($App.MainWindowHandle) / 96
                if (![SonarWindow]::SetWindowPos($App.MainWindowHandle, 0, 0, 0, (760 * $scale), (720 * $scale), 0x14)) {
                    throw 'Could not size the mixer for UI Automation'
                }
            }
            return $App.MainWindowHandle
        }
        Start-Sleep -Milliseconds 100
    }
    throw "The Blood window did not reach the expected visibility ($Visible)"
}

$fixture = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('better-sonar-smoke-' + [guid]::NewGuid()))
$app = $null
$second = $null
$mock = $null
$mockServer = $null
$server = $null
try {
    . "$PSScriptRoot/fixture.ps1"
    $server = Start-SonarFixture $fixture.FullName
    $settings = New-Item -Path (Join-Path $fixture.FullName 'dev.wooseong.better-sonar.dev') -ItemType Directory
    '{"headsetDeviceId":"d0","speakerDeviceId":"d1","shortcut":"Ctrl+Alt+Shift+F12","autostart":false,"mediaKeysEnabled":false,"devHotkeys":true}' |
        Set-Content -LiteralPath (Join-Path $settings.FullName 'settings.json')
    $app = Start-App $true
    Start-Sleep -Milliseconds 700
    $null = Wait-ForWindow $app $false
    $second = Start-App $false
    if (-not $second.WaitForExit(10000) -or $second.ExitCode -ne 0) {
        throw 'The second instance did not exit successfully'
    }
    $window = Wait-ForWindow $app $true
    if ($app.MainWindowTitle -ne 'Better Sonar Dev') { throw "Unexpected window title: $($app.MainWindowTitle)" }

    if (-not [SonarWindow]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'Could not request window close'
    }
    $null = Wait-ForWindow $app $false
    $second = Start-App $false
    if (-not $second.WaitForExit(10000) -or $second.ExitCode -ne 0) {
        throw 'The instance launched after closing the window did not exit successfully'
    }
    $window = Wait-ForWindow $app $true
    $panel = [System.Windows.Automation.AutomationElement]::FromHandle($window)
    $null = Wait-Control '60%'
    Set-Volume $window 'Master 볼륨'
    $null = Wait-Control '35%'
    Invoke-Control 'Master 음소거'
    $null = Wait-Control 'Master 음소거 해제'
    Invoke-Control '테마: 시스템'
    $null = Wait-Control '테마: 어둡게'
    Show-MixerControl $window '출력 전환' -1
    Invoke-Control '출력 전환'
    $file = Join-Path $settings.FullName 'settings.json'
    $speakers = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, 'Speakers')
    for ($i = 0; $i -lt 100; $i++) {
        if ($panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $speakers).Count -eq 3) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100) {
        $requests = Get-Content (Join-Path $fixture.FullName 'requests.txt')
        $button = (Wait-Control '출력 전환').Current.BoundingRectangle
        throw "Output switch failed at $button in $($panel.Current.BoundingRectangle) after $requests"
    }
    Show-MixerControl $window 'Master' 1
    Invoke-Control 'Master'
    for ($i = 0; $i -lt 100; $i++) {
        $saved = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
        if ($saved.theme -eq 'dark' -and $saved.layout -and !$saved.layout.visible[0]) { break }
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
    $owner = [SonarWindow]::FindWindowW('STATIC', "Better Sonar Dev$($fixture.Name)")
    if ($owner -eq [IntPtr]::Zero) { throw 'Tray message window missing' }
    $null = [SonarWindow]::PostMessage($window, 0x0010, 0, 0)
    $null = Wait-ForWindow $app $false
    # Deliver WM_HOTKEY to the isolated instance without sending a system-wide keystroke.
    $null = [SonarWindow]::PostMessage($owner, 0x0312, 1, 0)
    for ($i = 0; $i -lt 100; $i++) {
        $last = Get-Content (Join-Path $fixture.FullName 'requests.txt') -Tail 1
        if ($last -eq '/streamRedirections/monitoring/deviceId/d0') { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100) { throw 'Background hotkey did not switch back to Headset' }
    $null = Wait-ForWindow $app $false
    $null = [SonarWindow]::PostMessage($owner, 0x8001, 1, 0x0202)
    Start-Sleep -Milliseconds ([SonarWindow]::GetDoubleClickTime() + 750)
    if (![SonarWindow]::HasMenu($owner)) { throw 'Single-click mixer menu did not open' }
    $null = [SonarWindow]::SendMessageW($owner, 0x001f, 0, 0)
    for ($i = 0; $i -lt 100 -and [SonarWindow]::HasMenu($owner); $i++) { Start-Sleep -Milliseconds 20 }
    if ([SonarWindow]::HasMenu($owner)) { throw 'Could not dismiss single-click menu' }
    foreach ($waitForMenu in $true, $false) {
        $null = [SonarWindow]::PostMessage($owner, 0x8001, 1, 0x0205)
        if ($waitForMenu) {
            for ($i = 0; $i -lt 100 -and ![SonarWindow]::HasMenu($owner); $i++) { Start-Sleep -Milliseconds 20 }
            if (![SonarWindow]::HasMenu($owner)) { throw 'Tray menu did not open' }
        }
        foreach ($click in 0x0202, 0x0203, 0x0202) {
            $null = [SonarWindow]::PostMessage($owner, 0x8001, 1, $click)
        }
        Start-Sleep -Milliseconds ([SonarWindow]::GetDoubleClickTime() + 500)
        if ([SonarWindow]::HasMenu($owner)) { throw "Tray menu remained after double-click (waitForMenu=$waitForMenu)" }
        $window = Wait-ForWindow $app $true
        if ($waitForMenu) {
            $null = [SonarWindow]::PostMessage($window, 0x0010, 0, 0)
            $null = Wait-ForWindow $app $false
        }
    }
    $panel = [System.Windows.Automation.AutomationElement]::FromHandle($window)
    $null = Wait-Control '테마: 어둡게'
    for ($i = 0; $i -lt 100; $i++) {
        if ($panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $speakers).Count -eq 2) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100) { throw 'Background device change missing after restoring the mixer' }
    $micBefore = (Wait-Control '마이크 입력').Current.BoundingRectangle
    $before = (Wait-Control 'Speakers').Current.BoundingRectangle
    Invoke-Control 'Headset'
    for ($i = 0; $i -lt 60; $i++) {
        $options = $panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $speakers)
        if ($options.Count -eq 1) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($options.Count -ne 1) { throw 'Device list did not open above the mixer' }
    $first = (Wait-Control 'Headset').Current.BoundingRectangle
    if ($first.Top -gt $before.Top + 4 -or $first.Bottom -lt $before.Bottom - 4) { throw 'Device list did not cover the next row' }
    Invoke-Control 'Speakers'
    $null = Wait-Control '35%'
    for ($i = 0; $i -lt 100; $i++) {
        if ($panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $speakers).Count -eq 3) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100) { throw 'Device picker did not switch to Speakers' }
    if ((Wait-Control '마이크 입력').Current.BoundingRectangle -ne $micBefore) { throw 'Picker moved microphone' }
    Invoke-Control '스트리머 모드'
    $null = Wait-Control '42%'
    $null = [SonarWindow]::PostMessage($owner, 0x0312, 1, 0)
    for ($i = 0; $i -lt 100; $i++) {
        if ($panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $speakers).Count -eq 5) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($i -eq 100 -or (Get-Content (Join-Path $fixture.FullName 'requests.txt') -Tail 1) -ne '/classicRedirections/render/deviceId/d1') {
        throw 'Classic shortcut did not switch all render devices'
    }
    Invoke-Control '스트리머 모드'
    $null = Wait-Control 'Master Stream 볼륨'
    if ($MockBinary) {
        $mockRoot = New-Item -ItemType Directory -Path (Join-Path $fixture.FullName 'mock-server')
        $mockServer = Start-SonarFixture $mockRoot.FullName
        $start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $MockBinary).Path)
        $start.UseShellExecute = $false
        $start.Environment['APPDATA'] = $fixture.FullName
        $start.Environment['PROGRAMDATA'] = $fixture.FullName
        $start.Environment['BETTER_SONAR_INSTANCE_SUFFIX'] = $fixture.Name
        $start.Environment['BETTER_SONAR_MOCK_ROOT'] = $mockRoot.FullName
        $mock = [Diagnostics.Process]::Start($start)
        $mockWindow = Wait-ForWindow $mock $true
        if ($mock.MainWindowTitle -ne 'Better Sonar Mock') { throw 'Expected a separate Mock window' }
        $devPanel = $panel
        $panel = [System.Windows.Automation.AutomationElement]::FromHandle($mockWindow)
        $null = Wait-Control '60%'
        if ((Find-Control '로그인 시 시작') -or (Find-Control '업데이트 확인')) { throw 'Mock exposed OS integrations' }
        Invoke-Control '테마: 시스템'
        $null = Wait-Control '테마: 어둡게'
        Invoke-Control '테마: 어둡게'
        $null = Wait-Control '테마: 밝게'
        Invoke-Control 'Master 음소거'
        $null = Wait-Control 'Master 음소거 해제'
        $mockFile = Join-Path $fixture.FullName 'dev.wooseong.better-sonar.mock/settings.json'
        if ((Get-Content $mockFile -Raw | ConvertFrom-Json).theme -ne 'light' -or
            (Get-Content $file -Raw | ConvertFrom-Json).theme -ne 'dark' -or
            (Test-Path (Join-Path $fixture.FullName 'dev.wooseong.better-sonar/settings.json'))) {
            throw 'Settings crossed profile boundaries'
        }
        if ((Get-Content (Join-Path $mockRoot.FullName 'requests.txt') -Tail 1) -ne $expected[1]) {
            throw 'Mock sent a change to the wrong server'
        }
        Invoke-Control 'Master 음소거 해제'
        $null = Wait-Control 'Master 음소거'
        if ((Get-Content (Join-Path $mockRoot.FullName 'requests.txt') -Tail 1) -ne '/volumeSettings/streamer/monitoring/master/isMuted/false') {
            throw 'Speaker icon did not unmute Master'
        }
        Set-Volume $mockWindow 'Master Stream 볼륨'
        $null = Wait-Control '35%'
        Invoke-Control 'Master Stream 음소거'
        $null = Wait-Control 'Master Stream 음소거 해제'
        $null = Wait-Control '60%'
        $null = Wait-Control 'Master 음소거'
        Invoke-Control '스트리머 모드'
        $null = Wait-Control '42%'
        if (Find-Control 'Master Stream 볼륨') { throw 'Stream slider still visible in classic mode' }
        Set-Volume $mockWindow 'Master 볼륨'
        $null = Wait-Control '35%'
        Invoke-Control 'Master 음소거'
        $null = Wait-Control 'Master 음소거 해제'
        Invoke-Control 'Headset'
        $null = Wait-Control 'Speakers'
        Invoke-Control 'Speakers'
        $null = Wait-Control '전체 출력 전환'
        Invoke-Control '스트리머 모드'
        $null = Wait-Control 'Master Stream 음소거 해제'
        $null = Wait-Control '60%'
        $null = Wait-Control '35%'
        $expectedModes = @(
            '/volumeSettings/streamer/streaming/master/volume/0.35'
            '/volumeSettings/streamer/streaming/master/isMuted/true'
            '/mode/classic'
            '/volumeSettings/classic/Master/Volume/0.35'
            '/volumeSettings/classic/Master/Mute/true'
            '/classicRedirections/game/deviceId/d1'
            '/mode/stream'
        )
        $actual = Get-Content (Join-Path $mockRoot.FullName 'requests.txt') -Tail $expectedModes.Count
        if (($actual -join ',') -cne ($expectedModes -join ',')) { throw "Unexpected mode changes $actual" }
        'Classic and Stream controls passed.'
        Invoke-Control '종료'
        if (!$mock.WaitForExit(5000) -or $mock.ExitCode) { throw 'Mock did not exit cleanly' }
        $panel = $devPanel
        $null = Wait-Control '35%'
        'Dev and Mock ran together with independent settings and audio servers.'
    }
    Invoke-Control '종료'
    if (!$app.WaitForExit(5000) -or $app.ExitCode -ne 0) { throw 'Mixer did not exit cleanly' }
    'Tray lifecycle, volume, mute, device selection, hotkey messages and settings passed.'
} finally {
    foreach ($process in @($second, $app, $mock, $mockServer, $server)) {
        if ($null -ne $process -and -not $process.HasExited) { Stop-Process -Id $process.Id; $process.WaitForExit() }
    }
    Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
}
