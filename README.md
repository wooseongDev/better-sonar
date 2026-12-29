<p align="center">
  <img src="./assets/icon.png" width="80" height="80" alt="Better Sonar icon">
</p>

<h1 align="center">Better Sonar</h1>

<p align="center">A lightweight Windows tray mixer for SteelSeries Sonar.</p>

<p align="center">
  <a href="https://github.com/wooseongDev/better-sonar/releases/latest"><strong>Download for Windows</strong></a>
</p>

<p align="center">Requires Sonar for Streamers to be enabled in SteelSeries GG.</p>

## Features

- **Mix from the tray.** Left-click the icon to adjust Personal volume or mute individual channels. Use the checkboxes and up arrows in the mixer to choose and reorder Master, Game, Chat, Media, Aux and Mic. Hiding a channel leaves its audio unchanged.
- **Open the full mixer.** Double-click the icon to see all channels and inspect the read-only Stream mix. The Personal Mic slider controls how much of your own voice you hear. Use your calling app to mute yourself in a call.
- **Switch outputs quickly.** Choose two quick-switch outputs in the mixer and switch between them with a global shortcut.
- **Choose devices from the tray.** Right-click to select outputs for Personal Mix and Stream Mix and choose a microphone input.
- **Control volume with media keys.** Use Windows media keys to mute, unmute, or adjust the Personal Mix volume.
- **Keep shortcuts active in the background.** Closing the window hides the app to the tray. You can also start the app automatically when you sign in to Windows.
- **Reconnect and update.** Better Sonar automatically tries to reconnect when it loses its connection to Sonar. Installed copies verify and launch updates in the app. Unpackaged builds open the releases page.

## Build on Windows x64

Use Blood 0.0.26, Clang 16 or later with LLD, and Visual Studio Build Tools with the C++ desktop workload and Windows SDK. The smoke test uses PowerShell 7 and Node.js for a local GG and Sonar fixture.

```powershell
$env:BLOOD_CPU = 'x86-64'
New-Item -ItemType Directory -Force target/debug
blood test
blood build -o target/debug/better-sonar.exe
./scripts/smoke-windows.ps1
```

Run the smoke test with Better Sonar closed. The app uses a single instance per Windows session. Development builds store settings separately from installed copies.
