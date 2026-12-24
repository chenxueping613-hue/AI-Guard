# AI Guard Core 0.4.0-alpha.20 for Windows x64

[中文指南](CORE.md)

Extract the ZIP and run `AI Guard - 管理员监测.cmd` for elevated monitoring. The launcher uses Windows PowerShell. The Rust executable runs without Python. Run `ai-guard-core.exe --help` for commands. Type `quit` to exit. Keep one monitor running per account.

## ModelGuard checks

Run `ai-guard-core.exe --model-check` as a standard user. The same Rust executable handles every check. Start with `--model-check demo` for eight basic and three statistical offline scenarios. They do not measure a live model or create history.

- Use 1 for the latest report, 8 for history and Markdown export (`md`) or comparison (`ab`). Use `--model-check compare A.json B.json` for a direct comparison.
- Options 2–4 read selected Codex or Claude logs, a local JSONL file or folder, a trusted JSON report, or the latest record of an explicitly selected legacy DB via Windows SQLite. Sampling limits are 64 recent files, 16 MiB per file, 64 MiB total and 20,000 records. Lines over 1 MiB, remote drives and reparse points are skipped. Reports are limited to 2 MiB.
- Use 5 (`run`) with an optional completed native baseline of the same mode or 7 (`ab`) for two targets with a shared seed. The `cutoff`, `quick`, `standard` and `deep` plans send up to 7, 15, 23 and 27 Chat requests per target. Review endpoints and costs before typing RUN. Provide an environment variable name ending in `_API_KEY` or leave blank for local services. Never paste a secret.
- Select `chat` (e.g. `http://127.0.0.1:11434/v1`), `responses`, `anthropic` or `gemini`. Include the API version in the base URL. Remote endpoints require HTTPS. Redirects are disabled. Testing a CLI requires its trusted local executable. Codex, Claude and Gemini CLI presets use the client's own configuration and permissions, which may allow tool use. A generic CLI reads stdin and writes stdout.
- Use 6 for manual A/B questions, M for manual scoring with optional `@file` answers, or 9 for local discovery. Local Ollama and LM Studio catalogs require YES. P reads common Codex, Claude, Gemini and Continue settings for model and service hints. It displays origins without paths. Use manual entry for unsupported clients or complex configuration. Login files do not supply API keys.
- Plans cover fixed knowledge, reasoning, trace and JSON constraints, an eight-case interval task using a restricted expression interpreter, retrieval in about 16 KB of text, structural SVG checks, number distributions, tokenizer deltas, log probabilities and stream timing. Generated scripts are never executed. Chunk spacing is only an estimate of token timing. Missing provider data limits comparisons. Scores cannot establish model identity, quantization or downgrades.
- Reports in `%LOCALAPPDATA%\AI-Guard-ModelChecks` contain model IDs, settings, scores, statistics and numeric samples. API keys and complete replies are excluded. In the monitor type `model` for the latest report, `model on` to follow new local reports (up to four after ten idle seconds) and `model off` to stop.

### Experimental statistical checks

Use a standard account. Enter RUN only after reviewing costs. Each option has its own confirmation. Client tools may make additional calls. Transport failures and unexpected returned model names abort the run. Use trusted reference files only. Reference provenance cannot be verified automatically.

