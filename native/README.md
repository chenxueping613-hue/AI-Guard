# AI Guard Native 0.4.0-alpha.1

Windows x64 · Rust 2021 · Win32/GDI. Independent monitoring preview. The Python desktop application remains available.

Build with cargo build --offline --release. Run cargo test --offline in an interactive Windows session with permission to read the TCP table. No external crates required.

Run target/release/ai-guard-native.exe. The light/dark preference is saved beside the executable. Sampling runs every three seconds. Click the timeline to hold a frame and the bottom left button to resume. Scroll to inspect more tools. Up to 60 frames stay in memory.

Names in src/tools.tsv come from the Python built-in list. Only matching executable names count. Shared interpreter scripts, custom aliases and unmatched children are excluded. Process I/O includes network and pipes. First samples establish baselines. Missing process counters are omitted from totals. TCP counts include IPv4 and IPv6 established sockets. The radar plots tools by write rank and process count. No file auditing, cleanup, blocking, persistence of monitoring history or recovery in this preview.
