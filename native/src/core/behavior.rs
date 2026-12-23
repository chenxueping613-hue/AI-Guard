use guard_core::monitor::{self,Process};
use std::{collections::{HashMap,HashSet,VecDeque},fs,path::PathBuf,time::Instant};
use serde_json::json;
type Id=(u32,u64);
const MB:u64=1_000_000;
#[derive(Default)]
struct Pattern{rows:VecDeque<(u64,u64,u64,u64)>,quiet_until:u64}
impl Pattern{
 fn record(&mut self,t:u64,r:u64,w:u64,n:u64)->Option<&'static str>{
  if self.rows.back().is_some_and(|p|t.saturating_sub(p.0)>12){self.rows.clear()}
  self.rows.push_back((t,r,w,n));
  while self.rows.len()>6{self.rows.pop_front();}
  if self.rows.len()!=6 || t<self.quiet_until{return None}
  let sum=|i:usize|self.rows.iter().map(|p|[p.1,p.2,p.3][i]).sum::<u64>();
  let close=|a:u64,b:u64|a.abs_diff(b)<=a.max(b)/10;
  let repeated=(0..6).all(|i|close(self.rows[i].1,r)&&close(self.rows[i].2,w));
  let cycle=(2..6).all(|i|close(self.rows[i].1,self.rows[i-2].1)&&close(self.rows[i].2,self.rows[i-2].2));
  let message=if sum(1)>=100*MB && sum(2)>=MB && sum(1)>sum(2).saturating_mul(10){
   "进程写 I/O 超过可测接收量 10 倍，请检查解压、缓存或重复生成"
  }else if repeated && sum(0)+sum(1)>=30*MB{"连续 6 轮近似重复读写"}
  else if cycle && sum(0)+sum(1)>=30*MB{"连续 3 组双周期 I/O，疑似循环任务"}
  else{return None};
  self.quiet_until=t+120;Some(message)
 }
}
#[derive(Default)]
struct Life{missing:Option<u64>,warned:bool}
impl Life{
 fn check(&mut self,t:u64,alive:bool)->bool{
  if alive{self.missing=None;return false}
  let start=*self.missing.get_or_insert(t);
  if !self.warned && t>=start+60{self.warned=true;return true}
  false
 }
}
struct Log{path:PathBuf,last:Option<u64>,growth:VecDeque<(u64,u64)>,quiet:u64}
impl Log{
 fn poll(&mut self,t:u64)->Option<u64>{
  let size=fs::symlink_metadata(&self.path).ok().filter(|m|m.is_file()).map(|m|m.len());
  let before=std::mem::replace(&mut self.last,size);
  let (Some(a),Some(b))=(before,size) else{self.growth.clear();return None};
  if b<a{self.growth.clear();return None}
  self.growth.push_back((t,b-a));
  self.growth.retain(|p|p.0+60>t);
  let total=self.growth.iter().map(|p|p.1).sum::<u64>();
  if total>=50*MB && t>=self.quiet{self.quiet=t+60;Some(total)}else{None}
 }
}
pub struct Watch{
 start:Instant, day:u32, pub limit:u64,pub daily:HashSet<String>,totals:HashMap<String,u64>,patterns:HashMap<Id,Pattern>,
 pending:HashMap<String,u64>,notified:HashSet<String>,
 descendants:HashMap<Id,(Process,Life)>,logs:Vec<Log>,
 starts:HashMap<(String,String),VecDeque<u64>>,live:HashSet<Id>,
 downloads:HashMap<(String,String,u16,u64),u64>,pub interval:u64,
 cpu:Option<u64>,pub quiet:bool
}
impl Default for Watch{
 fn default()->Self{Self{start:Instant::now(),day:0,limit:500,daily:Default::default(),totals:Default::default(),patterns:Default::default(),
 pending:Default::default(),notified:Default::default(),descendants:Default::default(),logs:vec![],starts:Default::default(),live:Default::default(),
 downloads:Default::default(),interval:3,cpu:None,quiet:false}}
}
extern "system"{
 fn GetLocalTime(time:*mut u16);
 fn GetCurrentProcess()->usize;
 fn GetProcessTimes(h:usize,a:*mut u64,b:*mut u64,k:*mut u64,u:*mut u64)->i32;
 fn K32GetProcessMemoryInfo(h:usize,buf:*mut usize,n:u32)->i32;
}
pub fn date()->u32{
 let mut time=[0u16;8];unsafe{GetLocalTime(time.as_mut_ptr())}
 time[0] as u32*10000+time[1] as u32*100+time[3] as u32
}
impl Watch{
 pub fn log(&mut self,path:PathBuf)->Result<(),&'static str>{
  if self.logs.len()>=32 || !path.is_absolute() || !fs::symlink_metadata(&path).is_ok_and(|m|m.is_file()){return Err("需要绝对路径的普通日志文件，最多 32 个")}
  self.logs.push(Log{path,last:None,growth:Default::default(),quiet:0});Ok(())
 }
 fn tick(&self)->u64{self.start.elapsed().as_secs()}
 fn day(&mut self,date:u32){
  if self.day!=date{self.daily.clear();self.notified.clear();self.totals.clear();self.pending.clear();self.day=date;}
 }
 pub fn begin(&mut self,procs:&mut Vec<Process>){
  let t=self.tick();
  self.day(date());
  for log in &mut self.logs{if let Some(n)=log.poll(t){println!("日志增长异常 · {} · 近一分钟 {} MB",log.path.display(),n/MB)}}
  let current:HashSet<_>=procs.iter().map(|p|(p.pid,p.born.to_bits())).collect();
  self.descendants.retain(|id,(p,life)|{
   let matched=current.contains(id);
   if !matched && monitor::verified_counters(p.pid,p.born).is_none(){return false}
   if life.check(t,matched){println!("{} PID {} · 脱离原进程树超过 60 秒，检查是否残留",p.tool,p.pid)}
   if !matched{procs.push(Process{tool:p.tool.clone(),image:p.image.clone(),pid:p.pid,born:p.born,direct:false})}
   true
  });
  self.starts.retain(|_,q|q.back().is_some_and(|s|s+60>t));
  for p in procs.iter(){
   let id=(p.pid,p.born.to_bits());
   if !p.direct && self.descendants.len()<512{
    self.descendants.entry(id).or_insert_with(||(Process{tool:p.tool.clone(),image:p.image.clone(),pid:p.pid,born:p.born,direct:false},Life::default()));
   }
   if !self.live.contains(&id)&&t>0 && self.starts.len()<512{
    let q=self.starts.entry((p.tool.clone(),p.image.clone())).or_default();
    q.retain(|s|s+60>t);
    if q.len()<12{q.push_back(t);if q.len()==12{println!("{} · 一分钟内同一程序新出现 12 次，疑似反复启动 · {}",p.tool,p.image)}}
   }
  }
  self.live=current;self.live.extend(self.descendants.keys().copied());
  self.patterns.retain(|key,_|self.live.contains(key)||self.descendants.contains_key(key));
  self.downloads.retain(|_,when|*when+600>t);
 }
 pub fn ended(&mut self,tool:&str,host:&str,port:u16,bytes:u64)->bool{
  if bytes<10*MB{return false}
  let t=self.tick();
  let key=(tool.into(),host.into(),port,bytes);
  if self.downloads.len()>=1024 && !self.downloads.contains_key(&key){
   // Retain the recent history even under sustained load.
   if let Some(old)=self.downloads.iter().min_by_key(|(_,seen)|**seen).map(|(k,_)|k.clone()){
    self.downloads.remove(&old);
   }
  }
  if self.downloads.insert(key,t).is_some(){
   println!("{tool} · 10 分钟内同端点重复接收相同字节数 {bytes}，内容是否相同未知");return true
  }
  false
 }
 pub fn record(&mut self,p:&Process,r:u64,w:u64,n:u64)->bool{
  let t=self.tick();
  if self.patterns.len()<2048 || self.patterns.contains_key(&(p.pid,p.born.to_bits())){
   if let Some(alert)=self.patterns.entry((p.pid,p.born.to_bits())).or_default().record(t,r,w,n){
    println!("{} PID {} · {alert}",p.tool,p.pid)
   }
  }
  if n>0{
   let delta=self.pending.entry(p.tool.clone()).or_default();
   *delta=delta.saturating_add(n);
  }
  let total=self.totals.entry(p.tool.clone()).or_default();
  let before=*total;*total=total.saturating_add(n);
  let limit=self.limit*MB;
  for pct in [80]{
   let mark=limit/100*pct;
   if before<mark && *total>=mark{println!("{} · 当日已测接收量达到预算 {pct}% · {} MB",p.tool,*total/MB)}
  }
  let crossed=before<=limit && *total>limit;
  if crossed{self.daily.insert(p.tool.clone());}
  crossed
 }
 pub fn notices(&mut self)->Vec<super::event::Event>{
  let limit=self.limit;
  // Delivery and disk commits are independent: retrying the latter must not
  // re-emit a crossing already shown during this local day.
  std::mem::take(&mut self.daily).into_iter().filter(|tool|self.notified.insert(tool.clone())).map(|tool|{
   let bytes=self.totals[&tool];
   super::event::Event::new(tool,super::event::Kind::Daily{bytes,limit})
  }).collect()
 }
 fn read_totals(path:&std::path::Path,day:u32)->std::io::Result<HashMap<String,u64>>{
  if !path.try_exists()?{return Ok(HashMap::new())}
  let m=fs::symlink_metadata(path)?;
  if !m.is_file() || m.len()>65536{return Err(std::io::Error::other("无效的日统计文件"))}
  let (saved,totals):(u32,HashMap<String,u64>)=serde_json::from_slice(&fs::read(path)?)?;
  Ok(if saved==day{totals}else{HashMap::new()})
 }
 pub fn restore(&mut self,path:&std::path::Path)->std::io::Result<()>{
  self.day(date());
  self.totals=Self::read_totals(path,self.day)?;
  Ok(())
 }
 pub fn save(&mut self,path:&std::path::Path)->std::io::Result<()>{
  // Lock a stable sibling: atomic replacement changes the identity of the JSON file.
  let guard=fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
   .open(path.with_extension("json.lock"))?;
  let start=Instant::now();
  loop{
   match guard.try_lock(){
    Ok(())=>break,
    Err(fs::TryLockError::WouldBlock) if start.elapsed().as_millis()<250=>
     std::thread::sleep(std::time::Duration::from_millis(5)),
    Err(e)=>return Err(e.into()),
   }
  }
  let today=date();
  if self.day!=today{return Ok(())}
  let mut totals=Self::read_totals(path,today)?;
  let mut crossed=Vec::new();
  let limit=self.limit*MB;
  for (tool,delta) in &self.pending{
   let n=totals.entry(tool.clone()).or_default();
   let before=*n;
   *n=n.saturating_add(*delta);
   if before<=limit && *n>limit{crossed.push(tool.clone())}
  }
  if self.pending.is_empty(){
   self.totals=totals;
   return Ok(())
  }
  let data=serde_json::to_vec(&(today,&totals))?;
  if data.len()>65536{return Err(std::io::Error::other("日统计超出容量，未覆盖原文件"))}
  Self::replace(path,&data)?;
  self.daily.extend(crossed);
  self.totals=totals;
  self.pending.clear();
  Ok(())
 }
 fn replace(path:&std::path::Path,data:&[u8])->std::io::Result<()>{
  use std::io::Write;
  let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
  for seq in 0..64{
   let tmp=path.with_extension(format!("{}.{stamp}.{seq}.tmp",std::process::id()));
   let mut f=match fs::File::create_new(&tmp){
    Ok(f)=>f,
    Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
    Err(e)=>return Err(e)
   };
   let write=f.write_all(data);
   drop(f);
   let result=write.and_then(|_|fs::rename(&tmp,path));
   if result.is_err(){fs::remove_file(&tmp)?}
   return result
  }
  Err(std::io::ErrorKind::AlreadyExists.into())
 }
 pub fn report(&self){println!("{}",json!({"date":self.day,"receive_bytes":self.totals,"limit_MB":self.limit,"interval_s":self.interval}))}
 pub fn resources(&mut self,elapsed:f64){
  unsafe{
   let h=GetCurrentProcess();let(mut a,mut b,mut k,mut u)=(0,0,0,0);
   let mut mem=[0usize;10];
   if GetProcessTimes(h,&mut a,&mut b,&mut k,&mut u)==0 || K32GetProcessMemoryInfo(h,mem.as_mut_ptr(),80)==0{return}
   let used=k.saturating_add(u);
   let cpu=self.cpu.replace(used).map_or(0.,|old|cpu_fraction(used,old,elapsed));
   if cpu>0.02 || mem[2]>64*1024*1024{
    self.interval=(self.interval+2).min(9);self.quiet=true;
   }else if cpu<0.005{self.interval=self.interval.saturating_sub(1).max(3);}
  }
 }
}
fn cpu_fraction(used:u64,old:u64,elapsed:f64)->f64{
 used.saturating_sub(old) as f64/1e7/elapsed
}
#[test]fn counter_reset(){
 assert_eq!(cpu_fraction(1,2,1.),0.);
 assert_eq!(cpu_fraction(10000001,1,2.),0.5);
}
#[test]fn atomic_save_cleanup(){
 let dir=std::env::temp_dir().join(format!("guard-save-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
 fs::create_dir(&dir).unwrap();
 let dest=dir.join("stats.json");
 let stale=dest.with_extension(format!("{}.tmp",std::process::id()));
 fs::write(&stale,b"old").unwrap();
 Watch::replace(&dest,b"first").unwrap();
 Watch::replace(&dest,b"second").unwrap();
 assert_eq!(fs::read(&stale).unwrap(),b"old");
 fs::remove_file(&dest).unwrap();
 fs::create_dir(&dest).unwrap();
 assert!(Watch::replace(&dest,b"fail").is_err());
 assert_eq!(fs::read_dir(&dir).unwrap().count(),2);
 fs::remove_dir(&dest).unwrap();
 fs::remove_file(&stale).unwrap();
 fs::remove_dir(dir).unwrap();
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn bursts(){
  let mut w=Watch::default();
  assert!(!w.ended("Demo","a",443,20*MB));
  assert!(!w.ended("Demo","b",443,20*MB));
  assert!(w.ended("Demo","a",443,20*MB));
  let path=std::env::temp_dir().join(format!("guard-log-{}-{}",std::process::id(),super::super::audit::now()));
  let file=fs::File::create_new(&path).unwrap();
  w.log(path.clone()).unwrap();let log=&mut w.logs[0];
  assert_eq!(log.poll(0),None);file.set_len(51*MB).unwrap();
  assert_eq!(log.poll(3),Some(51*MB));
  file.set_len(0).unwrap();assert_eq!(log.poll(66),None);
  drop(file);fs::remove_file(path).unwrap();
 }
 #[test]fn patterns(){
  for (r,n,word) in [(0,0,"重复"),(1,0,"循环"),(0,MB,"10 倍")]{
   let mut p=Pattern::default();
   let mut hit=None;
   for i in 0..6{hit=p.record(i*3,r*(i%2)*MB,20*MB,n)}
   assert!(hit.unwrap().contains(word));assert!(p.record(18,0,20*MB,n).is_none());
  }
 }
 #[test]fn budget_and_rollover(){
  let p=Process{tool:"demo".into(),pid:2,direct:true,born:1.,image:String::new()};
  let mut w=Watch::default();w.limit=10;w.day(1);
  assert!(!w.record(&p,0,0,9*MB));assert!(!w.record(&p,0,0,MB));assert!(w.record(&p,0,0,1));assert!(!w.record(&p,0,0,1));assert_eq!(w.notices().len(),1);w.day(2);assert!(!w.record(&p,0,0,MB));
  let mut l=Life::default();assert!(!l.check(0,false));assert!(l.check(60,false));assert!(!l.check(61,false));
 }
}

