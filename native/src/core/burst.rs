use std::{collections::{HashMap,HashSet,VecDeque},hash::{DefaultHasher,Hash,Hasher},fs,io,path::PathBuf};
fn id(s:impl Hash)->u64{let mut h=DefaultHasher::new();s.hash(&mut h);h.finish()}
#[derive(Default)]
struct Window{
 files:HashMap<u64,u64>,rx:VecDeque<(u64,u64)>,last:Option<(u64,u8)>
}
impl Window{
 fn write(&mut self,t:u64,k:u64){
 if self.files.len()<4096 || self.files.contains_key(&k){self.files.insert(k,t);}
 }
 fn check(&mut self,t:u64,count:usize,mb:u64)->Option<String>{
 self.files.retain(|_,s|s.saturating_add(60)>t);
 self.rx.retain(|(s,_)|s+60>t);
 let bytes=self.rx.iter().fold(0u64,|a,x|a.saturating_add(x.1));
 let n=self.files.len();
 let flags=(n>=count) as u8 | (((mb>0 && bytes>mb.saturating_mul(1000000)) as u8)<<1);
 if flags==0{return None}
 let mask=if flags&1!=0 && bytes>0{flags|4}else{flags};
 if let Some((at,seen))=self.last{
 if t<at+120 && mask & !seen==0{return None}
 }
 self.last=Some((t,mask));
 let reason=if mask&4!=0{"疑似批量下载"}else if mask&1!=0{"批量写入，下载未确认"}else{"大量接收"};
 let rx=if bytes>0{format!("已测接收 {:.3} MB",bytes as f64/1e6)}else{"未观察到接收量".into()};
 let limit=if flags&2!=0{format!(" · 超过 {mb} MB")}else{String::new()};
 Some(format!("{reason}{limit} · 60 秒内记录到 {n} 个不同写入路径 · {rx}"))
 }
}
#[derive(Default)]
pub struct Bursts{
 tools:HashMap<String,Window>,dir:Option<(PathBuf,HashSet<u64>,Window)>
}
impl Bursts{
 pub fn receive(&mut self,t:u64,tool:&str,n:u64){
 if n>0{self.tools.entry(tool.into()).or_default().rx.push_back((t,n))}
 }
 pub fn audit(&mut self,t:u64,hit:&serde_json::Value){
 if hit[8]!=true{return}
 if let (Some(tool),Some(path),Some(age))=(hit[2].as_str(),hit[5].as_str(),hit[4].as_f64()){
 if (0.0..60.0).contains(&age){self.tools.entry(tool.into()).or_default().write(t.saturating_sub(age as u64),id(path.to_lowercase()));}
 }
 }
 pub fn watch(&mut self,path:PathBuf)->io::Result<()>{
 self.dir=Some((path.clone(),snapshot(&path)?,Window::default()));Ok(())
 }
 pub fn poll(&mut self,t:u64,count:usize,mb:u64)->Vec<String>{
 let mut out=Vec::new();
 self.tools.retain(|tool,w|{
 if let Some(msg)=w.check(t,count,mb){out.push(format!("{tool} · {msg}"))}
 !w.files.is_empty()||!w.rx.is_empty()||w.last.is_some_and(|x|x.0+120>t)
 });
 if let Some((path,old,w))=&mut self.dir{
 match snapshot(path){
 Ok(new)=>{
 for k in new.difference(old){w.write(t,*k)}
 *old=new;
 if w.check(t,count,0).is_some(){out.push(format!("{} · 60 秒内新增 {} 个不同文件名 · 来源程序未知",path.display(),w.files.len()))}
 }
 Err(e)=>{out.push(format!("目录监测停止 · {e}"));self.dir=None}
 }
 }
 out
 }
}
fn snapshot(path:&PathBuf)->io::Result<HashSet<u64>>{
 let mut set=HashSet::new();
 for (i,item) in fs::read_dir(path)?.enumerate(){
 if i>=4096{return Err(io::Error::other("目录超过 4096 项，请选择较小目录"))}
 let f=item?;
 if f.file_type()?.is_file(){set.insert(id(f.file_name()));}
 }
 Ok(set)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn correlation(){
 let mut b=Bursts::default();
 for i in 0..60{b.audit(100,&serde_json::json!([1,1,"A","",0,format!("file{}",i%30),"","",true]))}
 b.receive(100,"B",1);
 assert!(b.poll(100,30,500)[0].contains("下载未确认"));
 b.receive(101,"A",400000);
 b.receive(101,"A",600000);
 let msgs=b.poll(101,30,1);
 assert!(msgs[0].contains("疑似批量下载")&&msgs[0].contains("30 个")&&msgs[0].contains("1.000"));
 assert!(b.poll(102,30,1).is_empty());
 assert!(b.poll(161,30,1).is_empty());
 b.receive(225,"A",1000000);
 assert!(b.poll(225,30,1).is_empty());
 b.receive(225,"A",1);
 assert!(b.poll(225,30,1)[0].contains("大量接收"));
 }
}
