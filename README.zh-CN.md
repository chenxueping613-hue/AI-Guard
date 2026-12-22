# AI Guard

[English](README.md) · [隐私](PRIVACY.md) · [安全反馈](SECURITY.md) · [贡献指南](CONTRIBUTING.md) · [MIT](LICENSE)

## AI Guard Core 0.4.0-alpha.15 · Windows x64

AI Guard 在本机观察 AI 工具的文件活动和 TCP 流量。两个同名进程各写入 15 个路径时，默认不会触发批量写入提醒。一个进程达到 30 个路径才会触发。60 秒接收超过 200 MB、当日超过 500 MB 的提醒按工具合计。下图来自 Windows 实测，使用受控进程和虚构文件。

![同一测试进程写入 30 个路径并接收 1 字节](docs/core-15-write.png)
![测试进程触发的跨工具提醒，目标为临时样本](docs/core-15-sensitive.png)

本分支提供 alpha.15 源码。下方下载链接为已发布的 **alpha.14**，本节的新命令适用于 alpha.15。可按[构建说明](native/README.md)生成便携包。

**[下载旧版 alpha.14 便携包](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.14/AI-Guard-Core-0.4.0-alpha.14-Windows-x64.zip)** · [SHA256 校验文件](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.14/SHA256SUMS.txt) · [发布说明](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.4.0-alpha.14) · [使用指南](native/CORE.md)

1. 完整解压，核对包内校验文件。打开 PowerShell，运行 `.\ai-guard-core.exe --version`。
2. 双击 **AI Guard - 管理员监测.cmd**，同意 Windows 授权以读取安全日志和 TCP 计数。启动入口使用系统自带的 Windows PowerShell。
3. 双击 **修改提醒设置.cmd** 调整阈值。在 `rules.example.json` 中填写允许目录和敏感目录，保存后重启监测。默认允许目录为空，不判定范围外访问。

短连接可能漏报。将文件写入归属到具体工具需要启用 Windows 文件审核并配置目录审核规则。仅凭接收流量和文件写入无法确认实际下载。

### 首次运行检查

监测时输入 `health` 查看按工具和允许目录区分的读写状态。要验证一个具体目录，可在管理员 PowerShell 运行 `.\ai-guard-core.exe --check-project "D:\MyProject"`。请替换为允许创建临时样本的本机目录。样本关闭时自动清理。

以管理员身份打开 PowerShell，进入解压目录，运行 `.\ai-guard-core.exe --diagnose`。

| 看到的结果 | 下一步 |
| --- | --- |
| TCP 回环测试显示收发字节数 | 本机计数测试通过。要查看实际连接，在工具联网时到监测窗口输入 `net`。 |
| 能读取安全日志，却看不到文件事件 | 检查 Windows“审核文件系统”是否启用了成功审核，以及目标目录是否配置了审核条目。Core 不会修改这些设置。 |
| 访问项目外的文件却没有提醒 | 在 `rules.example.json` 的 `allowed` 数组中加入项目绝对路径，重启监测。该数组为空时不检查范围外访问。 |

当一个 AI 工具读取另一个工具的登录文件时，Core 可以发出提醒。请先核对进程 ID 和相对路径。仅凭读取事件无法判断数据是否已发送到外部。

### 按任务隔离

`--isolate` 使用 Windows AppContainer 启动新任务，默认不申请联网能力。已运行的软件不会自动进入隔离。用 `--check-isolation` 做无账号自检时会尝试连接公共测试站点。`--fetch` 支持经确认后下载，`--managed` 可将授权副本交给隔离任务。详见[中文说明](native/CORE.md)和[英文指南](native/CORE.en.md)。

## 经典桌面版 · 0.2.0-beta.1

下方截图、安装包和 Python 启动说明适用于经典桌面版。新版 Core 便携包独立运行。

![安装版监测总览，使用模拟数据](docs/zh.png)

## 桌面版活动雷达

