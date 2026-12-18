use std::{net::{TcpListener,TcpStream},io::{Read,Write},time::Duration};
use serde_json::json;
use super::audit;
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
pub fn run()->i32{
 let mut last=0;
 let security=match audit::poll(&mut last,&[],&json!({}),audit::now()){
  Ok(_)=>{println!("Security 读取成功，近期 4663 / 4656 事件可见 {}",last!=0);0}
  Err(e)=>{println!("Security {e}");e.raw_os_error().unwrap_or(999)}
 };
 let tcp=test("127.0.0.1").err().unwrap_or(0);
 println!("Security={security} TCP={tcp}");
 (security<<16)|tcp as i32
}


// Exercise real Windows TCP counters without using an AI account or remote network.
fn transfer()->Result<Vec<String>,u32>{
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
 if msgs.len()!=2||msgs.iter().any(|s|!s.starts_with(&p.tool)){return Err(9)}
 Ok(msgs)
}
pub fn alerts()->i32{
 let mut result=0;
 if let Err(e)=audit::poll(&mut 0,&[],&json!({}),audit::now()){
  eprintln!("Security {e}");result|=1
 }else{println!("Security OK")}
 let text=match transfer(){
  Ok(msgs)=>msgs.join("\r\n"),
  Err(e)=>{result|=(e as i32)<<8;format!("测试 · TCP 计数不可用 ({e})")}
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
  let mut msgs=s.bursts.poll(audit::now() as u64,30,200);
  let daily=s.watch.notices();
  minute |=msgs.iter().any(|m|m.starts_with("Codex · ")&&m.contains("超过 200 MB"));
  files |=msgs.iter().any(|m|m.contains("疑似批量下载"));
  if !daily.is_empty(){
   msgs.clear();
   msgs.extend(daily);
   let text=msgs.join("\r\n").replacen("Codex · ","Codex  /  本机测试 · ",1);
   if !super::notice::popup(&text,4){return 5}
   if !minute{return 6}
   return if files{0}else{7}
  }
  std::thread::sleep(Duration::from_millis(500));
 }
 8
}
