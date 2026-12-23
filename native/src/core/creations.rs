//! Real-time Microsoft-Windows-Kernel-File / CreateNewFile, Windows x64.
//! A record is evidence of creation, not of a download or the number of bytes written.
use super::{audit, burst::Bursts, Process};
use std::{
    collections::HashMap,
    io, ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, RwLock,
    },
    thread,
};
const PROVIDER: [u32; 4] = [0xedd08927, 0x4e659cc4, 0x56c270b9, 0x89c2b50f];
const NEW_FILE: u64 = 0x1000;
const REAL_TIME: u32 = 0x100;
const RECORD_MODE: u32 = 0x10000000;
const NO_PER_CPU_BUFFERS: u32 = 0x10000000;

// ABI from evntrace.h and evntcons.h. Unused output fields stay opaque.
#[repr(C)]
struct Properties {
    size: u32,
    provider: u32,
    context: u64,
    timestamp: u64,
    guid: [u32; 4],
    clock: u32,
    flags: u32,
    kb: u32,
    min: u32,
    max: u32,
    max_file: u32,
    mode: u32,
    flush: u32,
    enable: u32,
    age: i32,
    buffers: u32,
    free: u32,
    lost: u32,
    written: u32,
    log_lost: u32,
    rt_lost: u32,
    thread: usize,
    filename: u32,
    logger: u32,
    names: [u16; 2048],
}
impl Properties {
    fn new() -> Self {
        let mut p: Self = unsafe { std::mem::zeroed() };
        p.size = size_of::<Self>() as u32;
        p.clock = 1;
        p.flags = 0x20000; // QPC, WNODE_FLAG_TRACED_GUID
        p.mode = REAL_TIME | NO_PER_CPU_BUFFERS;
        p.kb = 64;
        p.min = 4;
        p.max = 32;
        p.flush = 1;
        p.logger = std::mem::offset_of!(Self, names) as u32;
        p
    }
}
#[repr(C)]
struct Logfile {
    file: *mut u16,
    logger: *mut u16,
    now: i64,
    read: u32,
    mode: u32,
    current_event: [u64; 11],
    log_header: [u64; 35],
    buffer_callback: usize,
    size: u32,
    filled: u32,
    lost: u32,
    callback: Option<unsafe extern "system" fn(*const Record)>,
    kernel: u32,
    context: *const std::ffi::c_void,
}
#[repr(C)]
struct Record {
    size: u16,
    kind: u16,
    flags: u16,
    props: u16,
    tid: u32,
    pid: u32,
    stamp: i64,
    provider: [u32; 4],
    id: u16,
    version: u8,
    descriptor: [u8; 13],
    cpu: u64,
    activity: [u32; 4],
    buffer: u32,
    ext_count: u16,
    length: u16,
    ext: usize,
    data: *const u8,
    context: *const std::ffi::c_void,
}
#[link(name = "advapi32")]
extern "system" {
    fn StartTraceW(handle: *mut u64, name: *const u16, p: *mut Properties) -> u32;
    fn ControlTraceW(handle: u64, name: *const u16, p: *mut Properties, control: u32) -> u32;
    fn EnableTraceEx2(
        handle: u64,
        provider: *const u32,
        control: u32,
        level: u8,
        any: u64,
        all: u64,
        timeout: u32,
        params: usize,
    ) -> u32;
    fn OpenTraceW(info: *mut Logfile) -> u64;
    fn ProcessTrace(handles: *const u64, n: u32, start: usize, end: usize) -> u32;
    fn CloseTrace(handle: u64) -> u32;
}
extern "system" {
    fn QueryDosDeviceW(name: *const u16, buf: *mut u16, n: u32) -> u32;
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
}
fn check(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}
fn drives() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for c in b'A'..=b'Z' {
        let mut buf = [0u16; 1024];
        let n = unsafe { QueryDosDeviceW([c as u16, 58, 0].as_ptr(), buf.as_mut_ptr(), 1024) };
        if n > 0 {
            if let Some(i) = buf.iter().position(|x| *x == 0) {
                out.push((
                    String::from_utf16_lossy(&buf[..i]).to_lowercase(),
                    format!("{}:", c as char),
                ))
            }
        }
    }
    out
}
fn target(data: &[u8], version: u8, small: bool, volumes: &[(String, String)]) -> Option<u64> {
    let pointer = if small { 4 } else { 8 };
    let off = match version {
        0 => 3 * pointer + 12,
        1 => 2 * pointer + 16,
        _ => return None,
    };
    let options = u32::from_le_bytes(data.get(off - 12..off - 8)?.try_into().ok()?);
    if options & 1 != 0 {
        return None;
    } // FILE_DIRECTORY_FILE
    let bytes = data.get(off..)?;
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .take_while(|x| *x != 0)
        .collect();
    if units.is_empty() {
        return None;
    }
    let name = String::from_utf16(&units).ok()?.to_lowercase();
    for (dev, letter) in volumes {
        if let Some(rest) = name.strip_prefix(dev).filter(|s| s.starts_with('\\')) {
            return Some(super::burst::path_id(&format!("{letter}{rest}")));
        }
    }
    Some(super::burst::path_id(
        name.strip_prefix(r"\??\").unwrap_or(&name),
    ))
}
struct Creation {
    pid: u32,
    born: u64,
    when: f64,
    path: u64,
}
type Ids = Arc<RwLock<HashMap<u32, u64>>>;
struct Sink {
    ids: Ids,
    tx: mpsc::SyncSender<Creation>,
    lost: Arc<AtomicU64>,
    volumes: Vec<(String, String)>,
}
unsafe extern "system" fn on_event(raw: *const Record) {
    let Some(r) = raw.as_ref() else { return };
    if r.provider != PROVIDER || r.id != 30 || r.data.is_null() {
        return;
    }
    let Some(sink) = r.context.cast::<Sink>().as_ref() else {
        return;
    };
    let born = match sink.ids.read().ok().and_then(|m| m.get(&r.pid).copied()) {
        Some(b) => b,
        None => return,
    };
    // ProcessTrace converts the session clock to system FILETIME by default.
    let when = r.stamp as f64 / 1e7 - 11644473600.;
    if when < f64::from_bits(born) {
        return;
    }
    let payload = std::slice::from_raw_parts(r.data, r.length as usize);
    if let Some(path) = target(payload, r.version, r.flags & 32 != 0, &sink.volumes) {
        if sink
            .tx
            .try_send(Creation {
                pid: r.pid,
                born,
                when,
                path,
            })
            .is_err()
        {
            sink.lost.fetch_add(1, Ordering::Relaxed);
        }
    } else if r.version > 1 {
        sink.lost.fetch_add(1, Ordering::Relaxed);
    }
}
static ACTIVE: AtomicU64 = AtomicU64::new(0);
fn stop() {
    let h = ACTIVE.swap(0, Ordering::SeqCst);
    if h != 0 {
        let err = unsafe { ControlTraceW(h, ptr::null(), &mut Properties::new(), 1) };
        if err != 0 && err != 4201 {
            eprintln!("新建文件会话关闭失败 ({err})")
        }
    }
}
extern "system" fn cancel(_: u32) -> i32 {
    stop();
    0
}
struct Session;
impl Drop for Session {
    fn drop(&mut self) {
        stop();
        unsafe {
            SetConsoleCtrlHandler(cancel, 0);
        }
    }
}
pub struct Monitor {
    _session: Session,
    ids: Ids,
    rx: mpsc::Receiver<Creation>,
    lost: Arc<AtomicU64>,
    worker: thread::JoinHandle<u32>,
    last: u64,
}
impl Monitor {
    pub fn start() -> io::Result<Self> {
        let mut name: Vec<u16> = format!("AIGuard.Create.{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let mut handle = 0;
        unsafe {
            check(StartTraceW(
                &mut handle,
                name.as_ptr(),
                &mut Properties::new(),
            ))?;
            ACTIVE.store(handle, Ordering::SeqCst);
            let session = Session;
            if SetConsoleCtrlHandler(cancel, 1) == 0 {
                return Err(io::Error::last_os_error());
            }
            let (tx, rx) = mpsc::sync_channel(16384);
            let ids = Ids::default();
            let lost = Arc::new(AtomicU64::new(0));
            let sink = Sink {
                tx,
                ids: ids.clone(),
                lost: lost.clone(),
                volumes: drives(),
            };
            let (ready, wait) = mpsc::channel();
            let worker = thread::Builder::new()
                .name("new-files".into())
                .spawn(move || {
                    let mut log: Logfile = std::mem::zeroed();
                    log.logger = name.as_mut_ptr();
                    log.mode = REAL_TIME | RECORD_MODE;
                    log.callback = Some(on_event);
                    log.context = ptr::from_ref(&sink).cast();
                    let stream = OpenTraceW(&mut log);
                    if stream == u64::MAX {
                        let _ = ready.send(Err(io::Error::last_os_error()));
                        return 1;
                    }
                    let _ = ready.send(Ok(()));
                    let status = ProcessTrace(&stream, 1, 0, 0);
                    CloseTrace(stream);
                    status
                })?;
            wait.recv_timeout(std::time::Duration::from_secs(4))
                .map_err(io::Error::other)??;
            check(EnableTraceEx2(
                handle,
                PROVIDER.as_ptr(),
                1,
                5,
                NEW_FILE,
                0,
                3000,
                0,
            ))?;
            Ok(Self {
                _session: session,
                ids,
                rx,
                lost,
                worker,
                last: 0,
            })
        }
    }
    pub fn select(&self, procs: &[Process]) {
        if let Ok(mut ids) = self.ids.write() {
            ids.clear();
            ids.extend(procs.iter().map(|p| (p.pid, p.born.to_bits())));
        }
    }
    pub fn drain(
        &mut self,
        procs: &[Process],
        bursts: &mut Bursts,
        verbose: bool,
    ) -> io::Result<()> {
        if self.worker.is_finished() {
            return Err(io::Error::other("事件读取已停止"));
        }
        let now = audit::now();
        let mut n = 0;
        for ev in self.rx.try_iter().take(16384) {
            if let Some(p) = procs
                .iter()
                .find(|p| p.pid == ev.pid && p.born.to_bits() == ev.born)
            {
                if ev.when <= now + 1. && now - ev.when < 60. {
                    bursts.creation(p, ev.when as u64, ev.path);
                    n += 1;
                }
            }
        }
        let mut props = Properties::new();
        check(unsafe { ControlTraceW(ACTIVE.load(Ordering::SeqCst), ptr::null(), &mut props, 0) })?;
        let lost = self.lost.load(Ordering::Relaxed) + props.lost as u64 + props.rt_lost as u64;
        if lost > self.last {
            eprintln!("新建文件观测可能不完整 · 累计丢失事件或缓冲区 {lost}");
            self.last = lost
        }
        if verbose && n > 0 {
            println!("新建文件事件 · 本轮匹配 {n} 条")
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x64_layout() {
        assert_eq!(size_of::<Logfile>(), 448);
        assert_eq!(size_of::<Record>(), 112);
        assert_eq!(std::mem::offset_of!(Record, data), 96);
        assert_eq!(std::mem::offset_of!(Properties, names), 120);
    }
    #[test]
    fn file_paths_and_versions() {
        let drives = vec![(r"\device\disk2".into(), "E:".into())];
        for (ver, small, off) in [(0, false, 36), (1, false, 32), (0, true, 24), (1, true, 24)] {
            let mut v = vec![0; off];
            v.extend(
                r"\Device\Disk2\Project\one.txt"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            );
            assert_eq!(
                target(&v, ver, small, &drives),
                Some(super::super::burst::path_id("E:/project/ONE.txt"))
            );
            v[off - 12] = 1;
            assert_eq!(target(&v, ver, small, &drives), None);
            assert_eq!(target(&v[..3], ver, small, &drives), None);
            assert_eq!(target(&v, 2, small, &drives), None);
        }
    }
}
