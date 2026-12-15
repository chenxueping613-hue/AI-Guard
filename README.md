# AI Guard

[中文指南](README.zh-CN.md) · [Windows x64 beta](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.1.0-beta.1) · [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Contribute](CONTRIBUTING.md)

Which AI tool is writing data? Which project files changed? AI Guard brings Windows process activity, network connections and local project snapshots into one desktop app.

![AI Guard overview with simulated telemetry](docs/overview.png)

*Installed Windows interface with simulated data. English translation is partial.*

## Get started

1. Download the EXE and SHA256SUMS.txt from the [beta release](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.1.0-beta.1). Compare the SHA-256 value using PowerShell `Get-FileHash .\AI-Guard-0.1.0-beta.1-windows-x64.exe`. The installer is unsigned.
2. Install for your account in a private, writable directory. Microsoft Edge WebView2 Runtime is required. Launch AI Guard from Start.
3. Open Settings (设置) to choose English. Review detected tools, then set allowed and sensitive folders under File access. Start with a disposable project before enabling recovery.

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
