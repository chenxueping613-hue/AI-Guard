//! Native model checks and optional legacy report import. Ordinary monitoring never discovers or reads user logs.
mod active;
mod audits;
#[cfg(test)]
mod checks;
mod database;
mod demo;
mod engine;
mod fixtures;
mod history;
mod intervals;
mod logs;
mod manual;
mod metrics;
mod probes;
mod profiles;
mod provider;
mod report;
mod wire;
use super::{Event, Outcome};
use std::{
    fs,
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::mpsc,
    thread,
    time::Duration,
};

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}
#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
}

fn local(path: &Path) -> Outcome<PathBuf> {
    let p = std::path::absolute(path)?;
    let Some(Component::Prefix(pre)) = p.components().next() else {
        return Err("需要本机路径".into());
    };
    let Prefix::Disk(letter) = pre.kind() else {
        return Err("仅支持本机盘符路径".into());
    };
    if unsafe { GetDriveTypeW([letter as u16, 58, 92, 0].as_ptr()) } != 3 {
        return Err("仅支持固定磁盘".into());
    }
    if p.components()
        .skip(1)
        .any(|s| s == Component::ParentDir || s.as_os_str().to_string_lossy().contains(':'))
    {
        return Err("路径包含上级目录或数据流".into());
    }
    let mut current = PathBuf::new();
    for c in p.components() {
        current.push(c.as_os_str());
        if c == Component::RootDir || matches!(c, Component::Prefix(_)) {
            continue;
        }
        if current.symlink_metadata()?.file_attributes() & 0x400 != 0 {
            return Err("跳过链接或云端占位路径".into());
        }
    }
    Ok(p)
}
fn label(raw: Option<&str>) -> String {
    raw.filter(|x| {
        !x.is_empty()
            && x.len() <= 96
            && !x.to_ascii_lowercase().starts_with("sk-")
            && x.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:+".contains(c))
    })
    .unwrap_or("未标明")
    .to_owned()
}
fn read(path: &Path, max: u64) -> Outcome<Vec<u8>> {
    let path = local(path)?;
    if !path.is_file() {
        return Err("需要普通文件".into());
    }
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err("文件过大".into());
    }
    Ok(bytes)
}

fn inspect(input: &str) -> Outcome<String> {
    let dir = |key: &str| -> Outcome<PathBuf> {
        Ok(std::env::var_os(key).ok_or("用户目录未知")?.into())
    };
    let p = match input {
        "codex" => std::env::var_os("CODEX_HOME")
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
            .unwrap_or(dir("USERPROFILE")?.join(".codex"))
            .join("sessions"),
        "claude" => dir("USERPROFILE")?.join(".claude/projects"),
        "latest" => match history::latest()? {
            Some((_, p)) => p,
            None => return Ok("暂无本机报告，请先完成主动检测或手动评测。".into()),
        },
        "" => return Err("请指定检测目标".into()),
        s => PathBuf::from(s),
    };
    let ext = p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ext.as_str() {
        "db" => match database::page(&p, None)?.pop() {
            Some((id, data)) => Ok(format!("#{id} {}", report::parse(&data)?.summary)),
            None => Ok("检测库还没有记录。可在菜单 5 创建新检测。".into()),
        },
        "json" => Ok(report::parse(&read(&p, 2 * 1024 * 1024)?)?.summary),
        _ => logs::run(&p),
    }
}
fn input(prompt: &str) -> Outcome<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim().trim_matches('"').to_owned())
}
pub fn command(args: Vec<String>) -> Outcome<()> {
    match args.as_slice() {
        [cmd] if matches!(cmd.as_str(),"kbf"|"swap"|"dfa")=>{println!("{}",audits::run(cmd)?);return Ok(())}
        [cmd] if cmd=="demo"=>{println!("{}",demo::run()?);return Ok(())}
        [cmd] if cmd == "manual" => {
            println!("{}", manual::run()?);
            return Ok(());
        }
        [cmd] if cmd == "run" || cmd == "ab" => {
            println!("{}", active::run(cmd == "ab")?);
            return Ok(());
        }
        [cmd] if cmd == "discover" => {
            println!("{}", provider::discover(false)?);
            return Ok(());
        }
        [cmd] if cmd == "profiles" => {
            println!("{}", profiles::list()?);
            return Ok(());
        }
        [cmd] if cmd == "history" => {
            println!("{}", history::browse()?);
            return Ok(());
        }
        [cmd, rest @ ..] if cmd == "compare" => {
            println!("{}", active::compare(rest)?);
            return Ok(());
        }
        [path] => {
            println!("{}", inspect(path)?);
            return Ok(());
        }
        [] => {}
        _ => return Err("用法：--model-check [kbf|swap|dfa|run|ab|history|compare A B|demo|discover|profiles|latest|codex|claude|manual|本地路径]".into()),
    }
    loop {
        println!("\n  AI GUARD   /   MODEL CHECK    模型纯净度检测\n\n  1   查看本机最新报告\n  2   离线分析 Codex 会话用量\n  3   离线分析 Claude 会话用量\n  4   打开 JSON 报告、JSONL 日志或检测库\n  5   主动检测 · 本机或远程 API / CLI\n  6   手动 A/B 快测          7   主动双目标对照\n  8   历史 / 基线对比 / 导出   9   发现本机客户端\n  M   手动评测完整题组       D   离线自检（模拟）\n  P   读取本机配置中的服务域名和型号\n  K   KBF 知识边界指纹        S   SWAP 推理档位对照\n  F   DFA 回答分布与混合拟合\n  0   退出\n\n  仅按选择读取。主动检测前会显示请求数，默认不发送。");
        let key = input("选择 > ")?;
        let result = match key.as_str() {
            "1" => inspect("latest"),
            "2" => inspect("codex"),
            "3" => inspect("claude"),
            "4" => inspect(&input("拖入文件或日志目录，按回车 > ")?),
            "5" => active::run(false),
            "k" | "K" => audits::run("kbf"),
            "s" | "S" => audits::run("swap"),
            "f" | "F" => audits::run("dfa"),
            "7" => active::run(true),
            "8" => history::browse(),
            "9" => provider::discover(
                input("是否查询本机 Ollama / LM Studio 模型清单？输入 YES 同意 > ")? == "YES",
            ),
            "m" | "M" => history::manual_suite(),
            "p" | "P" => profiles::list(),
            "d" | "D" => demo::run(),
            "6" => manual::run(),
            "0" | "" => break,
            _ => {
                println!("请选择 0–9、K、S、F、M、P 或 D");
                continue;
            }
        };
        match result {
            Ok(s) => println!("\n{s}"),
            Err(e) => eprintln!("检测未完成 · {e}"),
        }
    }
    Ok(())
}

