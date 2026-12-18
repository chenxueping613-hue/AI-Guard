mod analysis;
mod lease;
mod protection;
pub mod traffic;
pub mod monitor;
use serde_json::{json,Value};
use std::{ffi::{CStr,CString,c_char},fs,os::windows::fs::MetadataExt,path::Path};

fn measure(root:&Path)->Result<Value,String>{
    let check=|path:&Path|{
        let info=fs::symlink_metadata(path).map_err(|e|e.to_string())?;
        if info.file_attributes() & 0x400 != 0 {return Err("含链接".to_owned())}
        Ok(info)
    };
    if !root.is_absolute(){return Err("需要绝对路径".into())}
    for p in root.ancestors(){
        if !check(p)?.is_dir(){return Err("目录无效".into())}
    }
    let mut latest=check(root)?.last_write_time();
    let (mut bytes,mut count)=(0u64,0u64);
    let mut stack=vec![root.to_owned()];
    while let Some(dir)=stack.pop(){
        check(&dir)?;
        for entry in fs::read_dir(dir).map_err(|e|e.to_string())? {
            let path=entry.map_err(|e|e.to_string())?.path();
            let meta=check(&path)?;
            latest=latest.max(meta.last_write_time());
            if meta.is_dir(){stack.push(path)}
            else if meta.is_file(){bytes+=meta.file_size();count+=1}
        }
    }
    Ok(json!([bytes,count,latest]))
}

pub fn classify(path:&str,allowed:&[Value],sensitive:&[Value])->&'static str {
    let inside=|v:&Value|v.as_str().is_some_and(|p| path==p ||
        path.strip_prefix(p.trim_end_matches('\\')).is_some_and(|tail|tail.starts_with('\\')));
    if sensitive.iter().any(inside) {"敏感目录"}
    else if allowed.is_empty() {"未设范围"}
    else if allowed.iter().any(inside) {"范围内"}
    else {"范围外"}
}

pub fn dispatch(v:Value)->Option<Value>{
    match v[0].as_str()? {
        "eligible"=>Some(json!(protection::eligible(v[1].as_str()?,v[2].as_str()?))),
        "protect"=>protection::run(&v),
        "family"=>analysis::family(&v),
        "radar"=>analysis::radar(&v),
        "stats"=>analysis::stats(&v),
        "suggest"=>analysis::suggestions(&v),
        "traffic"=>Some(json!(traffic::counters(&v))),
        "tcp"=>Some(json!(monitor::sockets()?)),
        "io"=>Some(json!(monitor::verified_counters(v[1].as_u64()?.try_into().ok()?,v[2].as_f64().unwrap_or(0.0))?)),
        "measure"=>Some(measure(Path::new(v[1].as_str()?)).unwrap_or_else(|e|json!({"error":e}))),
        "classify"=>Some(json!(classify(v[1].as_str()?,v[2].as_array()?,v[3].as_array()?))),
        _=>None
    }
}

// The caller owns a NUL-terminated UTF-8 request and releases our reply exactly once.
#[no_mangle]
pub unsafe extern "C" fn guard_query(request:*const c_char)->*mut c_char {
    if request.is_null(){return std::ptr::null_mut()}
    std::panic::catch_unwind(||{
        let v=serde_json::from_slice(CStr::from_ptr(request).to_bytes()).ok()?;
        Some(CString::new(dispatch(v)?.to_string()).ok()?.into_raw())
    }).ok().flatten().unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub unsafe extern "C" fn guard_free(reply:*mut c_char){
    if !reply.is_null(){drop(CString::from_raw(reply))}
}
#[no_mangle]
pub unsafe extern "C" fn guard_digest(data:*const u8,len:usize,out:*mut u8){
    use sha2::{Digest,Sha256};
    if !data.is_null() && !out.is_null(){
        let hash=Sha256::digest(std::slice::from_raw_parts(data,len));
        std::ptr::copy_nonoverlapping(hash.as_ptr(),out,32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn boundaries(){
        let roots=[json!(r"d:\work")];
        assert_eq!(classify(r"d:\work2",&roots,&[]),"范围外");
        assert_eq!(classify(r"d:\work\a",&roots,&roots),"敏感目录");
        assert_eq!(classify(r"d:\work\a",&roots,&[]),"范围内");
        assert_eq!(classify(r"d:\work",&[],&[]),"未设范围");
    }
}
