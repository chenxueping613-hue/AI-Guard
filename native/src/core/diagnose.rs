use std::{net::{TcpListener,TcpStream},io::{Read,Write},time::Duration};
use serde_json::json;
use super::{audit,event::{Event,Kind}};
fn test(ip:&str)->Result<(),u32>{
 let listener=TcpListener::bind((ip,0)).map_err(|_|9001u32)?;
 let remote=listener.local_addr().unwrap();
 let a=TcpStream::connect(remote).map_err(|_|9002u32)?;
 let b=listener.accept().map_err(|_|9003u32)?.0;
 let local=a.local_addr().unwrap();
 let get=|enable|guard_core::traffic::query(&json!(["traffic",[ip,local.port()],[ip,remote.port()],enable]));
 let (x,y)=get(true).map_err(|e|if e==0{9004}else{e})?;
 let mut buf=[0u8;16384];
 for (mut tx,mut rx,n) in [(&a,&b,16384),(&b,&a,8192)]{
  rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
  tx.write_all(&buf[..n]).map_err(|_|9005u32)?;
  rx.read_exact(&mut buf[..n]).map_err(|_|9006u32)?;
 }
 for _ in 0..20{
  std::thread::sleep(Duration::from_millis(50));
  let (up,down)=get(false).map_err(|e|if e==0{9004}else{e})?;
  if up>=x+16384 && down>=y+8192{
   println!("TCP 回环实测发送 {} B，接收 {} B",up-x,down-y);
   return Ok(())
  }
 }
 Err(9007)
}
pub fn ipv6()->i32{test("::1").err().unwrap_or(0) as i32}
#[repr(C)]
struct Policy { subcategory:[u32;4], flags:u32, category:[u32;4] }
#[link(name="advapi32")]
extern "system" {
 fn AuditQuerySystemPolicy(id:*const u32,n:u32,result:*mut *mut Policy)->u8;
 fn AuditFree(ptr:*mut Policy);
}
pub fn audit_policy()->std::io::Result<bool>{
 // Audit File System: 0CCE921D-69AE-11D9-BED3-505054503030
 let id=[0x0cce921du32,0x11d969ae,0x5050d3be,0x30305054];
 let mut ptr=std::ptr::null_mut();
 unsafe{
  if AuditQuerySystemPolicy(id.as_ptr(),1,&mut ptr)==0 || ptr.is_null(){
   return Err(std::io::Error::last_os_error())
  }
  let enabled=(*ptr).flags&1!=0;
  AuditFree(ptr);
  Ok(enabled)
 }
}
pub fn policy_text(policy:&std::io::Result<bool>)->&'static str{
 match policy{Ok(true)=>"已开启",Ok(false)=>"未开启",Err(_)=>"无法确认"}
}
#[test]fn policy_states(){
 assert_eq!(policy_text(&Ok(true)),"已开启");
 assert_eq!(policy_text(&Ok(false)),"未开启");
 assert_eq!(policy_text(&Err(std::io::Error::from_raw_os_error(5))),"无法确认");
}
fn status(code:u32)->&'static str{
 match code{
  0=>"已通过",
  5|1314=>"权限不足，请使用管理员入口重试",
  50=>"此系统不支持该计数",
  _=>"检查失败，请核对系统设置"
 }
}
#[test]fn checklist(){
 assert!(status(5).contains("管理员"));
 assert_ne!(status(0),status(50));
 assert_ne!(status(0),status(9007));
}
pub fn run()->i32{
 println!("AI Guard 本机体检 · 不修改审核策略");
 let mut last=0;
 let security=match audit::poll_status(&mut last,&[],&json!({}),audit::now()){
  Ok((_,scan))=>{println!("安全日志 · 可读取");
    println!("最近 20 秒 · 系统审核事件 {} 条{} · 本次体检不验证具体目录",scan.scanned,if scan.saturated{"（已达扫描上限，可能遗漏）"}else{""});0}
  Err(e)=>{println!("安全日志 · {} ({e})",status(e.raw_os_error().unwrap_or(999) as u32));e.raw_os_error().unwrap_or(999)}
 };
 let policy=audit_policy();
 let state=policy_text(&policy);
 match policy{
  Ok(true)=>println!("文件系统成功审核 · {state}，具体目录仍需配置审核条目 (SACL)"),
  Ok(false)=>println!("文件系统成功审核 · {state}，无法依靠 4663 判断文件访问"),
  Err(e)=>println!("文件系统成功审核 · {state}，{} ({e})",status(e.raw_os_error().unwrap_or(999) as u32))
 }
 let tcp=test("127.0.0.1").err().unwrap_or(0);
 println!("TCP 回环计数 · {} (代码 {tcp})",status(tcp));
 (security<<16)|tcp as i32
}


