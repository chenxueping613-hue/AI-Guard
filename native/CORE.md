# AI Guard Core 0.4.0-alpha.15

独立 Windows x64 控制台程序。只需 ai-guard-core.exe，无需 Python、WebView2 或 guard_core.dll。默认启动后每三秒采样，关闭窗口后停止。旧桌面程序仍使用原有兼容后台。

## 第一次使用

完整解压到新目录。可用 PowerShell 的 `Get-FileHash .\ai-guard-core.exe` 核对包内 SHA256SUMS.txt。双击“AI Guard - 管理员监测.cmd”，按需批准 Windows 提权。普通权限也能启动 EXE，但部分计数和安全日志可能不可用。默认只观察。

| 在监测窗口输入 | 如何看结果 |
| --- | --- |
| `list` | 核对直接匹配的工具、PID 和程序路径。进程名无法证明身份。 |
| `health` | 查看 TCP 可测数、日志权限、文件审核策略及每个工具对应的允许目录。 |
| `net` 和 `usage` | 前者显示最近两次采样间的流量，后者显示当日已测接收量。 |
| `quit` | 保存当日计数并正常退出。 |

**未验证**表示本次运行尚未匹配到目标目录的读写位。其他目录产生事件、日志可读取、审核已开启，都不足以确认某个项目受到了监测。“已见读写位”可能来自不同文件。出现权限问题、单轮达到 256 条扫描上限或采样长时间停顿时，先检查监测缺口。计数不可用和实测 0 B 分开显示。

### 验证本机和指定目录

在管理员 PowerShell 中进入程序目录。第一条检查本机能力。第二条中的路径请替换为你允许创建临时文件的现有目录。最后一条仅列出版本。

```powershell
.\ai-guard-core.exe --diagnose
.\ai-guard-core.exe --check-project "D:\MyProject"
.\ai-guard-core.exe --version
```

目录体检只在本地固定盘的普通目录中建立一个全新样本，拒绝重解析点。它通过新句柄读写同一文件，关闭后自动清理，最多等待约 6 秒核对本进程的 4663 事件。看到读位和写位才返回 0。没有权限、未启用审核或缺少目录审核条目时可能无法验证。程序不会自动修改审核策略或目录审核条目。

这项结果只说明体检时的样本和身份。其他账号、既有文件或子目录的审核规则可能不同。首次创建文件时的写入也可能没有对应的文件级事件。无事件不代表没有访问。

### 只观察指定程序

```powershell
.\ai-guard-core.exe --only-exe MyAgent.exe --rules .\rules.example.json --enable-tcp
```

可重复指定 `--only-exe`。它只统计同名直接进程，默认忽略其他子程序。要在内置名单上追加工具，请改用 `--watch-exe`。这两个选项不能混用。按目录独立监测的新增文件名仍然无法归属到程序。

## 连接与敏感路径

- 监测过程中输入 `net`，或执行 `ai-guard-core.exe --net`，查看最近采样的工具名、PID、远端地址与端口、采样间收发字节增量。最多显示 2048 条 TCP 连接，含回环。计数不可用时显示未知，不进行 DNS 查询。单独执行 --net 不轮询安全日志。
- 追加 `--watch-exe MyAgent.exe` 可临时监测指定程序，可重复。按进程名匹配，不能证明发布者或区分共享宿主的编辑器扩展。内置新增 T3 Code、Cline、Roo Code、Zed、Warp 和 Qoder 的独立进程名。
- 默认预设只匹配日志路径，不读取文件内容。匹配当前用户的 .claude.json、.claude/.credentials.json、.codex/auth.json、.cursor、.ssh、.aws、.azure、.kube、.gnupg、.npmrc、.git-credentials 及各目录下的 .env 和 .env.*（不含 example、sample、template）。可在规则文件设置 `"sensitive_presets": false` 关闭。预设不替代 --input 的显式目录规则。
- 其他工具访问 Claude、Codex 或 Cursor 对应路径且 4663 含读取位时显示红色跨工具提醒。目录列举与文件读取可能共享访问位，提醒不能证明读取了凭证内容。按工具、PID、进程创建时间和预设类别合并一分钟内的重复提醒。不同目标仍累计计数，预设提醒不显示完整路径。每组最多记录 256 个目标摘要。拒绝事件不算读取。默认只提醒，主动启用 ask/auto 时敏感路径也参与目录防护。
- Security 日志查询窗口 20 秒，以记录号去重。每轮最多取最近 256 条，过载或长时间停顿仍可能遗漏。程序不会自动开启系统审核或配置 SACL。体检无近期事件不代表审核已关闭。

