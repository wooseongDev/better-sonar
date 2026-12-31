<p align="center">
  <img src="./assets/icon.png" width="80" height="80" alt="Better Sonar icon">
</p>

<h1 align="center">Better Sonar</h1>

<p align="center">A lightweight Windows tray mixer for SteelSeries Sonar.</p>

<p align="center">
  <a href="https://github.com/wooseongDev/better-sonar/releases/latest"><strong>Download for Windows</strong></a>
</p>

<p align="center">Supports Classic and Streamer modes in SteelSeries GG Sonar.</p>

## Features

- **Mix from the tray.** Left-click the icon to adjust Classic or Personal volume and mute individual channels. Use the checkboxes to choose which channels appear in the tray. Hiding a channel leaves its audio unchanged.
- **Open the full mixer.** Double-click the icon to switch modes and adjust volume and mute independently for Personal Mix and Stream Mix. Changes to Stream Mix affect the broadcast. The Personal Mic slider controls how much of your own voice you hear. Use your calling app to mute yourself in a call.
- **Switch outputs quickly.** Choose two quick-switch outputs in the mixer and switch between them with a global shortcut. In Classic mode this changes all four playback outputs together. In Streamer mode it changes only Personal Mix.
- **Choose devices from the tray.** Right-click to choose a microphone and set outputs per channel in Classic mode or per mix in Streamer mode.
- **Control volume with media keys.** Use Windows media keys to mute, unmute, or adjust the Classic or Personal Mix volume.
- **Keep shortcuts active in the background.** Closing the window hides the app to the tray. You can also start the app automatically when you sign in to Windows.
- **Reconnect and update.** Better Sonar automatically tries to reconnect when it loses its connection to Sonar. Only installed copies check for and install updates.

## Development profiles

Run these commands from PowerShell 7 with the build tools listed below. Mock also requires Node.js.

| Command | Tray | Audio | Settings under %APPDATA% |
|---|---|---|---|
| Installed Better Sonar | Headset | Live | `dev.wooseong.better-sonar` |
| `./scripts/dev.ps1` | Blue D | Live | `dev.wooseong.better-sonar.dev` |
| `./scripts/dev.ps1 -Mock` | Purple M | Local fixture | `dev.wooseong.better-sonar.mock` |

Each profile has its own single-instance lock. **Dev changes the same live audio as the installed app.** Global shortcuts and media keys start disabled in Dev. To test them, enable the Dev switch, choose an unused shortcut and save. Dev has a separate login entry.

Mock runs a temporary local GG and Sonar server. It never registers global shortcuts or starts at login. Keep the terminal open and choose Exit from the tray to stop the server. Audio resets on each launch. UI preferences persist.

Use `-NoBuild` to reopen an existing profile or run its last build. Use `-Watch` to automatically rebuild and restart on `.blood` edits. Exit that profile before rebuilding without `-Watch`. The default `sonar.main` entry uses the installed profile only next to an `installer-kind` marker.

## Build on Windows x64

Use Blood 0.0.28, Clang 16 or later with LLD, and Visual Studio Build Tools with the C++ desktop workload and Windows SDK. The smoke test uses PowerShell 7 and Node.js for a local GG and Sonar fixture.

```powershell
./scripts/install-blood.ps1
$env:PATH = "$PWD\.toolchain\0.0.28\bin;$env:PATH"
$env:BLOOD_CPU = 'x86-64'
New-Item -ItemType Directory -Force target/debug
blood run tools/sync_version.blood -- --check
blood check --all-errors
blood lint
blood lint --dead --entry sonar.main --entry sonar.dev.main --entry sonar.mock.main
blood test
blood build -o target/debug/better-sonar.exe
blood build sonar.mock.main -o target/debug/better-sonar-mock.exe
./scripts/smoke-windows.ps1 -MockBinary target/debug/better-sonar-mock.exe
```

`./scripts/install-blood.ps1` installs the pinned Blood toolchain into `.toolchain/0.0.28` (outside the compiler's source scan) and fetches package dependencies. `./scripts/dev.ps1` picks up `.toolchain/0.0.28/bin` automatically.

The smoke test uses an isolated instance and temporary settings. Development builds store settings separately from installed copies.