// A single worker owns the cursor. Never block the process/TCP sampler on disk I/O.
pub struct Worker {
    pub commands: mpsc::SyncSender<String>,
    pub notices: mpsc::Receiver<Event>,
}
impl Worker {
    pub fn start() -> Self {
        let (commands, rx) = mpsc::sync_channel::<String>(4);
        let (tx, notices) = mpsc::sync_channel(8);
        thread::spawn(move || {
            let mut cursor: Option<u64> = None;
            loop {
                let cmd = if cursor.is_some() {
                    rx.recv_timeout(Duration::from_secs(10))
                } else {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                };
                match cmd {
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(s) if s == "off" => {
                        cursor = None;
                        println!("模型检测新报告订阅已关闭")
                    }
                    Ok(s) if s == "on" => {
                        if cursor.is_some() {
                            println!("已订阅模型检测");
                            continue;
                        }
                        match history::latest().map(|row| row.map_or(0, |r| r.0)) {
                            Ok(start) => {
                                println!(
                                    "已订阅 模型检测新报告 · 从 #{} 之后开始 · model off 停止",
                                    start
                                );
                                cursor = Some(start)
                            }
                            Err(e) => eprintln!("订阅失败 · {e}"),
                        }
                    }
                    Ok(s) => match inspect(if s.is_empty() { "latest" } else { &s }) {
                        Ok(text) => println!("{text}"),
                        Err(e) => eprintln!("模型检测未完成 · {e}"),
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let Some(id) = &mut cursor else {
                            continue;
                        };
                        match history::records() {
                            Err(e) => {
                                eprintln!("模型报告读取暂停 · {e} · 输入 model on 重试");
                                cursor = None
                            }
                            Ok(records) => {
                                let last = *id;
                                for (n, path) in records.into_iter().filter(|r| r.0 > last).take(4)
                                {
                                    *id = n;
                                    match read(&path, 2097152).and_then(|data| report::parse(&data))
                                    {
                                        Ok(r) => {
                                            println!("#{n} {}", r.summary);
                                            if let Some(event) = r.notification {
                                                if tx.try_send(event).is_err() {
                                                    eprintln!("模型提醒队列已满")
                                                }
                                            }
                                        }
                                        Err(e) => eprintln!("跳过报告 #{n} · {e}"),
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        Self { commands, notices }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_labels() {
        for v in [
            "sk-sensitive",
            "\x1b[2J",
            "abc\nsecret",
            "https://site?token=x",
        ] {
            assert_eq!(label(Some(v)), "未标明")
        }
    }
    #[test]
    fn rejects_remote_sources() {
        for v in [
            r"\\server\share\modelguard.db",
            r"\\.\pipe\test",
            r"C:\file:other",
        ] {
            assert!(local(Path::new(v)).is_err())
        }
    }
    #[test]
    fn standalone_invalid_command() {
        assert!(command(vec!["".into(), "foo".into()]).is_err())
    }
}
