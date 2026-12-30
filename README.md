# Codex Link

简体中文 · [English](README_EN.md)

在 Windows 任务栏查看 ChatGPT 站点的连接情况。遇到 Codex 久未回复时，可以先检查网络，再决定是否发起一次真实对话验证。此工具由社区独立开发，与 OpenAI 无隶属关系。

**[下载 Windows x64 版](https://github.com/anlstack/codex-link/releases/latest)**　·　[更新日志](CHANGELOG.md)　·　[MIT](LICENSE)

<p align="center">
  <img src="assets/taskbar.png" width="208" alt="Codex Link 任务栏小窗">
</p>
<p align="center">
  <img src="assets/overview.png" width="47%" alt="详情面板">
  <img src="assets/verification.png" width="47%" alt="开启可选 VPN 状态及模拟对话验证">
</p>

截图使用程序自身的绘图代码和模拟数据。[查看英文界面](README_EN.md)

## 切换语言

首次运行默认使用简体中文。右键单击任务栏小窗或托盘图标，选择 **语言 / Language → English** 即可切换英文。选择 **简体中文** 可切回。设置立即生效并在下次启动时保留。历史记录和 CSV 列名保持不变。

## 开始菜单与搜索

打开和关闭开始菜单或系统搜索时，小窗保留任务栏内的原位置。窗口不会移到任务栏上方。主屏上运行全屏应用或任务栏收起时，小窗仍自动隐藏。

## 快速开始

1. 在发布页的 **Assets** 中下载同一版本的 EXE 和 `SHA256SUMS.txt`。普通用户只需运行 EXE。
2. 在下载目录打开 PowerShell，执行下方命令，与校验文件中对应的哈希值比对。当前构建未做数字签名。
3. 若旧版还在运行，先通过托盘菜单退出旧版，再双击新文件。任务栏空间不足时可通过通知区域的托盘图标打开。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\CodexLink-v0.6.0-windows-x64.exe
```

示例使用 v0.6.0，其他版本请替换文件名。

## 哪些操作会联网

**启动后默认自动探测。** 不需要 Codex 账号即可查看普通网络状态。只有点击「验证对话」才会尝试使用本机 Codex 登录发起真实请求，可能消耗额度。

| 操作 | 行为 | 如何理解结果 |
| --- | --- | --- |
| 自动探测 | 默认每 30 秒向 `https://chatgpt.com/robots.txt` 发送一次 HTTPS GET，约每 10 分钟在站点根路径尝试匿名 WebSocket 升级 | 最近 10 分钟的延迟、波动和成功率只代表采样时的站点可达性 |
| 重新检测或双击小窗 | 立即尝试上述两种探测，短时间重复点击会合并 | WebSocket 只有收到 HTTP 101 才显示握手成功。显示「未确认」也可能是该路径不支持升级 |
| 验证对话 | 先检查本机 CLI 登录状态，再在空临时目录中请求只回复 `OK` 的临时只读会话 | 成功表示这一次 CLI 请求获得了预期回复，不能保证其他会话或模型的状态 |

右键小窗或托盘图标，打开 **自动检测频率**，可选 30 秒、1 分钟、5 分钟或「仅手动检测」。切换到手动后不再启动定时探测，已开始的请求仍可能完成。本机网卡监测继续运行。若要在首次运行前禁用自动探测，可以提前在下方设置文件中单独写一行 `interval=manual`，保留已有的其他设置。

## 对话验证的条件

程序依次查找当前用户目录下的 `.vscode`、`.vscode-insiders` 和 `.cursor`，使用 `extensions/openai.chatgpt-*/bin/windows-x86_64/codex.exe`。需要该 CLI 能识别 ChatGPT 登录状态，并支持当前验证参数。仅安装独立命令行版本、使用不同扩展目录或其他登录方式时，此项可能不可用。

普通探测不调用模型。测试源码时请单独指定需要运行的测试。**不要直接运行全部忽略的测试**，其中包含真实联网和消耗额度的对话测试。

## 本地数据与退出

- **读取 GlobalProtect 状态与日志** 默认关闭。手动开启后，工具会检查 PanGPS 服务，在可用时读取 `PanGPS.log`，提取已知隧道事件和时间。没有安装服务时，面板显示检测频率。请仅在获准访问这些信息的设备上启用。
- 设置保存在 `%LOCALAPPDATA%\CodexLink\appearance.ini`。默认按日写入 `%LOCALAPPDATA%\CodexLink\logs`，包括时间、网络类型、信号、响应码、延迟和验证结果类别。启用 VPN 选项后还可能包含隧道状态。程序自己的 CSV 不保存完整对话或原始 VPN 日志行。
- 右键取消勾选 **写入本地日志** 即可暂停新 CSV 写入。这项开关独立于自动探测和 VPN 读取。分享前请检查日志内容。
- 按住 Ctrl 拖动小窗可调整位置，右键可更换小窗外观或选择「退出 Codex Link」。

## 日志保留

右键小窗或托盘图标，打开 **日志保留**。新安装默认保留 7 天，包括今天。检测到已有设置或日志目录时，升级会沿用已有选项。旧版没有保留期限，升级后默认关闭自动清理。

- 可选 **保留 7 天**、**保留 30 天** 或 **关闭自动清理**。启用或缩短期限需要确认。程序在启动、跨过本地日期或更换期限后检查过期文件。暂停写入不会关闭自动清理。
- **清理今天以前的日志…** 需要确认。确认后会永久删除本软件日志目录内日期早于今天且文件名、表头均匹配的 CSV。保留今天的文件、当前使用的记录和其他文件。重要记录请提前备份到其他目录。

## 编译与测试

面向 Windows 10 / 11 x64，使用稳定版 Rust 和对应的链接器，无第三方 Rust crate 依赖。不同工具链生成的 EXE 大小可能不同。

```powershell
cargo test --locked --offline
cargo build --release --locked --offline
```

生成文件位于 `target\release\codex-link.exe`。以下两项按需单独执行。第一项测量运行后台采样线程的测试进程，持续 20 秒，不含界面、日志写入和 HTTP 探测。第二项重新生成 `assets/` 下的示例截图。

```powershell
cargo test --release --locked --offline local_worker_profile -- --ignored --nocapture
cargo test --locked --offline preview_png -- --ignored
```

[MIT 许可证](LICENSE) · © 2026 anlstack

## 发布前检查

在仓库根目录的 PowerShell 中，暂存准备提交的文件后运行以下命令。第二条用于核对当前提交和本机构建的 EXE，可按实际构建路径调整。

```powershell
.\scripts\check-privacy.ps1
.\scripts\check-privacy.ps1 -CheckCommit -Binary .\target\release\codex-link.exe
```

标签构建会检查已跟踪的文件、提交信息与待发布程序，命中常见日志文件、个人目录、非隐私邮箱、凭据或会话特征时停止。该检查无法阻止已经推送的源码公开，也不能识别图片中的文字。请在推送前检查暂存内容和截图。
