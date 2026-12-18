# AI Guard Core 0.4.0-alpha.13

[Windows x64 portable ZIP](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.13/AI-Guard-Core-0.4.0-alpha.13-Windows-x64.zip) · [SHA256SUMS.txt](https://github.com/chenxueping613-hue/AI-Guard/releases/download/v0.4.0-alpha.13/SHA256SUMS.txt) · [使用指南](CORE.md) · [Release notes](https://github.com/chenxueping613-hue/AI-Guard/releases/tag/v0.4.0-alpha.13)

Extract the complete ZIP and run **AI Guard - 管理员监测.cmd**. Edit `提醒设置.json` and `rules.example.json` in the same folder. The Core monitor runs independently of the desktop GUI.

## Build the Rust core on Windows

Run these commands from `native/` in an interactive Windows session with access to the TCP table.

```powershell
cargo test --release --locked --no-default-features
cargo build --release --locked --no-default-features --bin ai-guard-core
```

To produce the portable folder and SHA-256 manifest, run `.\build.ps1 -CoreOnly -OutputDir .\target\portable-alpha.13` with a new output directory. The default desktop target is separate from the Core binary.
