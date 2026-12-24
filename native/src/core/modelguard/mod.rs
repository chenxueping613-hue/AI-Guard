//! ModelGuard interoperability. Ordinary monitoring never discovers or reads user logs.
mod database;
mod logs;
mod manual;
mod report;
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

fn home() -> Outcome<PathBuf> {
    let path = if let Some(h) = std::env::var_os("MODELGUARD_HOME") {
        PathBuf::from(h)
    } else {
        let cfg = std::env::current_exe()?.with_file_name("ModelGuard.path");
        if !cfg.try_exists()? {
            return Err(
                "未绑定原程序，请在 ModelGuard.path 填写安装目录，或直接指定导出的 JSON".into(),
            );
        }
        let bytes = read(&cfg, 2048)?;
        PathBuf::from(
            std::str::from_utf8(&bytes)?
                .trim_start_matches('\u{feff}')
                .trim(),
        )
    };
    if !path.is_absolute() {
        return Err("请填写 ModelGuard 绝对路径".into());
    }
    local(&path)
}
fn db() -> Outcome<PathBuf> {
    Ok(home()?.join("data/modelguard.db"))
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
        "latest" => db()?,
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
            None => Ok("检测库还没有记录。请先在 ModelGuard 运行一次测试。".into()),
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
fn launch() -> Outcome<()> {
    if unsafe { IsUserAnAdmin() } != 0 {
        return Err("请从普通权限窗口打开原程序".into());
    }
    let folder = home()?;
    let exe = local(&folder.join("ModelGuard.exe"))?;
    local(&folder.join("desktop_app.py"))?;
    println!(
        "原程序将使用 Python，可能发现本机配置并探测本地服务。主动调用模型可能收费。\n{}",
        exe.display()
    );
    if input("确认信任该目录并启动？输入 YES 继续 > ")? == "YES" {
        std::process::Command::new(exe)
            .current_dir(folder)
            .spawn()?;
        println!("已调用 ModelGuard 启动器，完成检测后按 1 查看结果。");
    }
    Ok(())
}
pub fn command(args: Vec<String>) -> Outcome<()> {
    match args.as_slice() {
        [cmd] if cmd == "manual" => {
            println!("{}", manual::run()?);
            return Ok(());
        }
        [path] => {
            println!("{}", inspect(path)?);
            return Ok(());
        }
        [] => {}
        _ => return Err("用法：--model-check [latest|codex|claude|manual|文件或日志目录]".into()),
    }
    loop {
        println!("\n  AI GUARD   /   ModelGuard    模型纯净度检测\n\n  1   查看最近一次 ModelGuard 检测\n  2   离线分析 Codex 会话用量\n  3   离线分析 Claude 会话用量\n  4   打开 JSON 报告、JSONL 日志或检测库\n  5   启动原版 ModelGuard，进行主动测试\n  6   本地出题，手动对比 A / B 回答\n  0   退出\n\n  仅按选择读取。选项 1–4、6 不调用模型。");
        let key = input("选择 > ")?;
        let result = match key.as_str() {
            "1" => inspect("latest"),
            "2" => inspect("codex"),
            "3" => inspect("claude"),
            "4" => inspect(&input("拖入文件或日志目录，按回车 > ")?),
            "5" => launch().map(|_| String::new()),
            "6" => manual::run(),
            "0" | "" => break,
            _ => {
                println!("请选择 0–5");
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
            let mut cursor: Option<(PathBuf, i64)> = None;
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
                        println!("ModelGuard 新报告订阅已关闭")
                    }
                    Ok(s) if s == "on" => {
                        if cursor.is_some() {
                            println!("已订阅 ModelGuard");
                            continue;
                        }
                        match db().and_then(|p| {
                            let latest = database::page(&p, None)?.pop().map_or(0, |r| r.0);
                            Ok((p, latest))
                        }) {
                            Ok(start) => {
                                println!(
                                    "已订阅 ModelGuard 新报告 · 从 #{} 之后开始 · model off 停止",
                                    start.1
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
                        let Some((path, id)) = &mut cursor else {
                            continue;
                        };
                        match database::page(path, Some(*id)) {
                            Err(e) => {
                                eprintln!("ModelGuard 读取暂停 · {e} · 输入 model on 重试");
                                cursor = None
                            }
                            Ok(records) => {
                                for (n, data) in records {
                                    *id = n;
                                    match report::parse(&data) {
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