## 限制和下载

管理员监测入口启用 TCP 计数，默认观察。--caps 5 128 只对监控本身设置 Windows 作业对象的 CPU 5% 和提交内存 128 MiB 上限。内存不足时进程可能退出，设置失败会明确退出。它不会限制已运行的第三方进程或另行启动的下载任务。--diagnose6 单独检查 IPv6 回环。普通 IPv6 已接入统计，链路本地地址因缺少作用域跳过。连接至少需两个有效样本。

受管交付示例（仅使用可信独立程序和可信本地缓存目录）

~~~powershell
.\ai-guard-core.exe --managed https://example.org/path/file.bin E:\GuardCache 5000 E:\NewBox "E:\Tools\reader.exe" "{input}"
~~~

先确认下载或校验已批准缓存，再为新启动的程序创建离线容器。单独的 {input} 参数替换为授权副本相对路径。可在 --managed 前指定 --rules 校验可导入的缓存文件。该模式不允许子程序直接联网，因此需要持续联网的工具不适用。无法让其他已经联网的应用强制经过该入口。


在 PowerShell 运行 .\ai-guard-core.exe --quiet --daily-mb 500。可追加 --enable-tcp 及最多 32 个 --watch-log "E:\示例\agent.log" 参数，每个参数指定已存在的单个绝对文件路径，不递归扫描。输入 usage 查看当次运行的本地日预算与采样间隔。输入 quit 正常退出。

- 近六次 I/O 相似或双周期重复且合计超过 30 MB 时提醒。写 I/O 达 100 MB 且至少为已测接收量的十倍时提示排查。不能推算 NAND 物理写入放大。指定日志近一分钟增长达到 50 MB 提醒，缩小时重置。
- 记录同一 AI 同一程序一分钟内出现 12 个新进程、已观察子进程脱离进程树超过 60 秒。仅提示，不结束进程。短命进程可能漏检。
- 同一工具、远端地址和端口在十分钟内重复结束相同接收量的传输（至少 10 MB）时提示。可能是同大小不同内容。每日接收预算按工具聚合可测连接，本地午夜重置，每分钟、超额和正常退出时保存到 %LOCALAPPDATA%\AI-Guard-received.json，按本地日期恢复。80% 控制台预警，超过 100% 弹窗，下载、流量和 I/O 仅提醒。ask 和 auto 只适用于目录防护。
- 常规采样不写历史库。观察到单核占用超过 2% 或工作集超过 64 MiB，间隔逐步延长到最多 9 秒并减少输出。低负载时恢复到 3 秒。这是软调节，非系统级资源硬上限。
- 用 --rules 文件路径 --isolate 新目录 --input 文件路径 程序路径 启动时先核对输入原件路径，敏感和超范围文件在复制前拒绝。未指定规则时 --input 即明确授权。不会接管已经运行的软件。

## 受管下载

~~~powershell
.\ai-guard-core.exe --fetch https://example.org/path/file.bin E:\GuardCache 5000
~~~

最后一个数字为该缓存目录当日额度 MB，每次运行应保持一致。只在可信本地目录中使用。仅直接 HTTPS 链接，拒绝重定向、大小未知、带查询参数的链接。先 HEAD，再由本人在交互终端输入 ALLOW。GET 前记账，失败也保留预算预留。按 URL 索引和 SHA-256 校验避免重复获取，内容相同的不同 URL 只能下载后去重。缓存和日账本由用户保存，失败可能留下 .part。使用离线隔离并只导入核准副本才能让这条流程控制下载，普通网络连接不会经过此入口。

## 无账号隔离自检

在程序目录打开 PowerShell，每次使用新目录。

~~~powershell
.\ai-guard-core.exe --check-isolation check-online --internet
.\ai-guard-core.exe --check-isolation check-offline
~~~

