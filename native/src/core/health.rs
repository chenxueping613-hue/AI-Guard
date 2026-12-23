//! Scope of observations, not a guarantee of continuous protection.
use super::{audit, diagnose};
use guard_core::monitor::Process;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Seek, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
struct Seen {
    read: bool,
    write: bool,
}
impl Seen {
    fn mark(&mut self, read: bool, write: bool) {
        self.read |= read;
        self.write |= write;
    }
    fn text(self) -> &'static str {
        match (self.read, self.write) {
            (true, true) => "已见读写位",
            (true, false) => "仅见读位",
            (false, true) => "仅见写位",
            (false, false) => "未验证",
        }
    }
}

fn tcp_state(available: bool, measured: usize, total: usize, first: bool) -> &'static str {
    if !available {
        "连接表不可用"
    } else if total == 0 {
        "未见连接"
    } else if first {
        "建立基线"
    } else if measured == 0 {
        "无可测增量"
    } else if measured < total {
        "部分可测"
    } else {
        "本轮全部可测"
    }
}

#[derive(Default)]
pub struct Health {
    seen: BTreeMap<(String, String), Seen>,
    log: String,
    scanned: usize,
    saturated: bool,
    backlog_since: Option<Instant>,
    gap: bool,
    policy: Option<(Instant, &'static str)>,
    summary: String,
    details: Vec<String>,
    change: bool,
    last_tcp: &'static str,
}
impl Health {
    pub fn success(&mut self, rules: &Value, scan: &audit::PollStatus) {
        self.scanned = scan.scanned;
        self.saturated = scan.saturated;
        // The extra lookahead record stays on the next page. A full page
        // alone is not evidence of a permanent gap.
        if self.backlog_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(20)) {
            self.gap = true;
        }
        if scan.saturated {
            self.backlog_since.get_or_insert_with(Instant::now);
        } else {
            self.backlog_since = None;
        }
        self.log = "可读取".into();
        // Never retain event paths. Track only roots explicitly configured by the user.
        for (tool, path, read, write) in &scan.observed {
            if !read && !write {
                continue;
            }
            for root in audit::roots(rules, tool) {
                if audit::in_root(path, &root) {
                    self.seen
                        .entry((tool.clone(), root))
                        .or_default()
                        .mark(*read, *write);
                }
            }
        }
    }
    pub fn failure(&mut self, e: &io::Error) {
        self.log = match e.raw_os_error() {
            Some(5 | 1314) => "权限不足，请从管理员入口启动".into(),
            _ => format!("查询失败 ({e})"),
        };
        self.saturated = false;
        self.scanned = 0;
        self.gap = true;
    }
    pub fn update(
        &mut self,
        rules: &Value,
        procs: &[Process],
        available: bool,
        measured: usize,
        total: usize,
        first: bool,
        elapsed: f64,
    ) {
        let now = Instant::now();
        if self
            .policy
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(30))
        {
            self.policy = Some((now, diagnose::policy_text(&diagnose::audit_policy())));
        }
        if elapsed > 20. && !self.log.is_empty() {
            self.gap = true
        }
        let policy = self.policy.unwrap().1;
        let log = if self.log.is_empty() {
            "未轮询"
        } else {
            &self.log
        };
        let tcp = tcp_state(available, measured, total, first);
        let active: BTreeSet<_> = procs.iter().map(|p| p.tool.as_str()).collect();
        let mut tools = active.clone();
        if let Some(config) = rules["tools"].as_object() {
            tools.extend(config.keys().map(String::as_str));
        }
        tools.extend(self.seen.keys().map(|k| k.0.as_str()));
        let names = if active.is_empty() {
            "未识别到正在运行的工具".to_owned()
        } else {
            active.into_iter().collect::<Vec<_>>().join("、")
        };
        self.details.clear();
        // Keep the global rule visible even when there are no running tools.
        let mut scope = BTreeMap::new();
        for tool in tools {
            let roots = audit::roots(rules, tool);
            if roots.is_empty() {
                self.details
                    .push(format!("{tool} · 未设允许目录，不判定范围外访问"))
            }
            for root in roots {
                let seen = self
                    .seen
                    .get(&(tool.to_owned(), root.clone()))
                    .copied()
                    .unwrap_or_default();
                self.details
                    .push(format!("{tool} · {} · {root}", seen.text()));
                *scope.entry(seen.text()).or_insert(0) += 1;
            }
        }
        let global = audit::roots(rules, "");
        let groups = if scope.is_empty() {
            if global.is_empty() {
                "未设置允许目录".to_owned()
            } else {
                for root in &global {
                    self.details.push(format!("全局 · 未验证 · {root}"));
                }
                format!("未验证 {} 项", global.len())
            }
        } else {
            scope
                .iter()
                .map(|(k, v)| format!("{k} {v} 项"))
                .collect::<Vec<_>>()
                .join("，")
        };
        let mut summary=format!("工具 · {names}\n安全日志 · {log} · 文件系统成功审核 · {policy}\n目录观测（本次会话，按工具与允许目录）· {groups}");
        if self.saturated {
            summary.push_str("\n本轮仍有审核记录待处理，将在下一轮继续，过期记录可能遗漏")
        }
        if self.gap {
            summary.push_str("\n本次会话有审核缺口或可能遗漏，未见事件不能排除访问")
        }
        self.change = self.summary != summary || self.last_tcp != tcp;
        self.summary = summary;
        self.last_tcp = tcp;
        self.details.insert(
            0,
            format!(
                "TCP · {tcp} · 可测 {measured}/{total} · 进程 {} 个",
                procs.len()
            ),
        );
    }
    pub fn changed(&self) -> bool {
        self.change
    }
    pub fn print(&self, details: bool) {
        println!("[监测体检] {}\n{}", self.details[0], self.summary);
        if details {
            if self.log == "可读取" {
                println!("最近一轮新审核事件 {} 条，含非目标事件", self.scanned)
            }
            for line in &self.details[1..] {
                println!("  {line}")
            }
            println!("读位可能表示列举目录。目录记录仅反映已匹配事件，不能保证持续覆盖。");
        }
    }
}

