# Security · 安全反馈

For the latest beta, [report a vulnerability privately](https://github.com/chenxueping613-hue/AI-Guard/security/advisories/new). Include the version, Windows build, impact and minimal steps using dummy files. Avoid posting paths, credentials, logs or recovery snapshots publicly.

请通过上方链接私密报告最新测试版安全问题。附版本、影响和虚构数据复现步骤。请勿公开真实路径、密钥、原始日志或恢复点。

Use a standard account for the classic desktop app. The portable Core administrator launcher requests elevation for the Windows Security log and TCP counters. The monitor never turns on system audit policy or adds folder audit rules. Review imported rules, pause only known processes and keep independent backups. AI Guard observes activity and cannot enforce directory restrictions.

经典桌面版建议使用普通用户权限。便携版 Core 的管理员入口为读取 Windows 安全日志和启用 TCP 计数请求提权。监测器不会修改系统审核策略或目录审核条目。核对导入规则，仅暂停已确认的进程，另存独立备份。目录规则用于提醒，无法阻止访问。
