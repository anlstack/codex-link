# AI Link Check v1.0.1

Windows x64 · 简体中文 / English · MIT

- 将鼠标停在其他应用的任务栏缩略图上时，AI Link Check 的任务栏小窗会保持可见。详情面板仍跟随 Windows 的预览效果。
- 资源管理器重启或小窗重建后，程序会重新应用此设置。如果任务栏盖住小窗，程序会在原位置尝试恢复显示，最多三次，不抢走键盘焦点。
- 无需更改 Windows 的全局设置。全屏应用和自动隐藏任务栏的行为保持不变。

下载 `AILinkCheck-v1.0.1-Windows-x64.zip` 和 `SHA256SUMS.txt`，校验后完整解压。从托盘退出旧版，再运行 `AILinkCheck.exe`。中英文说明见 `README.txt`。

### English

- The AI Link Check taskbar widget stays visible when you hover over another app’s thumbnail in Windows Peek. The details panel still follows the normal preview effect.
- The widget reapplies this setting after Explorer restarts or the widget is recreated. If the taskbar covers it, the widget makes up to three attempts to restore visibility in place without taking keyboard focus.
- No global Windows settings change. Full-screen apps and auto-hidden taskbars keep their existing behavior.

Verify `AILinkCheck-v1.0.1-Windows-x64.zip` against `SHA256SUMS.txt` and extract the entire ZIP. Exit the previous version from the system tray, then run `AILinkCheck.exe`. See `README.txt` for bilingual instructions.

---

# AI Link Check v1.0.0

Windows x64 · 简体中文 / English · MIT

下载 `AILinkCheck-v1.0.0-Windows-x64.zip` 和 `SHA256SUMS.txt`，核对 ZIP 后完整解压。从托盘退出旧版，双击 `AILinkCheck.exe`。双语说明见 `README.txt`。

- Codex Link 更名为 AI Link Check，沿用原有设置和日志目录。
- 支持选择 Codex、Claude、Gemini 常驻监测，以及一次性并行检测三个公开站点。
- 各平台独立保留最近十分钟的样本和手动对话验证状态。真实验证需本机客户端支持且已登录。
- 三种外观均显示平台。启用位置后可显示 IP.SB 地区代码。
- 新日志使用 `YYYY-MM-DD-ai.csv`。记录两位地区代码需要单独开启。
- 网络出口位置查询默认关闭，启用后 IP.SB 可见出口 IP。只有手动验证对话可能消耗平台额度。

### English

Verify `AILinkCheck-v1.0.0-Windows-x64.zip` against `SHA256SUMS.txt`. Exit the previous version, extract the entire ZIP and run `AILinkCheck.exe`. See `README.txt` for bilingual instructions.

- Codex Link is now AI Link Check. Choose Codex, Claude or Gemini for regular checks, or compare all three public sites once.
- Each platform keeps its own ten-minute history and chat result. Only manual chat verification can use your quota and requires a supported, signed-in CLI.
- IP.SB lookups are off by default. When enabled, IP.SB sees your public IP. Logging the two-letter region code requires a separate opt-in.
- Existing settings and log folders are preserved. New logs use `YYYY-MM-DD-ai.csv`.

---

# Codex Link v0.7.1

Windows x64 · 简体中文 / English · MIT

下载 **`CodexLink-v0.7.1-Windows-x64.zip`** 和同页的 `SHA256SUMS.txt` 核对 ZIP。先从托盘退出旧版，再完整解压，双击 `CodexLink.exe`。中英文说明在 `README.txt` 中。GitHub 的 Source code 压缩包只含源码。

- 在「外观」中切换深色、浅色或跟随系统，连接详情和小窗会一起切换。
- 右键小窗或托盘图标，勾选「开机自启动」即可在当前用户登录 Windows 时启动。默认关闭，再次点击可关闭。
- 按住 Ctrl 拖动调整位置，空间不足会自动撤销，不再弹出通知。若仅显示托盘图标，可用「任务栏显示诊断…」或「自动适配任务栏」。
- 可选自动、完整、紧凑和极简四种尺寸，两款工具同时运行时会尝试避让。
- 默认自动检测 ChatGPT 公网站点，可改为「仅手动检测」。只有手动「验证对话」可能消耗 Codex 额度。

### English