- K (`--model-check kbf`) adapts [KBF](https://arxiv.org/abs/2605.29524) with 40 fixed year questions. Two phrasings filter stable answers. Independent recalibration provides a one-sided 99% Clopper–Pearson bound for the binomial test. Up to 120 enrollment calls and 40 audit calls.
- S (`--model-check swap`) adapts [SWAP](https://arxiv.org/abs/2611.35912) to randomized logic and trace tasks. Compare medium, high or xhigh with low via chat, responses or codex. The uniform mixture e-process stops at 20, after 4 invalid pairs or at 24 pairs (48 calls). Inconclusive results do not establish downgrading.
- F (`--model-check dfa`) adapts [DFA](https://arxiv.org/abs/2610.37086) with five binary probes plus outliers, 50 calls each per enrollment or audit. Conditional exact Pearson tests feed a Cauchy combination with inputs clipped to [0.0001, 0.99]. Require combined p ≤ 0.05 and at least one p ≤ 0.01. Optional two-model likelihood fit requires a separate candidate reference and assumes independent, constant routing. This estimate is not an observed traffic share.

For K and F select 1 to enroll a trusted endpoint, then 2 on the endpoint under review. Keep model ID, protocol and streaming settings identical and leave effort blank. Reports retain numeric reference answers or counts. Changes to settings, version, caching or dependence between calls can affect results. Thresholds are per run. No method proves the identity of the deployed model.

## Check a project

Run `.\ai-guard-core.exe --version` in the extracted folder. The console and notifications use Chinese. The following commands work in either language.

| In the monitor | Result |
| --- | --- |
| `health` | Shows the active tools, measurable TCP connections, Security log access, success audit policy and evidence for each tool and allowed folder. |
| `list` | Lists directly matched executable paths and process IDs. Check these before taking action. |
| `net` | Lists recent TCP connections. Unknown counters differ from a measured zero. |
| `usage` | Shows daily measured receive bytes per tool. |
| `quit` | Saves daily usage and exits. |

A folder marked **未验证** has no matching read or write evidence yet. **仅见读位**, **仅见写位** and **已见读写位** indicate read, write or both access bits observed this session. The observations can refer to different files. Other activity in the system log cannot verify a project. Watch for a possible gap if a backlog or a stall exceeds the 20-second query window. Up to 1,024 events are processed per poll in ascending record order. The next poll resumes after the last processed record.

To check a specific folder, replace the example with an existing local directory where you permit a temporary file. Run in an administrator PowerShell window.

```powershell
.\ai-guard-core.exe --diagnose
.\ai-guard-core.exe --check-project "D:\MyProject"
```

The second command creates a new sample, reopens the same object, writes and reads a short fixed string, then closes it for automatic deletion. It waits up to about six seconds for matching event 4663 evidence. Exit 0 requires both access bits. This test does not change Windows audit settings. It only covers that sample and identity. New-file creation, files with different audit rules and other accounts may have different coverage. Only ordinary directories on fixed local drives are supported.

## Monitor and configure

### New file attribution

On supported Windows hosts, elevated monitoring starts a real-time Kernel-File ETW session for newly created files. Type **health** to check its status and **quit** to end the session. The monitor keeps path hashes for matching process instances without opening the target or writing an ETL trace. Each distinct path is counted once across creation and audited writes. Creation events feed alerts only. Rewrites still require file auditing. Very short processes, dropped events and insufficient permissions can leave gaps. Directory snapshots alone cannot identify a process.

Unknown keys in the notification settings cause a startup error. Check spelling and capitalization.

Use `--once` for two samples or `--diagnose` to check Security log access and loopback TCP counters. Default notifications cover more than 200 MB received in 60 seconds, more than 500 MB received today per tool, or at least 30 distinct write paths in 60 seconds for one process instance. Edit the numbers in `提醒设置.json` and restart. A connection or file event alone does not establish a download.

Delayed TCP samples longer than 12 seconds count toward the minute alert while their entire interval fits in the window. Intervals over 60 seconds only contribute to daily totals. A lock file beside the daily ledger coordinates incremental saves. Avoid monitoring the same connection from multiple instances because its traffic could be counted twice.

The next desktop alert prioritizes cross-tool reads and sensitive events. Matching pending notifications are updated in place. Overflow beyond five pending cards is summarized. The console prints each alert.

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

## Interpreting alerts

Core counts writes separately for each tool, PID and process creation time. Two instances writing 15 paths each do not trigger the default 30-path threshold. A write alert shows only the measured bytes for that process. A traffic alert aggregates measured connections for the tool, including loopback. The two alerts have independent 120-second cooldowns. One MB is 1,000,000 bytes. A total of 200,000,001 bytes displays as 200.000001 MB.

Use `--only-exe MyAgent.exe` to monitor directly matched instances of that executable alone. Other child programs are excluded. Repeat the option to select more names. It cannot be combined with `--watch-exe`. An independent directory watcher still reports new names without attributing them to an application.

## Connections and sensitive paths

Run `--watch-exe MyAgent.exe --net` for a TCP snapshot, or type `net` while monitoring. Repeat `--watch-exe` to add executable names. Names alone do not prove identity. Shared editor extensions may be indistinguishable. The snapshot shows IPs, ports and byte deltas without DNS lookups.

Sensitive presets match event paths, including .env files, .npmrc and .git-credentials under the user profile, and common per-user credential locations. Known cross-tool login file alerts include the process ID and a relative path. The standalone --net snapshot skips Security log queries. Cross-tool read alerts are based on event metadata. Set `"sensitive_presets": false` in the loaded rules to disable these presets. Presets apply to monitoring only. During a 60-second group, repeated hits on the same path are suppressed. Distinct targets within a preset are counted without displaying their full paths. Each group is bounded to 256 target summaries. Short-lived processes or expired events can still be missed.
