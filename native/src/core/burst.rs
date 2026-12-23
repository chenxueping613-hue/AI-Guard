use std::{
 collections::{HashMap,HashSet,VecDeque},
 hash::{DefaultHasher,Hash,Hasher},fs,io,path::PathBuf
};

use super::event::{Event,Kind};
const MB:u64=1_000_000;
const MAX_WINDOWS:usize=1024;
const MAX_PATHS:usize=4096;
const MAX_TOTAL_PATHS:usize=65536;
fn id(s:impl Hash)->u64{let mut h=DefaultHasher::new();s.hash(&mut h);h.finish()}

pub(super) fn path_id(path:&str)->u64{
 id(path.trim_start_matches(r"\\?\").replace('/',r"\").to_lowercase())
}
// Keep the final byte visible even at a threshold such as 200 MB + 1 B.
pub(super) fn format_bytes(n:u64)->String{
 if n<MB{return format!("{n} B")}
 let whole=n/MB;
 if n%MB==0{return format!("{whole} MB")}
 let fraction=format!("{:06}",n%MB);
 format!("{whole}.{} MB",fraction.trim_end_matches('0'))
}
fn recent(t:u64,s:u64,length:u64)->bool{t.checked_sub(s).is_some_and(|age|age<length)}

#[derive(Default)]
struct Window{
 files:HashMap<u64,u64>,
 created:HashMap<u64,u64>,
 rx:VecDeque<(u64,u64)>,
 last:Option<u64>
}
impl Window{
 fn write(&mut self,t:u64,k:u64,room:bool)->bool{
  // Security events can arrive newest-first. An older event must not shorten a path's lifetime.
  if let Some(previous)=self.files.get_mut(&k){*previous=(*previous).max(t);return true}
  if !room || self.files.len()>=MAX_PATHS{return false}
  self.files.insert(k,t);
  true
 }
 fn add(&mut self,t:u64,n:u64){
  // All measured connections in a second share a bucket, including genuine zero deltas.
  if let Some((s,bytes))=self.rx.back_mut(){
   if *s==t{*bytes=bytes.saturating_add(n);return}
   if *s>t{self.rx.clear()}
  }
  while self.rx.front().is_some_and(|&(s,_)|!recent(t,s,60)){self.rx.pop_front();}
  self.rx.push_back((t,n));
 }
 fn total(&self)->Option<u64>{
  self.rx.iter().map(|&(_,n)|n).reduce(u64::saturating_add)
 }
 fn expire(&mut self,t:u64,measured_at:u64){
  self.created.retain(|_,s|recent(t,*s,60));
  self.files.retain(|_,s|recent(t,*s,60));
  if self.files.capacity()>128.max(4*self.files.len()){self.files.shrink_to_fit()}
  self.rx.retain(|&(s,_)|recent(measured_at,s,60));
  if self.last.is_some_and(|s|!recent(t,s,120)){self.last=None}
 }
 fn due(&mut self,t:u64)->bool{
  if self.last.is_some(){return false}
  self.last=Some(t);
  true
 }
 fn active(&self)->bool{!self.files.is_empty()||!self.rx.is_empty()||self.last.is_some()}
}
fn window<K:Hash+Eq>(table:&mut HashMap<K,Window>,key:K)->Option<&mut Window>{
 if table.len()>=MAX_WINDOWS{return table.get_mut(&key)}
 Some(table.entry(key).or_default())
}

#[derive(Default)]
pub struct Bursts{
 tools:HashMap<String,Window>,
 measured_at:Option<u64>,
 // A tool can own several independent workers. PID alone is reusable.
 processes:HashMap<(String,u32,u64),Window>,
 paths:usize,
 dir:Option<(PathBuf,HashSet<u64>,Window)>,
 last_warning:Option<u64>
}
impl Bursts{
 fn full(&mut self,t:u64){
  if !self.last_warning.is_some_and(|s|recent(t,s,120)){
   eprintln!("60 秒统计达到容量上限，部分进程或路径可能未计入");
   self.last_warning=Some(t);
  }
 }
 pub fn receive(&mut self,t:u64,tool:&str,n:u64){
  if let Some(w)=window(&mut self.tools,tool.to_owned()){w.add(t,n)}else{self.full(t)}
 }
 pub fn measure_at(&mut self,at:u64,bucket:u64,tool:&str,pid:u32,born:f64,n:u64){
  self.measured_at=Some(at);
  self.measured(bucket,tool,pid,born,n);
 }
 fn measured(&mut self,t:u64,tool:&str,pid:u32,born:f64,n:u64){
  self.receive(t,tool,n);
  let key=(tool.to_owned(),pid,born.to_bits());
  if let Some(w)=window(&mut self.processes,key){w.add(t,n)}else{self.full(t)}
 }
 pub fn audit(&mut self,t:u64,hit:&serde_json::Value){
  if hit[8]!=true{return}
  let (Some(pid),Some(born),Some(tool),Some(age),Some(path))=
   (hit[0].as_u64().and_then(|n|u32::try_from(n).ok()),hit[1].as_f64(),hit[2].as_str(),hit[4].as_f64(),hit[5].as_str()) else{return};
  if !(0.0..60.0).contains(&age){return}
  self.file((tool.to_owned(),pid,born.to_bits()),t.saturating_sub(age as u64),path_id(path),false)
 }
 pub fn creation(&mut self,p:&super::Process,t:u64,path:u64){
  self.file((p.tool.clone(),p.pid,p.born.to_bits()),t,path,true)
 }
 fn file(&mut self,key:(String,u32,u64),t:u64,path:u64,created:bool){
  let Some(w)=window(&mut self.processes,key) else{return self.full(t)};
  let before=w.files.len();
  if !w.write(t,path,self.paths<MAX_TOTAL_PATHS){return self.full(t)}
  if created{w.created.entry(path).and_modify(|old|*old=(*old).max(t)).or_insert(t);}
  self.paths+=w.files.len()-before;
 }
 pub fn watch(&mut self,path:PathBuf)->io::Result<()>{
  self.dir=Some((path.clone(),snapshot(&path)?,Window::default()));Ok(())
 }
 pub fn poll(&mut self,t:u64,count:usize,mb:u64)->Vec<Event>{
  let mut out=Vec::new();
  // Audit delivery can cross a second boundary. Judge the TCP window at
  // the instant the counters were sampled, independently of file timestamps.
  let measured_at=self.measured_at.take().unwrap_or(t);
  let mut paths=0;
  self.processes.retain(|(tool,pid,_),w|{
   w.expire(t,measured_at);
   let n=w.files.len();
   paths+=n;
   if n>=count && count!=0 && w.due(t){
    let kind=if w.created.is_empty(){Kind::Writes{pid:*pid,paths:n,received:w.total()}}
    else{Kind::Created{pid:*pid,paths:n,created:w.created.len(),received:w.total()}};
    out.push(Event::new(tool,kind));
   }
   w.active()
  });
  self.paths=paths;
  self.tools.retain(|tool,w|{
   w.expire(t,measured_at);
   if let Some(bytes)=w.total(){
    if mb>0 && bytes>mb.saturating_mul(MB) && w.due(t){
     out.push(Event::new(tool,Kind::Minute{bytes,limit:mb}));
    }
   }
   w.active()
  });
  if let Some((path,old,w))=&mut self.dir{
   match snapshot(path){
    Ok(new)=>{
     w.expire(t,measured_at);
     for k in new.difference(old){w.write(t,*k,true);}
     *old=new;
     if w.files.len()>=count && count!=0 && w.due(t){
      out.push(Event::new(path.display().to_string(),Kind::NewNames{count:w.files.len()}))
     }
    }
    Err(e)=>{out.push(Event::new("目录监测停止",Kind::MonitorError(e.to_string())));self.dir=None}
   }
  }
  out
 }
}
fn snapshot(path:&PathBuf)->io::Result<HashSet<u64>>{
 let mut set=HashSet::new();
 for (i,item) in fs::read_dir(path)?.enumerate(){
  if i>=MAX_PATHS{return Err(io::Error::other("目录超过 4096 项，请选择较小目录"))}
  let f=item?;
  if f.file_type()?.is_file(){set.insert(id(f.file_name()));}
 }
 Ok(set)
}

#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;

 fn writes(b:&mut Bursts,t:u64,pid:u32,born:f64,indices:std::ops::Range<u32>){
  for n in indices{b.audit(t,&json!([pid,born,"A","",0,format!("file{n}"),"","",true]))}
 }
 #[test] fn separate_processes_and_reused_pid(){
  let mut b=Bursts::default();
  writes(&mut b,100,7,1.,0..15);
  writes(&mut b,100,8,1.,15..30);
  writes(&mut b,100,7,2.,15..30);
  b.measured(100,"A",8,1.,2);
  b.measured(100,"A",7,2.,3);
  b.measured(100,"B",7,1.,4);
  b.receive(100,"A",500);
  assert!(b.poll(100,30,200).is_empty());
  writes(&mut b,101,7,1.,0..30);
  assert_eq!(b.poll(101,30,200),[Event::new("A",Kind::Writes{pid:7,paths:30,received:None})]);
 }
 #[test] fn measured_zero_one_and_missing(){
  for (bytes,expected) in [(Some(0),"已测接收 0 B"),(Some(1),"已测接收 1 B"),(None,"接收量未知")]{
   let mut b=Bursts::default();
   if let Some(n)=bytes{b.measured(100,"A",7,1.,n)}
   writes(&mut b,100,7,1.,0..30);
   let msgs=b.poll(100,30,200);
   assert_eq!(msgs.len(),1);
   assert!(msgs[0].to_string().ends_with(expected)&&!msgs[0].to_string().contains("下载"));
  }
 }
 #[test] fn independent_tool_threshold_and_cooldown(){
  let mut b=Bursts::default();
  writes(&mut b,100,7,1.,0..30);
  b.measured(100,"A",7,1.,80*MB);
  b.measured(100,"A",8,1.,120*MB);
  let msgs=b.poll(100,30,200);
  assert_eq!(msgs,[Event::new("A",Kind::Writes{pid:7,paths:30,received:Some(80*MB)})]);
  b.measured(101,"A",8,1.,1);
  assert_eq!(b.poll(101,30,200),[Event::new("A",Kind::Minute{bytes:200*MB+1,limit:200})]);
  assert!(b.poll(102,30,200).is_empty());
  b.receive(220,"A",201*MB);
  assert!(b.poll(220,30,200).is_empty());
  assert_eq!(b.poll(221,30,200).len(),1);
 }
 #[test] fn write_and_traffic_together(){
  let mut b=Bursts::default();
  b.measured(100,"A",8,1.,200*MB+1);
  writes(&mut b,100,7,1.,0..30);
  let msgs=b.poll(100,30,200);
  assert_eq!(msgs.len(),2);
  assert!(msgs.iter().any(|s|matches!(s.kind,Kind::Writes{pid:7,received:None,..})));
  assert!(msgs.iter().any(|s|matches!(s.kind,Kind::Minute{..})));
 }
 #[test] fn expiry_and_out_of_order_audit(){
  let mut b=Bursts::default();
  b.measured(100,"A",7,1.,42);
  writes(&mut b,101,7,1.,0..1);
  b.audit(101,&json!([7,1,"A","",11,"FILE0","","",true]));
  b.audit(101,&json!([7,1,"A","",0,"file1","","",false]));
  b.audit(101,&json!([7,1,"A","",60,"file2","","",true]));
  assert!(b.poll(101,2,1).is_empty());
  writes(&mut b,160,7,1.,1..2);
  assert!(b.poll(160,2,1)[0].to_string().ends_with("接收量未知"));
  assert!(b.poll(280,2,1).is_empty());
  assert!(b.processes.is_empty()&&b.tools.is_empty()&&b.paths==0);
 }
 #[test] fn bounded_history(){
  let mut b=Bursts::default();
  for t in 0..200{
   b.measured(t,"A",0,1.,5);
   b.measured(t,"A",0,1.,0);
  }
  assert_eq!(b.tools["A"].rx.len(),60);
  assert_eq!(b.tools["A"].total(),Some(300));
  for pid in 0..=MAX_WINDOWS as u32{b.measured(200,"A",pid,1.,1)}
  assert_eq!(b.processes.len(),MAX_WINDOWS);
  assert_eq!(b.tools["A"].total(),Some(295+MAX_WINDOWS as u64+1));
  writes(&mut b,200,0,1.,0..MAX_PATHS as u32+1);
  assert_eq!(b.paths,MAX_PATHS);
 }
}

#[test] fn creation_and_audit_deduplicate_per_instance(){
 let mut b=Bursts::default();
 let p=super::Process{tool:"A".into(),pid:7,born:1.,image:String::new(),direct:true};
 b.creation(&p,100,path_id("E:/tmp/File"));
 b.audit(100,&serde_json::json!([7,1.,"A","",0,"e:/tmp/file","","",true]));
 assert!(b.poll(100,2,200).is_empty());
 b.audit(101,&serde_json::json!([7,1.,"A","",0,"e:/tmp/other","","",true]));
 assert!(matches!(b.poll(101,2,200)[0].kind,Kind::Created{pid:7,paths:2,created:1,..}));
 assert!(b.poll(223,2,200).is_empty());
 assert!(b.processes.is_empty());
}