#[cfg(test)]
mod persistence_tests {
 use super::*;
 fn fixture(tool:&str)->Process{
  Process{tool:tool.into(),pid:42,born:1.,image:String::new(),direct:true}
 }
 #[test]fn one_spike_is_not_repetition(){
  for (r,w) in [(0,31*MB),(31*MB,0)]{
   let mut p=Pattern::default();
   assert_eq!(p.record(0,r,w,0),None);
   for i in 1..6{assert_eq!(p.record(i*3,0,0,0),None)}
  }
 }
 fn ledger(name:&str)->PathBuf{
  std::env::temp_dir().join(format!("guard-ledger-{name}-{}-{}.json",std::process::id(),super::super::audit::now()))
 }
 #[test]fn busy_lock_preserves_delta_without_stalling_monitor(){
  let path=ledger("busy");
  let mut w=Watch::default();w.restore(&path).unwrap();
  let lock=fs::File::create_new(path.with_extension("json.lock")).unwrap();
  lock.lock().unwrap();
  w.record(&fixture("A"),0,0,12);
  assert_eq!(w.save(&path).unwrap_err().kind(),std::io::ErrorKind::WouldBlock);
  drop(lock);
  w.save(&path).unwrap();
  assert_eq!(Watch::read_totals(&path,date()).unwrap()["A"],12);
  fs::remove_file(&path).unwrap();fs::remove_file(path.with_extension("json.lock")).unwrap();
 }
 #[test]fn concurrent_ledgers_and_retry(){
  let path=ledger("concurrent");
  let mut a=Watch::default();let mut b=Watch::default();
  a.restore(&path).unwrap();b.restore(&path).unwrap();
  a.record(&fixture("A"),0,0,195*MB);
  b.record(&fixture("B"),0,0,26*MB);
  std::thread::scope(|s|{
   s.spawn(||a.save(&path).unwrap());
   s.spawn(||b.save(&path).unwrap());
  });
  a.save(&path).unwrap();b.save(&path).unwrap();
  assert_eq!(a.totals,b.totals);
  assert_eq!(a.totals["A"]+a.totals["B"],221*MB);
  a.record(&fixture("A"),0,0,200*MB);
  b.record(&fixture("A"),0,0,106*MB);
  a.save(&path).unwrap();b.save(&path).unwrap();
  assert_eq!(b.totals["A"],501*MB);
  assert_eq!(b.notices().len(),1);
  b.save(&path).unwrap();assert!(b.notices().is_empty());
  a.record(&fixture("A"),0,0,7);
  let valid=fs::read(&path).unwrap();
  fs::write(&path,b"{").unwrap();
  assert!(a.save(&path).is_err());assert_eq!(fs::read(&path).unwrap(),b"{");
  fs::write(&path,valid).unwrap();a.save(&path).unwrap();
  assert_eq!(a.totals["A"],501*MB+7);
  fs::remove_file(&path).unwrap();fs::remove_file(path.with_extension("json.lock")).unwrap();
 }
}