打开左侧「活动雷达」，查看文件句柄、进程写入、目录命中和已建立的 TCP 连接。在「访问审计 → 文件访问」添加允许目录。目录命中统计敏感目录和范围外的句柄。进程写入包含管道与网络活动，连接本身不能证明上传。

点击采样摘录暂停画面，可查看 PID、文件路径或端点。拖动时间轴或按每秒一帧回放最近 60 次采样，点击「返回实时」继续跟踪。每类最多展示两条，点击顶部指标打开相应的当前页面。后台采样在回放时继续。文件抽样有独立时间戳，横线表示数据不可用。

![桌面版活动雷达，使用测试数据](docs/radar-zh.png)

## 独立演示 · 模拟数据

使用 GitHub Copilot Fusion 制作。模拟助手先在工作区外打开文件，随后建立网络连接。仅凭两次事件的时间关系，无法判断文件是否上传。

[![AI 行为雷达模拟时间线，14 秒](docs/activity-radar.gif)](demos/activity-radar/AI-Guard-Activity-Radar.mp4)

[下载离线演示](https://github.com/chenxueping613-hue/AI-Guard/raw/refs/heads/main/demos/activity-radar/index.html) · [下载视频（MP4，14 秒）](https://github.com/chenxueping613-hue/AI-Guard/raw/refs/heads/main/demos/activity-radar/AI-Guard-Activity-Radar.mp4) · [查看源码](demos/activity-radar/index.html)

用浏览器打开下载的 HTML，点击 **Play**。第 12 秒自动暂停后，分别点击第 8 秒和第 10 秒的事件，对比两条记录。演示独立于 Windows 桌面版运行，只使用模拟数据。

## 经典桌面版下载安装

从 [Windows x64 测试版](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.2.0-beta.1) 下载 EXE 和 SHA256SUMS.txt。安装包未签名，请使用 PowerShell 的 Get-FileHash 核对 SHA256。需要 WebView2。安装到当前用户私有、可写目录，从开始菜单启动。卸载保留运行数据。

## 功能演示

在「文件访问」设置允许范围，在「隐私保护」添加敏感目录。打开测试项目后，查看「审计时间线」中是否出现范围外记录，再对照同一时间的网络连接。以下为模拟数据，规则只提醒，不拦截。

![隐私保护示例](docs/privacy.png)

## 源码启动

从源码启动需要 Windows x64、Python 3.12（含 Tk）和 Microsoft Edge WebView2 Runtime。在可写目录中打开 PowerShell，执行以下命令。

```powershell
git clone https://github.com/chenxueping613-hue/AI-Guard.git
cd AI-Guard
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\start.cmd
```

以后双击 start.cmd 即可启动。监测历史、设置和项目备份保存在本机程序目录，已列入 Git 忽略规则。首次运行可在「文件访问」中添加允许目录。

## 项目保护

在「项目保护 → 项目恢复」选择项目并保护。程序先创建本地恢复点，再监听选中目录。每 15 分钟按文件大小、修改时间和文件标识检查一次变化，有变化时备份。退出程序或点击停止监听会结束当前保护。对重要操作可手动新增恢复点。

- 单击一行选中恢复点，再点比较。进入文件差异后，可预览文本改动、恢复一项或批量恢复已修改及已删除的文件。新增文件保留。恢复前自动创建回退点。单文件替换是原子的，批量恢复中途出错会报告已完成数量及回退点。
- 内容备份位于程序目录的 restore-points，默认额度 1024 MiB。包括未跟踪、被 Git 忽略的文件和可能的私密配置，明文保存在本机。超过 64 MiB 的文件、链接、硬链接、版本库元数据、常见虚拟环境和部分构建缓存会跳过。超过两万个候选文件时请缩小范围。文件权限、时间和 Git 索引不在恢复范围内。
- 在备份额度中修改总上限。清理过期点会保留每个项目最新的一份，确认后将其余过期点移入回收站。

## 用量与取证

- 「工具中心 → 进程树」按最近的已识别父进程显示子进程。可手选程序启动、查看目录、短时暂停或请求关闭可见窗口。「软件版本」显示运行程序文件版本、同 PID 服务和按需启动的 WinGet 更新检查。
- 「访问审计 → 文件溯源」显示当前监听项目的目录变动。目录事件可能合并，无法归属的操作显示未归属。Windows 4663 可补充读取、写入、追加及删除权限使用记录。可导入 Procmon 英文 CSV，需 Time of Day、Process Name、PID、Operation、Result、Path 和 Detail。保留本次会话最近 4000 条操作。
- 「隐私保护 → 风险分析」显示新公网地址、敏感句柄、项目文件频繁变化、写入速率偏离近期基线和日预算提醒。导入 Procmon 后检查同工具同 PID 在敏感读取后 30 秒内的发送事件，以及同一文件累计 100 次写入。关联结果是排查线索。每日预算统计进程写 I/O，设 0 关闭。
- 「网络活动 → 连接流量」使用 Windows IPv4 TCP 扩展统计。可在已具备管理员权限的会话中主动请求开启。连接需连续两次取得计数才可计算差值。计数只覆盖可读连接，未覆盖的数据显示横线。
- 「资源监控 → 用量趋势」提供日、周、月汇总，默认保留 90 天。「用量报告」支持导入 UTF-8 CSV，表头为 date,tool,tokens,cost,currency，日期使用 YYYY-MM-DD。费用按日期、工具及币种汇总，账单仅供当前会话查看或导出。
- 「存储管理」可查看空间比例、按缓存内最新修改时间选择 30 天未变动项，或扫描手选项目中的重复文件。重复项单独确认，回收前重新核对 SHA256 和其他副本。
- 设置页支持悬浮窗、导入导出监测阈值及目录规则。配置可能包括私人路径。程序不自动同步到云端。

## 桌面版

新版使用 WebView2、Lucide、ECharts 和 Barlow Condensed，本地资源及许可在 assets 目录。主视觉线束为装饰，四张趋势图使用实时采样。

- 资源排行支持点击列头排序。CPU 按整机逻辑核心数归一化，RAM 为进程工作集。GPU 为该进程最忙引擎的使用率，VRAM 为专用显存计数，约 10 秒更新。缺少计数器显示横线。资源历史为本次会话累计，日统计保留 90 天，报警保留 2000 条。
- 顶部显示匹配进程的写 I/O、Windows 整机磁盘读写和网卡上传下载。连续写入报警附最近十分钟内采集的累计量。日志同步变化只能作为排查线索。
- 流量核算导入英文 Procmon CSV，按已知进程名汇总本地盘符路径的 ReadFile / WriteFile，以及 TCP 和 UDP 收发事件中的 Length。只计算捕获范围内的字节，包含本地回环。
- 空间分析按需统计已知会话、临时数据、模型、日志及产物目录。仅统计元数据。未覆盖所有自定义路径。文件抽样会略过句柄数达到 1500 的 ChatGPT 进程，以规避本机原生库崩溃。
- 设置中可选择登录启动、隐藏到托盘及保存当前报警阈值。English 覆盖导航和主要操作，部分详情与异常提示仍使用中文。选择隐私保护预设会立即保存路径规则。

## 文件访问

打开「文件访问」→「添加允许目录」，选择实际工作区，可以添加多个。再用「添加敏感目录」指定私人资料等目录。默认敏感清单包含当前用户的 .ssh、.aws、.azure、.kube、.gnupg。敏感目录优先。未指定允许目录时只检查敏感目录。规则按 Windows 路径文本匹配，目录联接、符号链接、短路径等别名可能漏报。

实时抽样匹配 Codex、Claude、Antigravity、Cursor、Trae 等已知进程名和可追踪的子进程，显示实际进程和 PID。工具启动的终端也可能包含用户自己的操作。新发现敏感文件句柄会报警。设置允许目录后，第一批用作基线，后续同一进程 30 秒内新发现至少 20 个不同范围外路径时报警。近期命中在内存保留 300 项。应用缓存和运行库常位于项目外。

短暂打开、目录枚举、无权限进程和部分 Windows 句柄可能漏检。打开文件不能证明读取内容、上传或操作意图。需要更精确的记录时，在 Microsoft Process Monitor 中按目标进程名过滤，短时间捕获 ReadFile 和 QueryDirectory 后导出带英文标题的 UTF-8 或 UTF-16 CSV。导入器仅显示已知进程名的成功事件。QueryDirectory 表示查询目录，ReadFile 表示文件读取。此工具不拦截文件访问。

## 流量与 I/O

活跃时约每 3 秒采样，未发现目标时约每 15 秒采样。网络速度为全机网卡合计，虚拟网卡可能重复计数。连接页显示匹配进程的当前 TCP 端点，无法确定传输内容及每个进程的上传量。进程 I/O 包含文件、管道和网络，不等于 SSD 写入。主表按进程名统计，今日和本月为同名工具合计。曲线依次保留最近 120 个样本。硬盘健康来自 Windows，可选 smartctl 用于读取可访问的 NVMe 主机累计写入。

持续三次达到阈值触发报警。任务日志采用 Antigravity 默认目录下大于等于 10 MB 的 task-*.log 修改时间连续变化作为线索。自动暂停默认关闭，仅针对已识别 AI 主进程名的写 I/O 报警，正常运行下最多约 15 秒。暂停会影响任务，若监测程序被强制结束，可能需手动恢复目标进程。

目录规则写入本地 rules.json。history.db 保存日累计和报警，日志报警可能含本机路径。约每分钟和正常关闭时写入，异常退出可能遗漏最近数据。导出 CSV 含累计及报警，分享前检查路径。程序不主动上传数据。

## 审计时间线

首次抽样显示已打开文件，后续显示新观察到的句柄路径。每条记录关联同一 PID、进程创建之后、距离观测时间 5 秒内最近一次可用的 TCP 快照。显示的连接可能来自本机、代理或远端。不能据此判断文件已上传。窗口按发现顺序展示，最多保留 1500 条，可筛选、清空或导出。导出的 CSV 含完整路径和 IP，请妥善保管。

使用 pywin32 查询 Windows 安全日志。读取 4663 需要当前账户有读取权限，且系统和目标对象已启用对应审计。程序不会更改系统设置。仅查询启动后最近 60 秒内已知进程名的文件对象事件，访问掩码包含 ReadData / ListDirectory 时记录。繁忙系统可能漏记。权限不足时仍保留句柄抽样。短暂读取和目录枚举可能无法捕捉。

## 缓存清理

Windows 10/11 清理功能需要 pywin32，可运行 `python -m pip install psutil pywin32`。AI 工作缓存扫描当前用户 Antigravity、Claude、Codex、Cursor 和两个 Trae 版本的常见网页、代码与图形缓存目录。添加具体项目后也会查找 __pycache__、pytest、ruff、mypy、Parcel 缓存。项目缓存可能由开发者或 AI 生成，清理前请停止相关构建。

全部缓存模式还覆盖 Chrome、Edge、Brave、Firefox、部分桌面应用和 pip、npm、uv 的已知缓存路径。覆盖范围取决于安装位置和版本。默认无勾选，匹配到运行进程的客户端会锁定。确认后通过 Windows 回收站处理。清空回收站前文件可能仍占空间。

## 工具中心

启动和「重新发现」会检查卸载注册表、当前用户商店包、PATH 命令入口和已知缓存。运行状态、I/O 和 TCP 随采样刷新。仅缓存表示可能有残留文件。命令入口和安装记录无法保证程序一定能运行。自定义工具按文件名匹配，支持同名进程监控。部分 Node CLI 按脚本路径识别。文件抽样在独立进程执行，出现 Windows 访问冲突时在本次会话跳过相关 PID 再试。

「添加工具」选择 exe 后填写名称。也可以导入 UTF-8 JSON，例如 `{"Example AI":"example-ai.exe"}`。GitHub 更新使用你提供的 raw.githubusercontent.com 原始 JSON 链接。预览确认后合并到本地 custom-tools.json，重名自定义项更新进程名。导入只影响工具识别，清理目录仍由内置清单控制。未配置默认在线仓库。
