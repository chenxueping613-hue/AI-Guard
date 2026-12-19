use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr};

#[link(name="shell32")]
extern "system" {
    fn SHGetKnownFolderPath(id: *const u32, flags: u32, token: usize, path: *mut *mut u16) -> i32;
}
#[link(name="ole32")]
extern "system" { fn CoTaskMemFree(ptr: *mut u16); }

pub fn downloads() -> std::io::Result<PathBuf> {
    // FOLDERID_Downloads, in Windows GUID memory order.
    let id = [0x374de290u32, 0x4565123f, 0xc4396491, 0x7b465e92];
    let mut raw = ptr::null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(id.as_ptr(), 0x4000, 0, &mut raw);
        if hr < 0 || raw.is_null() {
            CoTaskMemFree(raw);
            return Err(std::io::Error::other(format!("Downloads HRESULT {hr:X}")));
        }
        let mut len = 0;
        while *raw.add(len) != 0 { len += 1; }
        let path = OsString::from_wide(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw);
        Ok(path.into())
    }
}

#[test]
fn portable_defaults() {
    let rules:serde_json::Value = serde_json::from_str(include_str!("rules.example.json")).unwrap();
    assert!(super::audit::validate(&rules));
    assert_eq!(rules, serde_json::json!({"allowed":[],"sensitive":[],"sensitive_presets":true,"tools":{}}));
    assert_eq!(super::settings(include_str!("提醒设置.json")).unwrap(), (200,500,30));
    assert!(downloads().unwrap().is_absolute());
}