两组都用同一个 Rust 进程验证网络、目录枚举、读取和创建。联网组请求微软公共连通性测试页面，核对 HTTP 200 和预期正文。离线组由宿主解析测试域名，容器直接尝试连接，只有系统返回 10013 才通过。两组外部样本操作均须返回 5，授权目录均须返回 0。报告在新目录 verification.json。自检不登录、不请求模型，不传输文件。

普通隔离默认离线。在新目录参数后加 --internet 授予 Internet 客户端能力。只提供必要文件，联网进程可能传出授权副本。
## 按任务隔离启动

普通权限下在程序目录打开 PowerShell。下面的示例复制一个独立 EXE 和明确授权的一份文件到全新工作目录，AI 在独立 Windows AppContainer 中运行。请替换示例文件位置，每次指定不存在的新目录。

~~~powershell
$box = Join-Path $PWD ("session-" + [guid]::NewGuid())
.\ai-guard-core.exe --isolate $box --input "E:\Example\sample.png" (Get-Command codex.exe).Source debug prompt-input test -i "$box\input\sample.png"
~~~

不需要输入文件时省略 --input FILE。隔离启动不会把 rules.json 中的目录开放给进程，不会接管其他已运行的进程。Windows 依据 AppContainer 权限执行访问检查，系统共享文件或已对应用容器开放的资源可能仍然可读。默认未申请网络能力，不传入现有账号配置。需要网络、交互输入、外部依赖的应用可能不能工作。只运行可信的独立程序。

工作目录保留 EXE、副本、home、stdout.log 和 stderr.log，可能包含敏感输出。检查结果后自行决定是否保留。普通监测只记录和响应，不会事前阻止第一次访问。

审计监测新增 4656 失败事件和 4663 访问事件的区分，打印记录号、进程、分类、访问掩码和路径。拒绝事件只记录。需要管理员读取安全日志及相应文件审核策略和 SACL。短命进程可能在轮询前退出，缺少事件不能证明没访问。隔离的权限检查独立于日志采样。

## 管理员监测

双击「AI Guard - 管理员监测.cmd」并接受 Windows UAC 授权。入口使用系统 Windows PowerShell 启动本目录的 Rust 程序，加载 rules.example.json 和提醒设置.json，自动查找当前用户的下载目录。下载目录不可用时继续其他监测。移动时请复制整个目录。直接运行 EXE 不会自动提权。
默认 allowed 和 sensitive 均为空，不做范围外判定。编辑 rules.example.json，填写自己的绝对路径，保存后重启。例如将 allowed 设置为 ["D:/Projects"]，将 sensitive 设置为 ["D:/Private"]。tools 可按工具单独设置，例如 {"Codex":{"allowed":["D:/Projects"],"sensitive":[]}}。目录分类用于审计，默认不拦截。运行管理员监测.cmd 时追加 check 可做两轮自检，flags 的最低位为 1 表示日志读取失败。

管理员终端运行 .\ai-guard-core.exe --diagnose 会检查日志读取，并在本机回环连接发送 16384 字节、接收 8192 字节。体检分别显示日志权限、最近事件、文件系统成功审核策略和 TCP 回环计数。--recheck 为短时实机计数测试，会启用受监测连接计数，退出码编码了覆盖数量，不是普通成功码。

## 使用

在程序所在目录打开 PowerShell。直接运行 .\ai-guard-core.exe 可持续观察。首次采样建立基线。用 --once 采样两次后退出。--verbose 每轮列出各进程及可测流量。默认只向控制台输出，请注意输出中可能包含本机路径。

