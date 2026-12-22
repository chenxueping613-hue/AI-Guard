# AI Guard Core 0.4.0-alpha.15

The following downloads are for the earlier alpha.14 build. See below to build this branch.

[Windows x64 portable ZIP](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.14/AI-Guard-Core-0.4.0-alpha.14-Windows-x64.zip) · [SHA256SUMS.txt](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.14/SHA256SUMS.txt) · [使用指南](CORE.md) · [Release notes](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.4.0-alpha.14)

Extract the complete ZIP and run **AI Guard - 管理员监测.cmd**. Edit `提醒设置.json` and `rules.example.json` in the same folder. The Core monitor runs independently of the desktop GUI.

## Build the Rust core on Windows

Run these commands from `native/` in an interactive Windows session with access to the TCP table.

```powershell
cargo test --release --locked --no-default-features
cargo build --release --locked --no-default-features --bin ai-guard-core
```

To produce the portable folder and SHA-256 manifest, run `.\build.ps1 -CoreOnly -OutputDir .\target\portable-alpha.15` with a new output directory. The default desktop target is separate from the Core binary.

## Verify a portable build

Use PowerShell 7 on Windows. Run only with the ZIP you just built. Both the ZIP path and the extraction folder should be new.

~~~powershell
Compress-Archive -LiteralPath .\target\portable-alpha.15 -DestinationPath .\target\portable-15.zip
.\verify-core-package.ps1 -ZipPath .\target\portable-15.zip -ExtractTo .\target\smoke-15
~~~

The check compares both launchers, guides and configuration files with this checkout, validates the EXE checksum and version, and runs the extracted executable. It extracts 30 local test files after sampling begins and checks for exactly one unattributed directory notification. No policy or folder auditing changes are required. The UAC launcher is compared as a file and is not executed.