#[cfg(test)] mod deep_ledger {
 use super::*;
 fn p()->Process{Process{tool:"Case16".into(),pid:11,born:1.,image:String::new(),direct:true}}
 fn path(name:&str)->PathBuf{std::env::temp_dir().join(format!("guard17-{}-{name}-{}.json",std::process::id(),super::super::audit::now()))}
 fn cleanup(f:&std::path::Path){
  fs::remove_file(f).unwrap();fs::remove_file(f.with_extension("json.lock")).unwrap();
 }
 #[test]fn daily_once_after_failed_save(){
  let f=path("busy");let mut w=Watch::default();w.restore(&f).unwrap();
  let lock=fs::File::create_new(f.with_extension("json.lock")).unwrap();
  lock.lock().unwrap();w.record(&p(),0,0,500*MB+1);
  assert!(w.save(&f).is_err());let first=w.notices();drop(lock);
  w.save(&f).unwrap();let retry=w.notices();
  assert_eq!(w.totals["Case16"],500*MB+1);
  cleanup(&f);
  assert_eq!(first.len()+retry.len(),1,"first {first:?}, retry {retry:?}");
 }
 #[test]fn restart_preserves_budget(){
  let f=path("restart");
  for i in 1..=6 {
   let mut w=Watch::default();w.restore(&f).unwrap();
   w.record(&p(),0,0,100*MB);w.save(&f).unwrap();
   assert_eq!(w.totals["Case16"],i*100*MB);
   assert_eq!(w.notices().len(),usize::from(i==6));
  }
  cleanup(&f);
 }
 #[test]fn simultaneous_disjoint_writers(){
  let f=path("multi");let barrier=std::sync::Barrier::new(10);
  std::thread::scope(|s|{for i in 0..10 {
   let f=&f;let b=&barrier;s.spawn(move||{
    let mut w=Watch::default();w.restore(f).unwrap();let mut pp=p();pp.tool=format!("P{i}");w.record(&pp,0,0,11*MB);
    b.wait();for _ in 0..4{if w.save(f).is_ok(){return}}panic!("save failed");
   });
  }});
  let mut w=Watch::default();w.restore(&f).unwrap();
  assert_eq!(w.totals.len(),10);assert_eq!(w.totals.values().sum::<u64>(),110*MB);cleanup(&f);
 }
 #[test]fn duplicate_detection_at_capacity(){
  let mut w=Watch::default();
  for i in 0..1024{assert!(!w.ended("Demo","localhost",443,10*MB+i))}
  assert!(w.ended("Demo","localhost",443,10*MB));
 }
 #[test]fn duplicate_when_space_left(){
  let mut w=Watch::default();
  for i in 0..1023{assert!(!w.ended("Demo","localhost",443,10*MB+i))}
  assert!(w.ended("Demo","localhost",443,10*MB));
 }
 #[test]fn ratio_exact_ten_is_not_greater(){
  let mut x=Pattern::default();let mut msg=None;
  for (i,vol) in [10,10,20,20,20,20].into_iter().enumerate(){
    msg=x.record((i*3) as u64,0,vol*MB,if i==0{10*MB}else{0});
  }
  assert!(!msg.is_some_and(|s|s.contains("超过")),"exact ratio 10: {msg:?}");
 }
 #[test]fn high_frequency_nonrepeated_writes(){
  for index in 0..6{
    let mut x=Pattern::default();
    for i in 0..6{assert_eq!(x.record(i*3,0,if i==index{31*MB}else{0},0),None)}
  }
 }
}
