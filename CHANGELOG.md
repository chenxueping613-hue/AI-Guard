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
