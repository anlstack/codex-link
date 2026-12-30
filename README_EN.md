# Codex Link

English · [简体中文](README.md)

Check ChatGPT site connectivity from the Windows taskbar and optionally run a single Codex conversation check. This is an independent community utility with no affiliation with OpenAI.

**[Download for Windows x64](https://github.com/anlstack/codex-link/releases/latest)**　·　[Changelog](CHANGELOG.md)　·　[MIT](LICENSE)

<p align="center">
  <img src="assets/taskbar-en.png" width="208" alt="Codex Link taskbar widget">
</p>
<p align="center">
  <img src="assets/overview-en.png" width="47%" alt="Overview">
  <img src="assets/verification-en.png" width="47%" alt="Optional VPN status and simulated conversation result">
</p>

Screenshots use simulated data rendered by the app.

## Switch to English

The app starts in Simplified Chinese. Right-click the widget or its notification area icon and select **语言 / Language → English**. The change takes effect immediately and is remembered on this PC. Select **简体中文** to switch back. Existing CSV files and their column names stay unchanged.

## Start and Search

If Windows raises the taskbar above the widget, the widget temporarily moves to a free area beside Start or Search when space permits. Closing the menu restores its taskbar position. Fullscreen apps on the primary display and a hidden taskbar still hide the widget.

## Quick start

1. Download the Windows x64 .exe and SHA256SUMS.txt from the same release. The source archives are for developers.
2. In the download folder, run the command below and compare the hash with the line for this file. The build is unsigned.
3. Exit any older instance using the tray menu, then double-click the executable. If the taskbar is full, use the notification area icon.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\CodexLink-v0.5.0-windows-x64.exe
```

Example for v0.5.0. Adjust the file name for other releases.

## When the app goes online

**Automatic probes start on launch by default.** Site checks require no Codex account. Only **Verify chat** attempts a real Codex request using your local sign-in and may consume your allowance.

| Action | Request | Interpretation |
| --- | --- | --- |
| Automatic | HTTPS GET to `https://chatgpt.com/robots.txt` every 30 seconds by default, plus an anonymous WebSocket upgrade attempt at the site root about every 10 minutes | The rolling ten-minute metrics describe sampled site reachability. They cannot establish inference availability. |
| Check again or double-click the widget | Attempt both probes immediately, subject to a short cooldown | Only HTTP 101 confirms the handshake. An unconfirmed result can simply mean the endpoint does not support an upgrade. |
| Verify chat | Check the local CLI sign-in and request a single `OK` reply in a temporary read-only session launched from an empty directory | Success confirms that individual request only. |

Right-click the widget or tray icon and choose **Check interval**. Select 30 seconds, 1 minute, 5 minutes or **Manual only** for manual checks only. An in-flight probe can finish. Local adapter monitoring continues. To start in manual mode on first launch, set `interval=manual` on its own line in the settings file below, keeping any other settings.

## Conversation check requirements

The app looks under `.vscode`, `.vscode-insiders` and `.cursor` in your user directory for `extensions/openai.chatgpt-*/bin/windows-x86_64/codex.exe`. This check requires a CLI that supports the verification flags and reports a ChatGPT sign-in. Standalone CLI installations, custom extension locations and other sign-in methods may be unsupported.

**Do not run every ignored test at once.** Some contact external endpoints or run a real conversation that may use your allowance. Select an individual test by name.

## Data and controls

- **Read GlobalProtect status and logs** is off by default. Enabling it checks the PanGPS service and reads available `PanGPS.log` entries to identify known tunnel events and timestamps. The panel shows the probe interval if the service is absent. Enable this only where permitted.
- Settings live in `%LOCALAPPDATA%\CodexLink\appearance.ini`. Daily CSVs under `%LOCALAPPDATA%\CodexLink\logs` may include timestamps, connection type, signal, response codes, timings, verification outcomes and optional tunnel status. The app's CSVs exclude full conversations and raw VPN log lines.
- Uncheck **Enable local logging** to pause new CSV writes. This is independent of automatic probes and VPN monitoring. Existing files are retained without automatic cleanup. Review them before sharing.
- Use Ctrl + drag to reposition the widget. Right-click for appearance options or **Exit Codex Link** to quit.

## Build and test

Target Windows 10 or 11 x64 with stable Rust and a matching linker. No third-party Rust crates are required. Executable size varies by toolchain.

```powershell
cargo test --locked --offline
cargo build --release --locked --offline
```

Build output is `target\release\codex-link.exe`. Run the following tests individually to profile the local worker for 20 seconds or regenerate the PNGs in `assets/`. The profile covers the test process with the local worker running, without UI, CSV output or HTTP probes.

```powershell
cargo test --release --locked --offline local_worker_profile -- --ignored --nocapture
cargo test --locked --offline preview_png -- --ignored
```

[MIT License](LICENSE) · © 2026 anlstack