// Explicit opt-in only. Never select an existing file, never change an audit policy or SACL.
fn sample_file(dir: &Path) -> io::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let local = matches!(dir.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)));
    if !local || !dir.is_absolute() || dir.components().any(|p| p == Component::ParentDir) {
        return Err(io::Error::other("请指定本地固定盘的目录绝对路径，不含 .."));
    }
    let drive: Vec<_> = dir
        .ancestors()
        .last()
        .unwrap()
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    if unsafe { GetDriveTypeW(drive.as_ptr()) } != 3 {
        return Err(io::Error::other("仅支持本地固定磁盘"));
    }
    for ancestor in dir.ancestors() {
        let meta = fs::symlink_metadata(ancestor)?;
        if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("目录不存在或含重解析点"));
        }
    }
    let path = dir.join(format!(
        ".ai-guard-check-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    {
        // FILE_FLAG_DELETE_ON_CLOSE ties cleanup to the specific handle we just created.
        let guard = fs::OpenOptions::new()
            .create_new(true)
            .share_mode(3)
            .read(true)
            .write(true)
            .custom_flags(0x04000000)
            .open(&path)?;
        // Access through a fresh handle after inherited auditing entries have taken effect.
        // ReOpenFile targets the exact original object, not a new path lookup.
        use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
        #[link(name = "kernel32")]
        extern "system" {
            fn ReOpenFile(original: RawHandle, access: u32, share: u32, flags: u32) -> RawHandle;
        }
        // GENERIC_READ | GENERIC_WRITE. The guard needs share-delete on the new handle.
        let handle = unsafe { ReOpenFile(guard.as_raw_handle(), 0xc0000000, 7, 0) };
        if handle as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        let mut f = unsafe { fs::File::from_raw_handle(handle) };
        const SAMPLE: &[u8] = b"AI Guard local audit check";
        f.write_all(SAMPLE)?;
        f.rewind()?;
        let mut got = [0; SAMPLE.len()];
        f.read_exact(&mut got)?;
        if got != SAMPLE {
            return Err(io::Error::other("临时样本读写不一致"));
        }
    }
    if path.try_exists()? {
        return Err(io::Error::other("样本关闭后仍然可见，请核对目录"));
    }
    Ok(path)
}

