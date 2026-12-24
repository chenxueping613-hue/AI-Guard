# Core 0.4.0-alpha.20 · Windows x64 prerelease

[Release notes / 详细发布说明](docs/core-alpha.20.md)

- Add opt-in Rust KBF, SWAP and DFA statistical checks with explicit request limits, local evidence, report export and three offline scenarios.
- 新增知识边界指纹、推理档位对照、回答分布检验及可选双模型混合拟合。具体限制见 Core 指南。

# Core 0.4.0-alpha.19 · Local preview

- Run model probes and scoring inside the Rust executable. Compare two targets, reuse a baseline, export a summary or inspect local logs. Older reports remain available through explicit import.
- Add an offline eight-scenario regression demo. Require confirmation for active requests. Evaluate restricted expressions locally instead of executing generated code.

模型检测已集成到 Rust 主程序，增加主动检测、同题双目标对照、历史基线、手动评测和离线自检。无需安装 Python 或原版程序。

# Core 0.4.0-alpha.17

- Attribute new files to monitored processes through real-time Windows ETW. Deduplicate paths shared with audited writes and report collection status in `health`.
- Keep file alerts per process instance and TCP receive alerts per tool. Reject unknown alert settings and protect daily totals against concurrent updates.

管理员模式新增 ETW 实时监测，按进程识别新建文件，与审核写入事件按路径去重。输入 `health` 查看采集状态。提醒设置会检查未知字段，当日流量统计增加并发写入保护。

# Core 0.4.0-alpha.15

- Separate write alerts by process instance. Keep per-tool traffic alerts independent and display byte-accurate threshold crossings.
- Add `health`, `--check-project`, `--only-exe` and `--version`. Preserve distinct target counts for sensitive presets.
- Run Rust tests and verify the extracted portable package in Windows CI.

批量写入按进程实例统计，流量按工具汇总。新增监测体检、指定目录样本验证、只监测指定程序和版本查询。敏感预设会统计不同目标数量。Windows 工作流加入 Rust 测试和便携包验证。

# v0.2.0-beta.1

Activity Radar is now part of the Windows app. Review recent file handles, process write I/O, directory flags and TCP connections. Pause, inspect and replay up to 60 samples without stopping monitoring. The offline demo continues to use simulated data.

活动雷达现已接入 Windows 桌面版。查看文件句柄、进程写入、目录命中和 TCP 连接。支持暂停画面、检查明细和回放最近 60 次采样。独立演示仍使用模拟数据。

Unsigned Windows x64 beta. Requires WebView2. Exit AI Guard before upgrading. Sampling may miss short events and does not prove uploads or physical disk writes.

未签名的 Windows x64 测试版，需要 WebView2。升级前请退出旧版。抽样可能遗漏短时活动，不能证明上传或物理磁盘写入。

# v0.1.0-beta.1

First Windows x64 preview · 首个 Windows x64 预览版

- Inspect AI process trees, write I/O and network connections. 查看进程树、写入和网络连接。
- Review sampled file paths and Procmon exports. 排查文件访问线索。
- Preview cache cleanup and restore selected project files. 预览缓存清理并按需恢复项目文件。
- Fixed packaged collector dispatch. 修复安装版文件抽样入口。

Requires WebView2. Unsigned per-user installer. English localization is partial. Monitoring can miss short events. Process I/O includes non-disk traffic. Backups may contain plaintext secrets. Keep independent backups.

需 WebView2。安装包未签名，按当前用户安装。英文界面尚未完全翻译。短时访问可能漏检，进程 I/O 包含非磁盘活动。恢复点可能包含明文密钥，请另存独立备份。
