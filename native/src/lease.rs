//! A Windows process-state object owns the suspension. Last handle close undoes
//! only our change, including on worker exit. No raw suspend fallback.
use std::{ffi::c_void,ptr::null_mut,sync::{Arc,Condvar,Mutex},time::Duration};

type H=*mut c_void;
type Create=unsafe extern "system" fn(*mut H,u32,H,H,u64)->i32;
type Change=unsafe extern "system" fn(H,H,u32,H,usize,u64)->i32;
#[link(name="kernel32")]
extern "system" {
    fn GetModuleHandleW(name:*const u16)->H;
    fn GetProcAddress(module:H,name:*const u8)->H;
    fn OpenProcess(access:u32,inherit:i32,pid:u32)->H;
    fn CloseHandle(h:H)->i32;
    fn GetProcessTimes(h:H,a:*mut u64,b:*mut u64,c:*mut u64,d:*mut u64)->i32;
    fn QueryFullProcessImageNameW(h:H,flags:u32,text:*mut u16,size:*mut u32)->i32;
    fn ProcessIdToSessionId(pid:u32,id:*mut u32)->i32;
    fn IsProcessCritical(h:H,critical:*mut i32)->i32;
}

struct Owned(H);
impl Drop for Owned {fn drop(&mut self){unsafe{CloseHandle(self.0);}}}

fn api()->Option<(Create,Change)>{
    unsafe {
        let name:Vec<_>="ntdll.dll\0".encode_utf16().collect();
        let module=GetModuleHandleW(name.as_ptr());
        if module.is_null(){return None}
        let a=GetProcAddress(module,b"NtCreateProcessStateChange\0".as_ptr());
        let b=GetProcAddress(module,b"NtChangeProcessState\0".as_ptr());
        if a.is_null()||b.is_null(){return None}
        Some((std::mem::transmute::<H,Create>(a),std::mem::transmute::<H,Change>(b)))
    }
}
pub fn supported()->bool {api().is_some()}

fn checked(pid:u32,born:f64,image:&str)->Result<Owned,String>{
    if pid<=4 || pid==std::process::id() || !born.is_finite(){return Err("无效进程".into())}
    unsafe{
        let (mut own,mut session)=(0,0);
        if ProcessIdToSessionId(pid,&mut session)==0 || session==0 ||
           ProcessIdToSessionId(std::process::id(),&mut own)==0 || own!=session {
            return Err("不在当前用户会话".into())
        }
        let raw=OpenProcess(0x1000|0x800|0x200,0,pid);
        if raw.is_null(){return Err(std::io::Error::last_os_error().to_string())}
        let proc=Owned(raw);
        let (mut start,mut exit,mut kernel,mut user,mut critical)=(0,0,0,0,0);
        let mut buf=vec![0u16;32768];
        let mut size=buf.len() as u32;
        if IsProcessCritical(raw,&mut critical)==0 || critical!=0 ||
           GetProcessTimes(raw,&mut start,&mut exit,&mut kernel,&mut user)==0 ||
           exit!=0 || ((start as f64/1e7-11644473600.0)-born).abs()>0.00001 ||
           QueryFullProcessImageNameW(raw,0,buf.as_mut_ptr(),&mut size)==0 ||
           !String::from_utf16_lossy(&buf[..size as usize]).eq_ignore_ascii_case(image){
            return Err("进程已变化或无法确认身份".into())
        }
        Ok(proc)
    }
}

pub fn validate(pid:u32,born:f64,image:&str)->Result<(),String>{
    checked(pid,born,image).map(drop)
}
pub struct Lease(Arc<(Mutex<bool>,Condvar)>);
impl Lease {
    pub fn running(&self)->bool{*self.0.0.lock().unwrap()}
    pub fn release(&self){
        let mut active=self.0.0.lock().unwrap();
        *active=false;
        self.0.1.notify_all();
    }
}
impl Drop for Lease {fn drop(&mut self){self.release();}}

pub fn pause(pid:u32,born:f64,image:String,duration:Duration)->Result<Lease,String>{
    let (tx,rx)=std::sync::mpsc::sync_channel(1);
    let signal=Arc::new((Mutex::new(true),Condvar::new()));
    let owner=signal.clone();
    std::thread::Builder::new().name("guard-timeout".into()).spawn(move||{
        let hold=||->Result<Owned,String>{
            let (create,change)=api().ok_or("系统不支持可撤销暂停")?;
            let process=checked(pid,born,&image)?;
            let mut state=null_mut();
            unsafe{
                let status=create(&mut state,1,null_mut(),process.0,0);
                if status<0 || state.is_null(){return Err(format!("状态对象失败 {status:X}"))}
                let guard=Owned(state);
                let status=change(state,process.0,0,null_mut(),0,0);
                if status<0{return Err(format!("无法暂停 {status:X}"))}
                Ok(guard)
            }
        };
        match hold(){
            Ok(handle)=>{
                if tx.send(Ok(())).is_ok(){
                    let (mut active,_)=signal.1.wait_timeout_while(signal.0.lock().unwrap(),duration,|active|*active).unwrap();
                    drop(handle);
                    *active=false;
                }
            }
            Err(e)=>{let _=tx.send(Err(e));}
        }
    }).map_err(|e|e.to_string())?;
    rx.recv().map_err(|_|"暂停线程退出")??;
    Ok(Lease(owner))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn heartbeat(){
        if std::env::var_os("GUARD_FIXTURE").is_none(){return}
        for _ in 0..120 {
            println!("beat");
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    #[test] fn owned_child_only(){
        use std::{process::{Command,Stdio},io::{BufRead,BufReader},sync::mpsc};
        if !supported(){return}
        let exe=std::env::current_exe().unwrap();
        let mut child=Command::new(&exe).args(["--exact","lease::tests::heartbeat","--nocapture"])
            .env("GUARD_FIXTURE","1").stdout(Stdio::piped()).spawn().unwrap();
        let stream=child.stdout.take().unwrap();
        let (tx,rx)=mpsc::channel();
        std::thread::spawn(move||for s in BufReader::new(stream).lines().map_while(Result::ok){
            if s.contains("beat"){let _=tx.send(());}
        });
        rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (mut start,mut exit,mut k,mut u)=(0,0,0,0);
        use std::os::windows::io::AsRawHandle;
        unsafe{assert_ne!(GetProcessTimes(child.as_raw_handle(),&mut start,&mut exit,&mut k,&mut u),0);}
        let born=start as f64/1e7-11644473600.0;
        let path=exe.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        assert!(checked(child.id(),born-1.0,&path).is_err());
        for manual in [false,true] {
            let lease=pause(child.id(),born,path.clone(),Duration::from_millis(if manual{2000}else{470})).unwrap();
            std::thread::sleep(Duration::from_millis(70));
            while rx.try_recv().is_ok(){}
            assert!(rx.recv_timeout(Duration::from_millis(180)).is_err());
            if manual {lease.release()}
            rx.recv_timeout(Duration::from_millis(900)).unwrap();
            assert!(!lease.running());
        }
        for automatic in [false,true] {
            crate::protection::exercise_fixture(child.id(),born,path.clone(),automatic,||{
                std::thread::sleep(Duration::from_millis(70));
                while rx.try_recv().is_ok(){}
                assert!(rx.recv_timeout(Duration::from_millis(180)).is_err());
            });
            rx.recv_timeout(Duration::from_millis(900)).unwrap();
        }
        let _=child.kill();
        let _=child.wait();
    }
}
