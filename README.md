# AI Guard

[中文指南](README.zh-CN.md) · [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Contribute](CONTRIBUTING.md)

## AI Guard Core 0.4.0-alpha.20 · Local preview

Experimental statistical checks are available from the model menu. K compares knowledge fingerprints, S compares reasoning effort, and F tests response distributions. Use D for a free offline demonstration.

Run `ai-guard-core.exe --model-check` for [native model checks](native/CORE.en.md#modelguard-checks), same-prompt A/B runs, local log analysis and history. No Python or separate ModelGuard installation is needed. Try `--model-check demo` offline. Active requests require confirmation and can incur fees.

## Published build 0.4.0-alpha.17 · Windows x64

**Which AI process just created all those files?** AI Guard Core is a local Rust monitor that runs without Python. On supported Windows systems, an elevated monitor uses real-time ETW events to identify the process creating files, even when file system auditing is off.

**[Download the alpha.17 prerelease ZIP](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.17/AI-Guard-Core-0.4.0-alpha.17-Windows-x64.zip)** · [SHA256SUMS.txt](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.17/SHA256SUMS.txt) · [Release notes](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.4.0-alpha.17) · [Core guide](native/CORE.en.md) · [中文](native/CORE.md)

The portable ZIP is unsigned. Verify it against SHA256SUMS.txt before extracting. [Build from source](native/README.md).

By default, an alert fires when one process creates or writes **30 distinct paths in 60 seconds**. Each path counts once. Separate alerts fire when a tool receives more than **200 MB in 60 seconds** or **500 MB in a day** over TCP. These Windows notifications show a controlled test process creating 1,500 files and reading a mock credential file.

![Process and PID associated with 1,500 new test files](docs/core-17-create.png)
![Cross-tool read of a synthetic Codex credential file](docs/core-17-sensitive.png)

1. Extract the full package, verify the executable against the enclosed checksum and run `.\ai-guard-core.exe --version` in PowerShell.
2. Run **AI Guard - 管理员监测.cmd** and approve the Windows prompt for TCP counters and Security log access. The launcher uses Windows PowerShell.
3. Edit `提醒设置.json` to change thresholds and `rules.example.json` to specify allowed and sensitive folders. Restart the monitor. The allowed list starts empty, so out-of-scope detection is initially inactive.

Type `health` to check new-file monitoring and `quit` to save daily totals and exit. Rewrites and sensitive reads still depend on Windows File System success auditing and matching audit entries (event 4663). Short-lived processes, short connections and lost events can leave gaps. Traffic and writes alone cannot confirm a download.

### First run on Windows

Type `health` while monitoring to review evidence by tool and folder. To verify a specific directory in administrator PowerShell, replace the example path in `.\ai-guard-core.exe --check-project "D:\MyProject"` with a local folder where you permit a temporary sample. The file is removed on close.

Open PowerShell as administrator in the extracted folder and run `.\ai-guard-core.exe --diagnose`.

| What you see | What to check |
| --- | --- |
| The TCP test reports bytes sent and received | The local loopback test worked. To inspect a running tool, type `net` in the monitor while the tool is connected. |
| The Security log is readable but audited reads or writes are missing | Check both Windows **Audit File System** success auditing and the auditing entries on the target folder. Core leaves these settings unchanged. |
| No warning appears outside your project | Add the absolute project path to `allowed` in `rules.example.json` and restart. An empty list turns this check off. |

Core can flag one AI tool reading another tool’s login file. Check the process ID and relative path before drawing conclusions. A read event alone cannot establish that data left the machine.

### Run one task in a Windows AppContainer

From the extracted folder in PowerShell, use a **new directory for each run**. The account-free self-check uses a public connectivity probe. Replace the example executable with a trusted standalone program. The last command asks before downloading a file into a managed cache.

```powershell
.\ai-guard-core.exe --check-isolation "$env:TEMP\GuardCheck-$([guid]::NewGuid())"
.\ai-guard-core.exe --isolate "$env:TEMP\GuardTask-$([guid]::NewGuid())" "D:\Tools\reader.exe"
.\ai-guard-core.exe --fetch https://example.org/file.bin D:\GuardCache 500
```

Isolation applies only to the child started with `--isolate`. See [the English guide](native/CORE.en.md) for explicit file import, Windows access limits and `--managed`.

## Classic desktop app · Source only

The screenshots and Python instructions below cover the classic desktop app. [Run it from source](#run-from-source). The portable Core package runs separately.

Which AI tool is writing data? Which project files changed? AI Guard brings Windows process activity, network connections and local project snapshots into one desktop app.

![AI Guard overview with simulated telemetry](docs/overview.png)

*Installed Windows interface with simulated data. English translation is partial.*

## Live Activity Radar

Open **Activity Radar** in the Windows app. Inspect sampled file handles, process write I/O, sensitive or out-of-scope handles and established TCP connections. Configure allowed folders under Audit → File access. Process writes include pipes and network activity. A connection alone cannot prove a file upload.

Select a row to freeze the display and inspect its PID, file or endpoint. Use the slider or replay up to 60 recent samples at one sample per second. **Go live** catches up with background collection. Each category shows up to two examples. The top cards open current views, even during replay. File scans have their own timestamp. A dash indicates unavailable data.

![Windows Activity Radar with test data](docs/radar-en.png)

## Standalone demo · Simulated data

Built with GitHub Copilot Fusion. Follow a simulated assistant as it opens a file outside its workspace and then connects to a server. The timing alone cannot establish an upload.

[![Activity Radar simulated timeline, 14 seconds](docs/activity-radar.gif)](demos/activity-radar/AI-Guard-Activity-Radar.mp4)

[Download the offline demo](https://github.com/chenxueping613-hue/AI-Guard/raw/refs/heads/main/demos/activity-radar/index.html) · [Download the MP4 (14s)](https://github.com/chenxueping613-hue/AI-Guard/raw/refs/heads/main/demos/activity-radar/AI-Guard-Activity-Radar.mp4) · [View source](demos/activity-radar/index.html)

Open the downloaded HTML in a browser and press **Play**. At the 12-second pause, select the 8s and 10s events to compare the evidence. This standalone demo uses simulated data only and runs separately from the Windows app.

## Try a five-minute review

| Question | Where to look | Interpretation |
| --- | --- | --- |
| Which app spiked? | Performance → process I/O | Compare with host disk writes. Process counters include pipes and network I/O. |
| Did it open a sensitive file? | Audit → file access | Sampled handles can miss short events. For more detail import an English Procmon CSV. |
| Was a connection active? | Network → connections | Timing alone cannot prove an upload. Per-connection counters cover a subset of IPv4 TCP connections. |
| What changed? | Recovery → project snapshots | Compare text and restore selected files. New files remain. Large files and links may be skipped. |
| What can I clean? | Storage → cache cleanup | Review known locations before confirming. Recycled files can still occupy space. |

Directory rules alert only. Tool discovery is incomplete. Project snapshots can include ignored files and secrets in plaintext. Keep independent backups. Uninstalling preserves generated data.

## Run from source

Windows x64, Python 3.12 with Tk, and WebView2 are required.

~~~powershell
git clone https://github.com/chenxueping613-hue/AI-Guard.git
cd AI-Guard
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\start.cmd
~~~

See [build and test instructions](CONTRIBUTING.md), [release notes](CHANGELOG.md) and [issues](https://github.com/chenxueping613-hue/AI-Guard/issues).

Original code is available under the [MIT license](LICENSE). Third-party components retain their own licenses. See [assets](assets) and the installed licenses folder.
