//! Use the Windows SQLite runtime only for an explicit ModelGuard read.
//! No SQL from the operator, no writes, no profile or credential queries.
use super::{local, Outcome};
use std::{
    ffi::{c_void, CString},
    path::Path,
    ptr,
};

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: usize, flags: u32) -> usize;
    fn FreeLibrary(handle: usize) -> i32;
    fn GetProcAddress(handle: usize, name: *const u8) -> *mut c_void;
}
struct Module(usize);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

type Handle = *mut c_void;
type Close = unsafe extern "C" fn(Handle) -> i32;
struct Resource(Handle, Close);
impl Drop for Resource {
    fn drop(&mut self) {
        unsafe {
            (self.1)(self.0);
        }
    }
}

// None = most recent report, Some(id) = next bounded page of unseen reports.
pub fn page(path: &Path, after: Option<i64>) -> Outcome<Vec<(i64, Vec<u8>)>> {
    let path = local(path)?;
    if !path.is_file() {
        return Err("未找到 ModelGuard 检测库".into());
    }
    let filename = CString::new(path.to_str().ok_or("路径编码无效")?)?;
    let lib: Vec<_> = "winsqlite3.dll\0".encode_utf16().collect();
    let module = Module(unsafe { LoadLibraryExW(lib.as_ptr(), 0, 0x800) }); // SYSTEM32
    if module.0 == 0 {
        return Err("系统 SQLite 不可用，请改用导出的 JSON".into());
    }
    // Function pointer types follow SQLite's C ABI. Items drop in reverse declaration
    // order so the statement and connection close before the module unloads.
    unsafe {
        macro_rules! api {
            ($name:ident,$ty:ty) => {{
                let p = GetProcAddress(module.0, concat!(stringify!($name), "\0").as_ptr());
                if p.is_null() {
                    return Err("Windows SQLite 缺少所需接口".into());
                }
                std::mem::transmute::<*mut c_void, $ty>(p)
            }};
        }
        let open = api!(
            sqlite3_open_v2,
            unsafe extern "C" fn(*const i8, *mut Handle, i32, *const i8) -> i32
        );
        let close = api!(sqlite3_close, Close);
        let prepare = api!(
            sqlite3_prepare_v2,
            unsafe extern "C" fn(Handle, *const i8, i32, *mut Handle, *mut *const i8) -> i32
        );
        let finalize = api!(sqlite3_finalize, Close);
        let step = api!(sqlite3_step, unsafe extern "C" fn(Handle) -> i32);
        let integer = api!(
            sqlite3_column_int64,
            unsafe extern "C" fn(Handle, i32) -> i64
        );
        let blob = api!(
            sqlite3_column_blob,
            unsafe extern "C" fn(Handle, i32) -> *const u8
        );
        let bytes = api!(
            sqlite3_column_bytes,
            unsafe extern "C" fn(Handle, i32) -> i32
        );
        let mut raw = ptr::null_mut();
        let rc = open(filename.as_ptr(), &mut raw, 1, ptr::null()); // SQLITE_OPEN_READONLY
        let db = Resource(raw, close);
        if rc != 0 {
            return Err("无法只读打开 ModelGuard 检测库".into());
        }
        let query = |sql: &str| -> Outcome<Resource> {
            let sql = CString::new(sql)?;
            let mut stmt = ptr::null_mut();
            if prepare(db.0, sql.as_ptr(), -1, &mut stmt, ptr::null_mut()) != 0 {
                return Err("检测库繁忙或格式不兼容，请稍后再试".into());
            }
            Ok(Resource(stmt, finalize))
        };
        {
            let check = query(
                "SELECT 1 FROM sqlite_master WHERE name='runs' AND type='table' AND rootpage>0",
            )?;
            if step(check.0) != 100 {
                return Err("没有可读的 ModelGuard runs 表".into());
            }
        }
        let range = match after {
            None => "ORDER BY id DESC LIMIT 1".to_owned(),
            Some(id) => format!("WHERE id>{id} ORDER BY id ASC LIMIT 4"),
        };
        let stmt=query(&format!("SELECT id, CASE WHEN length(CAST(report_json AS BLOB))<=2097152 THEN CAST(report_json AS BLOB) END FROM main.runs {range}"))?;
        let mut rows = vec![];
        loop {
            match step(stmt.0) {
                101 => return Ok(rows),
                100 => {
                    let id = integer(stmt.0, 0);
                    let p = blob(stmt.0, 1);
                    let n = bytes(stmt.0, 1);
                    let json = if !p.is_null() && (1..=2097152).contains(&n) {
                        std::slice::from_raw_parts(p, n as usize).to_vec()
                    } else {
                        Vec::new()
                    };
                    rows.push((id, json));
                }
                _ => return Err("检测库暂时不可读，请稍后重试".into()),
            }
        }
    }
}
