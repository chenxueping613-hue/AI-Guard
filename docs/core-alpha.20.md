# AI Guard Core 0.4.0-alpha.20 · Windows x64

[下载便携包 / Download ZIP](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.20/AI-Guard-Core-0.4.0-alpha.20-Windows-x64.zip) · [SHA256SUMS.txt](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.20/SHA256SUMS.txt) · [中文指南](https://github.com/chenxueping613-hue/AI-Guard/blob/v0.4.0-alpha.20/native/CORE.md) · [English guide](https://github.com/chenxueping613-hue/AI-Guard/blob/v0.4.0-alpha.20/native/CORE.en.md)

## 中文说明

从 alpha.17 升级后，同一个 Rust 程序既能监测本机 AI 进程，也能按需检测模型服务。原有文件、进程写入和 TCP 流量提醒继续可用。**监测本身不会自动向模型发题。** Core 无需 Python、WebView2 或单独安装 ModelGuard。

### 升级与首次运行

1. 下载上方 Windows x64 ZIP 和校验文件，核对下方哈希。程序未签名。旧监测窗口输入 `quit` 后，将新版解压到新目录，保留原来的规则及提醒设置，按需迁移自定义值。不要同时运行两个监测实例。
2. 普通权限双击 **AI Guard - 模型纯净度检测.cmd**，按 **D** 运行 11 个离线模拟场景。自检通过只说明程序能识别预设样本。
3. 需要监控本机行为时，另开 **AI Guard - 管理员监测.cmd**，输入 `health` 检查采集状态。输入 `model on` 订阅新增报告，`model off` 停止。已有文件的读写审核仍需 Windows 审核策略与对应目录的审核条目。

### 选择检测方式

| 菜单 | 适用问题 | 每次操作的请求上限 |
| --- | --- | --- |
| K · KBF 知识边界 | 同名模型的稳定回答是否与可信来源有差异？ | 建立参考 120 次，对照 40 次 |
| S · SWAP 推理档位 | 所选高档位在同题对照时是否显示持续优势？ | 24 对，共 48 次，可提前停止 |
| F · DFA 回答分布 | 重复提问后的选择分布是否变化？ | 每份参考或对照各 250 次 |
| 5、7 | 快速、标准、深度、固定知识检测，或双目标同题对比 | Chat 每个目标最多 7 至 27 次，取决于模式 |
| 2、3、4、6、M、8 | 本机日志、报告导入、手动答题、历史与 Markdown 导出 | AI Guard 不发起模型请求 |

- **K 或 F** 先选 1，在自己信任的服务建立参考，再选 2 在待测服务载入参考。使用相同型号名、接口和流式设置，推理档位留空。程序无法核实参考文件的来源。旧版普通评分报告不能代替统计指纹。
- **S** 选 chat、responses 或 codex，将 medium、high 或 xhigh 与 low 随机配对。高档胜出只表示在这组题上有优势。平局多或样本不足时，无法认定降档。
- **F** 可另录入一个候选型号。只有差异显著且拟合证据足够时才显示比例。若两份参考都从零建立，再做一次对照，共需最多 **750 次**调用。估计假设只有两个型号且路由比例固定、每次独立。它不能用于核算实际账单。

**费用与隐私**　主动测试前请核对目标、请求上限及密钥变量，输入 `RUN` 才开始。真实接口可能扣费，第三方 CLI 内部还可能多次调用或使用工具。只填写以 `_API_KEY` 结尾的环境变量名，勿粘贴密钥。历史位于 `%LOCALAPPDATA%\AI-Guard-ModelChecks`，保存型号、参数、统计量和数字样本。分享报告前请自行检查。原版数据库仅在显式选择时只读导入最新记录。

### 如何解读

三项统计检测均为实验功能。KBF 使用 40 道固定年份候选题，检查两种问法下的稳定性，再估计参考自身波动。SWAP 使用动态逻辑题与代码追踪题。DFA 使用 5 道二选一题，每题 50 次，对异常回答单独计数。报告中的 p 值不是被换模的概率。缓存、采样配置、版本更新、请求相关性和反复检测都会影响结论。发现差异时，请先统一配置并复测。

## English release notes

This prerelease brings native model checks to the same Rust executable as the Windows process, file and TCP monitor. Core needs no Python, WebView2 or separate ModelGuard installation. Monitoring never launches paid checks automatically.

**Upgrade from alpha.17.** Verify the unsigned ZIP below. Stop the old monitor with `quit`, extract into a fresh folder and migrate any custom alert and folder rules. Run `.\ai-guard-core.exe --model-check demo` as a standard user for 11 offline scenarios. Use the administrator monitor separately for Windows telemetry. Type `health` to inspect coverage and `model on` to follow new reports.

| Command after `--model-check` | Purpose | Maximum requests |
| --- | --- | --- |
| `kbf` | Compare stable numerical recall with a calibrated trusted reference | 120 to enroll, 40 to check |
| `swap` | Compare medium, high or xhigh against low in randomized pairs via chat, responses or codex | 48 with early stopping |
| `dfa` | Compare repeated categorical choices and optionally fit one alternative model | 250 per profile or audit, up to 750 with two fresh references |
| `run` / `ab` | Test one endpoint or compare two on the same prompts | Up to 27 per Chat target |
| `codex` / `claude` / `manual` / `history` | Local logs, manual scoring and report export | No model requests by AI Guard |

For KBF and DFA, choose 1 to enroll a trusted reference and 2 to audit. Keep the declared model, protocol and streaming options consistent and leave effort blank. Review the endpoint and cost before typing `RUN`. Enter only the environment variable name ending in `_API_KEY`. Third-party CLI clients use their own permissions and may issue additional calls. Local history in `%LOCALAPPDATA%\AI-Guard-ModelChecks` includes model IDs, settings, summary metrics and numerical samples.

**Interpretation.** These are experimental adaptations with local question banks. A shift may reflect settings, caching or version updates. A failed effort comparison is inconclusive. Mixture estimates assume two models and constant independent routing. Neither a match nor a discrepancy proves model identity.

### Validation / 验证范围

- 112/112 Rust tests passed. The standalone executable and ZIP passed local checks. Two statistical runs each exercised 998 loopback HTTP requests, seven reports and three cancellations.
- A synthetic mixture with fully separated reference responses was fitted at its known 40% share. In 1,000 synthetic equal-distribution trials with a 50% choice probability, 17 triggered a difference. These figures do not establish live accuracy.
- 全部使用本地模拟数据，未以真实付费模型验证准确率。模拟样本中已知混合 40% 时拟合为 40%，两端选择概率均为 50% 的 1,000 轮模拟中有 17 轮提示差异。

### SHA-256

~~~powershell
Get-FileHash .\AI-Guard-Core-0.4.0-alpha.20-Windows-x64.zip -Algorithm SHA256
~~~

- ZIP  `89fcb9fc554754eb3763ba6b9bd70e39140dd79e4488d14add8882771445a686`
- EXE  `758ed9e55e41809140c633070b250e18310813ccfbd54cabbd061e537fd8cc60`

[Changes since alpha.17](https://github.com/chenxueping613-hue/AI-Guard/compare/v0.4.0-alpha.17...v0.4.0-alpha.20) · [KBF](https://arxiv.org/abs/2605.29524) · [SWAP](https://arxiv.org/abs/2611.35912) · [DFA](https://arxiv.org/abs/2610.37086)