Download **`CodexLink-v0.7.1-Windows-x64.zip`** and verify the ZIP against `SHA256SUMS.txt`. Exit the old version from the tray, extract the entire ZIP, then run `CodexLink.exe`. See `README.txt` for bilingual instructions. The Source code archives contain source files only.

- **Appearance** now applies the selected light, dark or system theme to both the widget and connection details.
- Right-click the widget or tray icon to enable **Start at sign-in** for the current user. It is off by default. Select it again to disable it.
- Ctrl + drag to move. Invalid drops are canceled without a notification. Use **Taskbar diagnostics…** or **Auto-fit to taskbar** if only the tray icon appears.
- Choose Automatic, Full, Compact or Minimal. Both widgets can share available taskbar space.
- Public ChatGPT site checks run automatically by default. You can switch to manual checks. Only manual conversation verification may use Codex quota.

---

# Codex Link v0.7.0

Windows x64 · 简体中文 / English · MIT

- 仅看到托盘图标时，右键选择「任务栏显示诊断…」查看原因。「自动适配任务栏」会重新寻找空位，较矮的任务栏可用单行布局。
- 新增四种显示尺寸、六种任务栏定位方式和三种布局优先级。右键小窗或托盘图标即可设置。
- 按住 Ctrl 拖动小窗，按住 Shift 临时关闭磁吸。也可在「调整位置…」中用方向键微调，Enter 保存，Esc 取消。
- SystemPulse v0.8.0 与 Codex Link v0.7.0 可共同分配任务栏空位。临时避让不会改写已确认的位置。
- 运行新版前，请从托盘退出旧版。下载正式版时，请在 Assets 选择 `CodexLink-v0.7.0-Windows-x64.zip`，完整解压后运行 `CodexLink.exe`。GitHub 的 Source code 压缩包只包含源码。默认会自动检测 ChatGPT 公网站点，只有手动「验证对话」可能消耗 Codex 额度。

### English

Right-click the tray icon and choose **Taskbar diagnostics…** if the widget is missing. **Auto-fit to taskbar** checks for space again. Short taskbars can use a single row.

Choose from four sizes, six placement modes and three layout priorities. Ctrl + drag moves the widget. Hold Shift to suspend snapping or choose Adjust position to use the arrow keys, Enter and Esc. Both apps coordinate their positions and remember your preferences independently.

Exit the older instance from the tray. Under Assets, download `CodexLink-v0.7.0-Windows-x64.zip`, extract all files and open `CodexLink.exe`. The Source code archives contain source files only. Site checks run automatically by default. Only Verify chat can use Codex quota.

---

# Codex Link v0.6.0

Windows x64 · 简体中文 / English · MIT

- 打开开始菜单或 Windows 搜索时，小窗保持在任务栏原位。
- 关闭菜单的过渡期间保留原位置，避免两款小窗短暂重叠。
- 主屏全屏应用或任务栏收起时自动隐藏。恢复时若任务栏布局未变，优先使用原位置。
- 新增「日志保留」菜单。新安装默认保留含今天在内的 7 天，可改为 30 天或关闭自动清理。升级旧版本默认保留原日志。
- 手动清理需确认，保留今天的日志。重要记录请先备份。暂停写入与自动清理分别控制。
- 发布前自动检查源码、提交信息与程序中可能包含的隐私数据。
- 先退出旧版，再运行 `CodexLink-v0.6.0-windows-x64.exe`。程序未签名，可使用同一发布中的 `SHA256SUMS.txt` 核对下载文件。
- 默认会自动检测 ChatGPT 公网站点。只有手动「验证对话」可能消耗 Codex 额度。

### English

The widget keeps its taskbar position as Start or Windows Search opens and closes. It holds that space during the transition so the two widgets do not briefly overlap. Fullscreen applications on the primary display still hide the widget. It returns to its previous position if the taskbar layout is unchanged.

New installations keep 7 days of logs including today. Choose 30 days or turn automatic deletion off in **Log retention**. Upgrading from a version without a retention policy keeps existing logs. Manual cleanup asks for confirmation and keeps today's files. Pausing writes and automatic deletion are separate controls.

Release checks now scan tracked files, commit metadata and the executable for likely private data.

Exit the previous version before running the unsigned Windows x64 executable. Check your download against `SHA256SUMS.txt`. Site checks run automatically by default. Only **Verify chat** can use Codex quota.

[上一版本 / Previous release · v0.5.0](https://github.com/anlstack/codex-link/releases/tag/v0.5.0)