- 输入 list 查看直接匹配的程序及路径。内置进程名不能证明发布者身份，请自行核对路径。子进程仅提醒。
- 输入 ask 1234 对指定 PID 开启询问模式，命中后 30 秒内输入 approve 可暂停 15 秒。
- 输入 auto 1234 开启自动暂停。1234 仅为示例，使用 list 中实际 PID。暂停可能中断任务。
- 输入 status 查看状态，resume 提前恢复，reset 解除防护，quit 退出。目标身份丢失或重启后需重新指定。
- 可用 --limits 100 100 10 20 500 依次设置进程读、写、TCP 发送、接收速率（MB/s）和 60 秒累计接收量（MB）。速率连续三次超限或累计超限会触发。进程 I/O 包括管道和网络。
- 默认只读取已启用的 TCP 计数。管理员可加 --enable-tcp 请求为监测到的 IPv4 和常规 IPv6 TCP 连接开启 Windows ESTATS，持续至连接关闭。短连接、链路本地 IPv6、UDP 及不可测连接有盲区。接收量不能直接证明下载了文件。
- 复制 rules.example.json 为 rules.json，按需修改工具名和绝对目录，再运行 .\ai-guard-core.exe --rules .\rules.json。工具允许目录非空时覆盖全局允许目录，敏感目录合并且优先。留空表示未配置。仅对新出现、能匹配存活进程身份和路径的 Windows 安全日志 4663 事件响应。要求安全日志读取权限、文件系统审核和目标目录的审核条目。每轮最多查询最近 20 秒的 256 条事件，可能遗漏。不会自动修改系统审核策略，也不能拦截首次访问。

## 从源码构建

在 native 目录执行，使用 Windows x64 Rust 工具链。

~~~powershell
cargo build --release --locked --no-default-features --bin ai-guard-core
cargo test --release --locked --no-default-features
~~~

## 批量写入与流量提醒

按进程实例（工具名、PID、创建时间）分别统计最近 60 秒的不同写入路径。达到 30 个时提醒，已有文件改写也计入，同路径去重。两个同名进程各写 15 个路径不会触发。弹窗仅列出该进程的已测接收量，不能由此判断下载。工具合计的流量另行统计，超过 200 MB 才触发分钟提醒。两类提醒有独立的 120 秒间隔。持续监测时在桌面右下角弹出 4 秒通知，点击可关闭。--once 仅输出控制台。
使用 --burst-files 50 可调整文件阈值。写入归属依赖进程匹配、日志读取权限和目标目录的写入审核条目。允许目录由 --rules 指定。每进程最多保留 4096 个路径摘要，总计最多 65536 个。短连接、未审计目录和快速退出进程可能漏报。
可添加 --watch-downloads "E:\Downloads" 监测指定目录顶层新增文件名，首次建立基线，只比较目录项，不读取内容。最多 4096 项，采样间消失的文件可能漏报。此项独立提示，无法判断来源。

双击「修改提醒设置.cmd」修改提醒设置.json，保存后重启监测。默认按工具分别统计，60 秒接收超过 200 MB 或当日超过 500 MB 各自触发。1 MB 为 1000000 字节。文件数默认达到 30 个提醒。命令行参数优先。运行「AI Guard - 管理员监测.cmd」并同意 UAC 后可查询安全日志。可读取日志不保证存在文件事件。接收量包括本机 TCP，无法仅凭流量证明下载了文件。只运行一个监测实例。

## 本地构建和校验

在 native 目录运行 `cargo test --release --locked --no-default-features`。
运行 `.\build.ps1 -CoreOnly` 会执行 `cargo build --release --locked --no-default-features --bin ai-guard-core`，并在默认发布目录 `target\release` 同步生成 `ai-guard-core.exe` 和 `SHA256SUMS.txt`。单独运行 Cargo 只构建程序。可用 `Get-FileHash .\target\release\ai-guard-core.exe -Algorithm SHA256` 与清单比对。

仅监控模式（含 --once、--recheck）读取提醒设置.json，命令行阈值优先。受管下载的解析、连接、发送和接收阶段分别设置 10、15、15、30 秒超时，单次操作超时不限制整个下载的总时长。

--input 拒绝文件本身或任意祖先目录含重解析点的路径，包括采用重解析点的 OneDrive 等云同步目录。可将文件复制到普通本地目录后再导入。
在隔离启动器等待子进程时按 Ctrl+C 或 Ctrl+Break，启动器会停止直接子进程并尝试删除本次临时 AppContainer Profile。强制结束启动器或断电无法保证清理。隔离工作目录仍会保留。
从源码发布时运行 .\build.ps1 -CoreOnly -OutputDir 新目录。目标必须不存在，脚本仅复制核心程序、校验文件、两份配置、两个启动入口和中英文使用指南。