pub fn probe(folder: &str) -> io::Result<()> {
    println!("目录读写体检 · 使用临时样本，仅核对本进程的 4663 事件，不修改策略和权限");
    let rules = json!({"allowed":[],"sensitive":[],"sensitive_presets":false});
    let since = audit::now();
    let mut last = 0;
    audit::poll(&mut last, &[], &rules, since)
        .map_err(|e| io::Error::other(format!("安全日志不可读，请检查管理员权限 ({e})")))?;
    let policy = diagnose::audit_policy();
    println!("文件系统成功审核 · {}", diagnose::policy_text(&policy));
    if matches!(policy, Ok(false)) {
        return Err(io::Error::other("文件系统成功审核未开启，目录未验证"));
    }
    let proc = Process {
        pid: std::process::id(),
        image: std::env::current_exe()?.to_string_lossy().into_owned(),
        tool: "AI Guard 目录体检".into(),
        direct: true,
        born: since,
    };
    let path = sample_file(Path::new(folder))?;
    println!("临时样本读写完成，已清理 · 等待审核记录");
    let mut seen = Seen::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(6) {
        thread::sleep(Duration::from_millis(250));
        let (_, scan) = audit::poll_status(&mut last, std::slice::from_ref(&proc), &rules, since)?;
        if scan.saturated {
            println!("仍有审核记录待处理，将在下一轮继续，过期记录可能遗漏")
        }
        for (_, target, read, write) in &scan.observed {
            if audit::in_root(target, &path.to_string_lossy())
                && audit::in_root(&path.to_string_lossy(), target)
            {
                seen.mark(*read, *write);
            }
        }
        if seen.read && seen.write {
            break;
        }
    }
    println!("本次样本 · {} · 只代表该样本和当前身份", seen.text());
    if seen.read && seen.write {
        Ok(())
    } else {
        Err(io::Error::other(
            "未确认完整读写事件，请核对目录的审核条目、继承范围与日志负载",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measured_states() {
        assert_eq!(tcp_state(false, 0, 0, true), "连接表不可用");
        assert_eq!(tcp_state(true, 0, 0, false), "未见连接");
        assert_eq!(tcp_state(true, 0, 2, true), "建立基线");
        assert_eq!(tcp_state(true, 0, 2, false), "无可测增量");
        assert_eq!(tcp_state(true, 1, 2, false), "部分可测");
        assert_eq!(tcp_state(true, 2, 2, false), "本轮全部可测");
    }
    #[test]
    fn only_scoped_evidence() {
        let rules = json!({"allowed":["D:/project"],"tools":{"Demo":{"allowed":["D:/Other"]}}});
        let mut h = Health::default();
        let mut scan = audit::PollStatus {
            scanned: 1024,
            saturated: true,
            observed: vec![
                ("Demo".into(), "D:/project/a".into(), true, true),
                ("A".into(), "D:/project-2".into(), true, true),
            ],
        };
        h.success(&rules, &scan);
        assert!(h.seen.is_empty() && h.saturated && !h.gap);
        scan.saturated=false;
        h.success(&rules,&scan);
        assert!(!h.saturated && !h.gap && h.backlog_since.is_none());
        h.backlog_since = Some(Instant::now()-Duration::from_secs(21));
        h.success(&rules,&scan);
        assert!(h.gap);
        scan.observed = vec![("Demo".into(), "D:/other/x".into(), true, false)];
        h.success(&rules, &scan);
        assert_eq!(h.seen.values().next().unwrap().text(), "仅见读位");
        scan.observed = vec![("Demo".into(), "D:/other/y".into(), false, true)];
        h.success(&rules, &scan);
        assert_eq!(h.seen.values().next().unwrap().text(), "已见读写位");
        h.failure(&io::Error::from_raw_os_error(5));
        assert!(h.log.contains("权限不足") && h.gap);
    }
    #[test]
    fn sample_is_removed_and_other_files_untouched() {
        let dir = std::env::temp_dir().join(format!(
            "guard-sample-{}-{}",
            std::process::id(),
            audit::now()
        ));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("keep"), b"unchanged").unwrap();
        let sample = sample_file(&dir).unwrap();
        assert!(!sample.try_exists().unwrap());
        assert_eq!(fs::read(dir.join("keep")).unwrap(), b"unchanged");
        fs::remove_file(dir.join("keep")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn no_relative_or_remote_probes() {
        for dir in [
            r"relative",
            r"\\example\share",
            r"C:\folder\..\other",
            r"C:folder",
        ] {
            assert!(sample_file(Path::new(dir)).is_err());
        }
    }
}
