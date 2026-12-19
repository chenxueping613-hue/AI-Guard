# AI Guard Core for Windows x64

[中文指南](CORE.md) · [alpha.14 binaries](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.4.0-alpha.14)

Extract the ZIP and run `AI Guard - 管理员监测.cmd` for elevated monitoring. The launcher uses Windows PowerShell. The Rust executable runs without Python. Run `ai-guard-core.exe --help` for commands. Type `quit` to exit. Keep one monitor running per account.

## Monitor and configure

Use `--once` for two samples or `--diagnose` to check Security log access and loopback TCP counters. Default notifications cover more than 200 MB received in 60 seconds, more than 500 MB received today per tool, or at least 30 distinct write paths in 60 seconds. Edit the numbers in `提醒设置.json` and restart. A connection or file event alone does not establish a download.

Set absolute paths in the allowed and sensitive arrays of `rules.example.json`. The launcher loads this file. An empty allowed list disables out-of-scope classification. Windows file events require an audit policy and auditing entries on the target paths. No audit policy is changed by the monitor.

## Isolate a single task

Use a fresh local directory for every command. The self-check creates synthetic files and attempts a public network probe even in offline mode. It requires no AI account.

```powershell
.\ai-guard-core.exe --check-isolation D:\GuardCheck01
.\ai-guard-core.exe --isolate D:\GuardTask01 --input D:\Docs\sample.txt D:\Tools\reader.exe input\sample.txt
```

Use a trusted standalone EXE. The launcher copies it and the optional input into the new workspace. Standard output and errors go to stdout.log and stderr.log. Input files with reparse points anywhere in their path are rejected. Add `--rules rules.example.json` before `--isolate` to check explicit directory rules. Review input files before authorizing them.

The child receives no internet capability by default. Adding `--internet` immediately after the new directory requests InternetClient. Windows resources already accessible to app containers may remain readable. Existing processes are unaffected. The workspace remains after exit.

## Managed HTTPS downloads

Replace the sample URL with an actual HTTPS file. Use a local cache and a daily budget in MB. Review the prompt before approving.

```powershell
.\ai-guard-core.exe --fetch https://example.org/file.bin D:\GuardCache 500
.\ai-guard-core.exe --managed https://example.org/file.bin D:\GuardCache 500 D:\GuardTask02 D:\Tools\reader.exe "{input}"
```

The managed flow hands a copy to a new isolated child. It cannot intercept downloads from other running applications.

## Alpha.14 monitoring

Run `--watch-exe MyAgent.exe --net` for a TCP snapshot, or type `net` while monitoring. Repeat `--watch-exe` to add executable names. Names alone do not prove identity. Shared editor extensions may be indistinguishable. The snapshot shows IPs, ports and byte deltas without DNS lookups.

Sensitive presets match event paths, including .env files, .npmrc and .git-credentials under the user profile, and common per-user credential locations. Known cross-tool login file alerts include the process ID and a relative path. The standalone --net snapshot skips Security log queries. Cross-tool read alerts are based on event metadata. Set `"sensitive_presets": false` in the loaded rules to disable these presets. Presets apply to monitoring only. Short-lived processes and bursts over 256 events per poll may be missed.
