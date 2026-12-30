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
