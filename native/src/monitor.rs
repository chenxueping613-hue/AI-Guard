use std::{collections::HashMap,mem::size_of,ffi::c_void};
type Handle=*mut c_void;
#[repr(C)]
struct Entry{size:u32,usage:u32,pid:u32,heap:usize,module:u32,threads:u32,parent:u32,priority:i32,flags:u32,name:[u16;260]}
#[link(name="kernel32")]
extern "system"{
 fn CreateToolhelp32Snapshot(flags:u32,pid:u32)->Handle;
 fn Process32FirstW(h:Handle,e:*mut Entry)->i32;
 fn Process32NextW(h:Handle,e:*mut Entry)->i32;
 fn OpenProcess(access:u32,inherit:i32,pid:u32)->Handle;
 fn GetProcessTimes(h:Handle,a:*mut u64,b:*mut u64,c:*mut u64,d:*mut u64)->i32;
 fn GetProcessIoCounters(h:Handle,c:*mut u64)->i32;
 fn CloseHandle(h:Handle)->i32;
}
#[link(name="iphlpapi")]
extern "system"{
 fn GetExtendedTcpTable(buf:*mut u32,len:*mut u32,sort:i32,family:u32,class:u32,reserved:u32)->u32;
}
pub fn sockets()->Option<Vec<(u32,String,u16,String,u16)>>{
 let mut rows=Vec::new();
 for (family,width,state) in [(2,6,0),(23,14,12)]{
  let mut len=0;
  let mut buf=Vec::new();
  loop{
   let ptr=if buf.is_empty(){std::ptr::null_mut()}else{buf.as_mut_ptr()};
   let result=unsafe{GetExtendedTcpTable(ptr,&mut len,0,family,5,0)};
   if result==0{break}
   if result!=122 || len>64*1024*1024 || len as usize<=buf.len()*4{return None}
   buf.resize((len as usize+3)/4,0);
  }
  for row in buf.get(1..)?.chunks_exact(width).take(buf[0] as usize){
   if row[state]!=5 {continue}
   let port=|n:u32|u16::from_be(n as u16);
   let pid=row[width-1];
   if family==2 {
    let ip=|n:u32|std::net::Ipv4Addr::from(n.to_ne_bytes()).to_string();
    rows.push((pid,ip(row[1]),port(row[2]),ip(row[3]),port(row[4])));
   } else {
    let ip=|n:usize|{
     let mut bytes=[0;16];
     for i in 0..4 {bytes[4*i..4*i+4].copy_from_slice(&row[n+i].to_ne_bytes());}
     std::net::Ipv6Addr::from(bytes).to_string()
    };
    rows.push((pid,ip(0),port(row[5]),ip(6),port(row[11])));
   }
  }
 }
 Some(rows)
}
fn tcp()->Option<HashMap<u32,u32>>{
 let mut counts=HashMap::new();
 for (pid,..) in sockets()? {*counts.entry(pid).or_default()+=1;}
 Some(counts)
}
pub fn counters(pid:u32)->Option<(u64,u64)> {
 verified_counters(pid,0.0)
}
pub fn verified_counters(pid:u32,born:f64)->Option<(u64,u64)> {
 unsafe {
  let h=OpenProcess(0x1000,0,pid);
  if h.is_null(){return None}
  let mut io=[0u64;6];
  let (mut start,mut exit,mut k,mut u)=(0,0,0,0);
  let valid=born==0.0 || (GetProcessTimes(h,&mut start,&mut exit,&mut k,&mut u)!=0 &&
      ((start as f64/1e7-11644473600.0)-born).abs()<=0.00001);
  let ok=valid && GetProcessIoCounters(h,io.as_mut_ptr())!=0;
  CloseHandle(h);
  ok.then_some((io[3],io[4]))
 }
}
fn identify(name:&str)->Option<&'static str>{
 let key=name.to_lowercase();
 let key=key.strip_suffix(".exe")?;
 include_str!("tools.tsv").lines().find_map(|line|{
  let (exe,tool)=line.split_once('\t')?;
  (exe==key).then_some(tool)
 })
}
#[derive(Clone,Default)]
pub struct Row{pub name:&'static str,pub n:u32,pub read:f64,pub write:f64,pub tcp:u32}
#[derive(Clone,Default)]
pub struct Frame{pub rows:Vec<Row>,pub network:bool,pub missing:u32,pub elapsed:u64}
#[derive(Default)]
pub struct Monitor{prev:HashMap<(u32,u64),(u64,u64)>}
fn delta(old:Option<&(u64,u64)>,now:(u64,u64))->(u64,u64){
 let before=old.copied().unwrap_or(now);
 (now.0.saturating_sub(before.0),now.1.saturating_sub(before.1))
}
impl Monitor{
 pub fn sample(&mut self,secs:f64,elapsed:u64)->Option<Frame>{
  let connections=tcp();
  let mut frame=Frame{network:connections.is_some(),elapsed,..Default::default()};
  let mut next=HashMap::new();
  let mut groups=HashMap::new();
  unsafe{
   let snap=CreateToolhelp32Snapshot(2,0);
   if snap as isize == -1{return None}
   let mut e:Entry=std::mem::zeroed();
   e.size=size_of::<Entry>() as u32;
   let mut ok=Process32FirstW(snap,&mut e);
   if ok==0{CloseHandle(snap);return None}
   while ok!=0{
    let name=String::from_utf16_lossy(&e.name[..e.name.iter().position(|x|*x==0).unwrap_or(260)]);
    if let Some(tool)=identify(&name){
     let row=groups.entry(tool).or_insert_with(||Row{name:tool,..Default::default()});
     row.n+=1;
     row.tcp+=connections.as_ref().and_then(|m|m.get(&e.pid)).copied().unwrap_or(0);
     let h=OpenProcess(0x1000,0,e.pid);
     let (mut born,mut exit,mut kernel,mut user)=(0,0,0,0);
     let mut io=[0u64;6];
     if !h.is_null() && GetProcessTimes(h,&mut born,&mut exit,&mut kernel,&mut user)!=0 && GetProcessIoCounters(h,io.as_mut_ptr())!=0{
      let key=(e.pid,born);
      let now=(io[3],io[4]);
      let (read,write)=delta(self.prev.get(&key),now);
      next.insert(key,now);
      row.read+=read as f64/1e6/secs;
      row.write+=write as f64/1e6/secs;
     }else{frame.missing+=1;}
     if !h.is_null(){CloseHandle(h);}
    }
    ok=Process32NextW(snap,&mut e);
   }
   CloseHandle(snap);
  }
  self.prev=next;
  frame.rows=groups.into_values().collect();
  frame.rows.sort_by(|a,b|b.write.total_cmp(&a.write).then(a.name.cmp(b.name)));
  Some(frame)
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn matches(){assert_eq!(identify("CODEX.EXE"),Some("Codex"));assert_eq!(identify("node.exe"),None)}
 #[test]fn counters(){assert_eq!(delta(None,(4,6)),(0,0));assert_eq!(delta(Some(&(4,8)),(10,2)),(6,0))}
 #[test]fn loopback(){
  use std::net::{TcpListener,TcpStream};
  let l=TcpListener::bind("127.0.0.1:0").unwrap();
  let _c=TcpStream::connect(l.local_addr().unwrap()).unwrap();
  let _s=l.accept().unwrap();
  assert!(tcp().unwrap()[&std::process::id()]>=2);
 }
}

// Collect creation times only for matching roots and their possible descendants.
pub struct Process {
 pub pid:u32,pub born:f64,pub tool:String,pub image:String,pub direct:bool,
}
pub fn processes()->std::io::Result<Vec<Process>> {processes_with(&[])}
fn watched<'a>(name:&str,extra:&'a [String])->Option<&'a str>{
 identify(name).or_else(||extra.iter().find(|s|s.eq_ignore_ascii_case(name)).map(String::as_str))
}
#[test]fn explicit_names(){
 let extra=vec!["Sample.exe".to_string(),"codex.exe".to_string()];
 assert_eq!(identify("t3-code.exe"),Some("T3 Code"));
 assert_eq!(watched("sample.EXE",&extra),Some("Sample.exe"));
 assert_eq!(watched("sample2.exe",&extra),None);
 assert_eq!(watched("codex.exe",&extra),Some("Codex"));
 for name in ["T3 Code","Cline","Roo Code","Zed","Warp","Qoder"]{
  assert_eq!(identify(&format!("{name}.exe")),Some(name));
 }
}
pub fn processes_with(extra:&[String])->std::io::Result<Vec<Process>> {
 #[link(name="kernel32")]
 extern "system" {fn QueryFullProcessImageNameW(h:Handle,f:u32,b:*mut u16,n:*mut u32)->i32;}
 let mut tree=HashMap::new();
 unsafe {
  let snap=CreateToolhelp32Snapshot(2,0);
  if snap as isize == -1{return Err(std::io::Error::last_os_error())}
  let mut e:Entry=std::mem::zeroed();
  e.size=size_of::<Entry>() as u32;
  let mut ok=Process32FirstW(snap,&mut e);
  while ok!=0{
   let name=String::from_utf16_lossy(&e.name[..e.name.iter().position(|x|*x==0).unwrap_or(260)]);
   tree.insert(e.pid,(e.parent,name));
   ok=Process32NextW(snap,&mut e);
  }
  CloseHandle(snap);
 }
 if tree.is_empty(){return Err(std::io::Error::other("进程列表不可用"))}
 let mut stack=Vec::new();
 let mut children:HashMap<u32,Vec<u32>>=HashMap::new();
 for (&pid,(parent,name)) in &tree{
  if let Some(tool)=watched(name,extra){stack.push((pid,tool,0,true))}
  else {children.entry(*parent).or_default().push(pid)}
 }
 let mut result=Vec::new();
 let mut buf=vec![0u16;32768];
 while let Some((pid,tool,parent_start,direct))=stack.pop(){
  if pid==std::process::id(){continue}
  let (mut start,mut exit,mut k,mut u,mut n)=(0,0,0,0,buf.len() as u32);
  unsafe{
   let h=OpenProcess(0x1000,0,pid);
   if h.is_null(){continue}
   let valid=GetProcessTimes(h,&mut start,&mut exit,&mut k,&mut u)!=0 && exit==0 &&
       start>=parent_start && QueryFullProcessImageNameW(h,0,buf.as_mut_ptr(),&mut n)!=0;
   CloseHandle(h);
   if !valid{continue}
  }
  let image=String::from_utf16_lossy(&buf[..n as usize]);
  if !image.rsplit('\\').next().unwrap().eq_ignore_ascii_case(&tree[&pid].1){continue}
  result.push(Process{pid,born:start as f64/1e7-11644473600.0,tool:tool.into(),image,direct});
  for child in children.remove(&pid).unwrap_or_default(){stack.push((child,tool,start,false))}
 }
 Ok(result)
}