// Exercise real Windows TCP counters without using an AI account or remote network.
fn transfer()->Result<Vec<Event>,u32>{
 let ip="127.0.0.1";
 let listener=TcpListener::bind((ip,0)).map_err(|_|1u32)?;
 let remote=listener.local_addr().unwrap();
 let mut a=TcpStream::connect(remote).map_err(|_|2u32)?;
 let mut b=listener.accept().map_err(|_|3u32)?.0;
 let local=a.local_addr().unwrap();
 let get=|enable|guard_core::traffic::query(&json!(["traffic",[ip,local.port()],[ip,remote.port()],enable]));
 let pid=std::process::id();
 if !guard_core::monitor::sockets().unwrap_or_default().iter().any(|s|s.0==pid&&s.2==local.port()&&s.4==remote.port()){return Err(4)}
 let (_,base)=get(true)?;
 let mut buf=[0u8;16384];
 a.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
 b.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
 for _ in 0..30600{
  b.write_all(&buf).map_err(|_|6u32)?;
  a.read_exact(&mut buf).map_err(|_|7u32)?;
 }
 std::thread::sleep(Duration::from_millis(200));
 let n=get(false)?.1.saturating_sub(base);
 println!("PID {pid} · TCP {n} B");
 if n!=30600*16384{return Err(8)}
 let p=guard_core::monitor::Process{pid,tool:"本机回环测试".into(),born:0.,direct:true,image:String::new()};
 let mut sampler=super::Sampler::default();
 sampler.watch.record(&p,0,0,n);
 sampler.bursts.receive(1,&p.tool,n);
 sampler.bursts.receive(1,"对照进程",200_000_000);
 let mut msgs=sampler.bursts.poll(1,30,200);
 msgs.extend(sampler.watch.notices());
 if msgs.len()!=2||msgs.iter().any(|s|s.source!=p.tool){return Err(9)}
 Ok(msgs)
}
pub fn alerts()->i32{
 let mut result=0;
 if let Err(e)=audit::poll(&mut 0,&[],&json!({}),audit::now()){
  eprintln!("Security {e}");result|=1
 }else{println!("Security OK")}
 let text=match transfer(){
  Ok(mut msgs)=>{println!("{}",msgs[0]);msgs.pop().unwrap()},
  Err(e)=>{result|=(e as i32)<<8;Event::new("测试",Kind::MonitorError(format!("TCP 计数不可用 ({e})")))}
 };
 println!("{text}");
 if !super::notice::popup(&text,5){result|=2}
 result
}

// Only observe a live, independently identified child. Do not persist test bytes.
pub fn verify_child(pid:u32)->i32{
 let mut s=super::Sampler::default();
 let mut last=0;
 let since=audit::now();
 let mut born=None;
 let limits=[100,100,10,20,200];
 let mut minute=false;
 let mut files=false;
 for _ in 0..24{
  let Ok(all)=guard_core::monitor::processes() else{return 1};
  let Some(p)=all.into_iter().find(|p|p.pid==pid && !p.direct && p.tool=="Codex") else{return 2};
  if *born.get_or_insert(p.born)!=p.born{return 3}
  let procs=[p];
  s.collect(&procs,0.5,true,&limits,false);
  let Ok(hits)=audit::poll(&mut last,&procs,&json!({"allowed":[],"sensitive":[]}),since) else{return 4};
  for hit in hits{s.bursts.audit(audit::now() as u64,&hit)}
  let msgs=s.bursts.poll(audit::now() as u64,30,200);
  let daily=s.watch.notices();
  minute |=msgs.iter().any(|m|m.source=="Codex" && matches!(m.kind,Kind::Minute{limit:200,..}));
  files |=msgs.iter().any(|m|matches!(m.kind,Kind::Writes{..}));
  if let Some(mut text)=daily.into_iter().next(){
   text.source="Codex  /  本机测试".into();
   if !super::notice::popup(&text,4){return 5}
   if !minute{return 6}
   return if files{0}else{7}
  }
  std::thread::sleep(Duration::from_millis(500));
 }
 8
}
