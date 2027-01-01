AI Link Check {{version}}  |  Windows x64  |  {{status}}

使用方法
1. 将 ZIP 全部解压到独立目录。若旧版正在运行，请通过托盘菜单退出。
2. 双击 AILinkCheck.exe。任务栏空间不足时，请从通知区域打开。
3. 默认自动检测 Codex 的公开站点。右键“检测目标”或点击详情页标签切换 Codex、Claude、Gemini。
   “全平台检测”会并行检查三个站点一次，保留常驻选择。右键“自动检测频率”可切换为“仅手动检测”。
   只有手动点击“验证对话”才会发起真实对话验证，可能消耗额度。
4. 设置和网络日志保存在 %LOCALAPPDATA%\CodexLink，升级时无需复制。
   日志可能包含网络状态和延迟，请勿随包分享。退出请使用托盘菜单。
5. 右键小窗或托盘图标，从“语言 / Language”切换中英文。
   “外观”会同步更改小窗和连接详情的明暗主题。
   按住 Ctrl 拖动小窗。位置无效时自动撤销，可在右键菜单选择“自动适配任务栏”。
6. 需要登录后自动运行时，请将文件夹放在固定位置，右键勾选“开机自启动”。
   默认关闭，仅对当前用户生效。再次点击可关闭。移动或删除前请关闭。
   若已移动，在新位置运行后选择“开机自启动（改用当前路径）”。
7. 右键“显示网络出口位置（IP.SB）”可查看估算地区，默认关闭。开启后 IP.SB 会看到请求出口 IP。
   分流时各平台可能使用其他出口。可通过“重新检测”或“全平台检测”刷新。
   新日志为 YYYY-MM-DD-ai.csv。仅单独勾选“日志记录出口地区代码”后才会记录两位代码，始终不记录公网 IP 和城市。
8. 手动验证需要对应的 Codex 插件、Claude Code 或 Gemini CLI 已安装且已登录。站点可达不能保证实际对话成功。

外部 SHA256SUMS.txt 用于校验 ZIP，包内同名文件用于校验解压后的文件。

Quick start
Extract all files to a separate folder. Exit any older instance from the tray.
Double-click AILinkCheck.exe. Use the tray icon if the widget is hidden.
Use Monitor or the tabs to select Codex (default), Claude or Gemini.
Check all platforms runs a one-time parallel site check and keeps your selection.
Choose manual checks from the tray menu to turn off periodic probes.
Only Verify chat initiates a real conversation and may consume quota.
It requires the Codex extension, Claude Code or Gemini CLI with a working login.
Settings and network logs stay under %LOCALAPPDATA%\CodexLink. Keep logs private.
Right-click the tray icon and choose 语言 / Language > English.
Appearance changes the theme of both the widget and the details panel.
Ctrl + drag to move the widget. Invalid drops are canceled quietly.
Use Auto-fit to taskbar from the tray menu if needed.
Show exit location (IP.SB) is off by default. IP.SB sees the lookup's public IP.
Split tunneling can change the exit. The optional Log exit country code setting
adds the two-letter code to YYYY-MM-DD-ai.csv. Public IP and city are never logged.
Choose Check again to refresh the location in manual mode.

To launch at login, keep the folder in a permanent location and select
Start at sign-in in the tray menu. It is off by default and applies only
to the current user. Select it again to turn it off before moving or deleting
the app. If already moved, choose Start at sign-in (use this copy).

The external SHA256SUMS.txt covers the ZIP. The copy inside covers its contents.

https://github.com/anlstack/ai-link-check
