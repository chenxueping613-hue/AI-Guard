# Privacy · 隐私说明

AI Guard samples process names, IDs, resource counters, network endpoints and file paths on this PC. It checks local installation records and known cache locations. A path, IP address or command entry can identify a person or project. Access events are partial observations.

AI Guard 会抽样进程、资源计数、网络端点和文件路径，并检查本机安装记录和已知缓存位置。路径、地址和命令入口可能暴露身份或项目。访问事件覆盖有限。

## Portable Core · 便携版

Model checks are opt-in. Offline scans read selected JSONL metadata locally. Active checks send synthetic prompts to the confirmed endpoint or client, which may charge for usage. A selected API key is read from the specified environment variable. Third-party clients may use their own accounts, tools and logs. Option P reads selected fields from local client configurations to show model and endpoint hints. Local discovery contacts loopback services only after YES. History and Markdown exports under `%LOCALAPPDATA%\AI-Guard-ModelChecks` may identify models and include usage, scores, numeric samples and comparison statistics. Remove those files separately to clear history.

模型检测需主动选择。离线日志分析在本机进行。主动测试会向确认的服务或客户端发送合成题目，可能产生费用。API 密钥从指定的环境变量读取，第三方客户端可能使用自己的账号、工具和日志。选项 P 从常见客户端配置读取服务地址和型号，显示时省略地址路径。仅在输入 YES 后查询本地模型服务。`%LOCALAPPDATA%\AI-Guard-ModelChecks` 中的历史和 Markdown 摘要可能包含模型名称、用量、评分、数字样本和对比统计。如需清除历史，可单独删除这些报告。

Elevated Core monitoring uses a real-time Windows ETW session for file creation on supported hosts. It retains path hashes for matched process instances in memory and does not write an ETL trace. Type `quit` to end the session.

Daily receive totals are saved in `%LOCALAPPDATA%\AI-Guard-received.json`. Regular monitoring keeps recent path summaries and folder evidence in memory. Console output may contain absolute paths and remote addresses. The optional `--check-project` sample is automatically removed on close. Windows may retain audit records independently. Review your isolation and download directories separately before removal.

在支持的系统上，管理员模式通过 Windows ETW 实时接收新建文件事件，在内存中保留匹配进程的路径哈希，不写入 ETL 跟踪文件。输入 `quit` 结束会话。

Core 将当日接收总量保存在 `%LOCALAPPDATA%\AI-Guard-received.json`。普通监测的路径摘要和目录观测状态保存在内存。控制台可能显示完整路径和远端地址。`--check-project` 只操作专用临时样本，关闭时自动清理，Windows 仍可能保留审核事件。移除时请另行检查隔离工作目录和下载缓存。

## Classic desktop data · 经典桌面版本地数据

Settings, custom rules, history and alerts may persist beside the executable. Daily usage defaults to 90 days and alerts to 2,000 entries. Project protection copies eligible file contents into restore-points in plaintext, including ignored files and potentially secrets. Keep the install directory private. Exported reports and files in the Recycle Bin remain under your control.

设置、自定义规则、历史和报警可能保存在程序旁。日统计默认保留 90 天，报警最多 2000 条。项目保护会明文复制符合条件的文件，包括可能含密钥的忽略文件。请限制安装目录访问权限。导出报告与回收站内容需另行管理。

Radar holds up to 60 recent samples in memory, including selected paths, PIDs and endpoints. Clear the audit timeline or exit to discard this buffer. Sampling continues while the display is paused.

雷达在内存中保留最近 60 次采样，含部分文件路径、PID 和网络端点。清空审计时间线或退出可丢弃这批记录。暂停画面时后台仍会采样。

## Network · 网络

No automatic cloud sync of monitoring data. User-initiated rule updates contact raw.githubusercontent.com. WinGet checks may contact configured package sources. WebView2 and Windows have their own network behavior. Review exports before sharing.

监测数据不会自动云同步。主动更新规则会连接 raw.githubusercontent.com，WinGet 检查可能连接软件源。WebView2 和 Windows 有各自的网络行为。分享前请脱敏。

## Removal · 移除

Disable login startup, quit the app and uninstall. Generated data is retained. Review and back up restore points before manually removing remaining data. Never share a whole installation directory.

先关闭登录启动，退出并卸载。卸载保留运行数据。手动删除前请检查并备份恢复点。请勿公开整个安装目录。
