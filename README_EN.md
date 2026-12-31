# Codex Link

English · [简体中文](README.md)

Check ChatGPT site connectivity from the Windows taskbar and optionally run a single Codex conversation check. This is an independent community utility with no affiliation with OpenAI.

**[Download for Windows x64](https://github.com/anlstack/codex-link/releases/latest)**　·　[Changelog](CHANGELOG.md)　·　[MIT](LICENSE)

> **Portable v0.7.1**　[CodexLink-v0.7.1-Windows-x64.zip](https://github.com/anlstack/codex-link/releases/download/v0.7.1/CodexLink-v0.7.1-Windows-x64.zip) · [SHA-256 checksums](https://github.com/anlstack/codex-link/releases/download/v0.7.1/SHA256SUMS.txt)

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

## Start at sign-in

Extract the folder to a permanent location. Right-click the widget or tray icon and select **Start at sign-in**. This option is off by default and applies only to the current Windows account. Select it again to turn it off. With the default check interval, public ChatGPT site checks will start at sign-in.

Turn it off before moving or deleting the app. If you already moved the folder, open the copy you want to keep and choose **Start at sign-in (use this copy)**. Each app has its own setting.

## Position and size

Choose a light, dark or system theme under **Appearance**. The widget and connection details panel use the same theme.

Watch the outline while dragging. If the widget cannot fit, it returns to its previous position without a notification.

Right-click the widget or tray icon. **Widget size** offers Automatic, Full, Compact and Minimal independently of the appearance settings. **Taskbar position** offers free placement, the left edge, either side of the app buttons, before the notification area or the largest free space.

- **Ctrl + drag** moves a locked widget. Release to save. Unlock to drag directly, or hold **Shift** while dragging to suspend snapping.
- Choose **Adjust position…** and use **← / →** to move one screen pixel at a time. **Enter** saves and **Esc** cancels. A blue outline starts the edit. Green means the widget fits, amber means it will shrink, and red cancels the drop.
- Under **Taskbar position → Layout priority**, choose Keep position, Keep full size or Save space. If a fixed size cannot fit, use the tray icon to switch back to Automatic.
- Temporary moves around obstacles preserve the saved position. If you disable this option and your chosen free position is blocked, the widget hides until space returns. **Reset layout** restores the default size, position, lock and snapping settings.

SystemPulse v0.8.1 and Codex Link v0.7.1 run independently. With default settings they try to place Codex Link on the left and SystemPulse on the right, using separate gaps or smaller layouts when needed. Each app keeps its own preferences.

## Start and Search

The widget stays in its taskbar slot when you open or close Start or Search. Fullscreen apps on the primary display and a hidden taskbar still hide the widget.

## If only the tray icon appears

Right-click the tray icon and choose **Taskbar diagnostics…** to see the status, primary taskbar size, scaling and available space. Choose **Yes** or select **Auto-fit to taskbar** to enable the widget, reset its position and scan again. The diagnostic summary stays on this PC.

- On a horizontal primary taskbar at 100% scale, the two-row widget scales down at heights of 36–41 px. At 24–35 px it uses one row. Narrow gaps can also trigger a smaller layout, down to 76 × 24 px. The smallest layout shows a status dot and latency.
- If the button layout is unavailable, the app checks native windows and exposed taskbar space. It stays in the tray if it cannot verify a safe slot. Try collapsing the search box, unpinning some apps or temporarily disabling taskbar customizations before fitting again.

## Quick start

1. From **Assets**, download `CodexLink-v<version>-Windows-x64.zip` and `SHA256SUMS.txt` from the same release. The **Source code** archives contain source files. Older releases may offer a standalone EXE.
2. Open PowerShell in your download folder. Run the command below and enter the ZIP or legacy EXE filename. Compare the SHA-256 value with the matching line in the release checksum file. Stop if the values differ.
3. Choose **Extract All** for a ZIP. Exit any older instance from the tray, open the extracted `CodexLink` folder, and double-click `CodexLink.exe`. No installation is required. If the widget is hidden, use the notification area icon.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath (Read-Host 'Downloaded filename')
```

The ZIP includes bilingual instructions in `README.txt`, the license in `LICENSE.txt`, and an internal `SHA256SUMS.txt` for checking the three extracted files. Settings and logs stay on this PC across upgrades.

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
- Uncheck **Enable local logging** to pause new CSV writes. This is independent of automatic probes and VPN monitoring. Review them before sharing.
- Use Ctrl + drag to reposition the widget. Right-click for appearance options or **Exit Codex Link** to quit.

## Log retention

Right-click the widget or tray icon and choose **Log retention**. A fresh installation keeps 7 calendar days including today. Upgrades keep a saved policy. When older settings or a log directory exist without a policy, automatic deletion stays off.

- Choose **Keep 7 days**, **Keep 30 days** or **Never auto-delete**. Enabling deletion or shortening the period requires confirmation. The app checks at startup, on local date changes and when the policy changes. Pausing new writes has no effect on retention.
- **Delete logs before today…** asks before permanently deleting older CSVs with recognized filenames and headers in this app's log folder. Today's files, active records and unrelated files stay in place. Back up important logs outside the folder first.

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

## Pre-release checks

After staging the intended files, run these commands from the repository root in PowerShell. Use the second command after committing and building. Adjust the binary path if necessary.

```powershell
.\scripts\check-privacy.ps1
.\scripts\check-privacy.ps1 -CheckCommit -Binary .\target\release\codex-link.exe
```

Tag builds scan tracked files, commit metadata and the release executable. Common local files, user paths, private email addresses, credentials and conversation indicators stop packaging. The checks cannot undo a public push or read text in screenshots. Review the index and images before pushing.
