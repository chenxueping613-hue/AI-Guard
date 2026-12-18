//! Session-only rules. A signal never authorizes a different process, even
//! when two processes share a product name or a PID was recycled.
use crate::lease;
use serde_json::{json,Value};
use std::{collections::{HashMap,HashSet},sync::{LazyLock,Mutex},time::{Instant,Duration}};

#[derive(Clone,Copy,Hash,PartialEq,Eq,Debug)]
struct Key(u32,u64);
fn key(v:&Value)->Option<Key>{
    Some(Key(v[0].as_u64()?.try_into().ok()?,v[1].as_f64()?.to_bits()))
}
#[derive(Default)]
struct Window {
    streak:[u8;4],
    received:std::collections::VecDeque<(Instant,u64)>,
    previous:Option<(u64,u64)>,
    last:Option<Instant>,
}
impl Window {
    fn volume(&mut self,now:Instant,received:Option<u64>,max_mb:u64)->Option<f64>{
        self.received.retain(|(at,_)|now.duration_since(*at)<Duration::from_secs(60));
        let bytes=received?;
        if bytes==0 || max_mb==0 {return None}
        self.received.push_back((now,bytes));
        if self.received.len()>600 {self.received.pop_front();}
        let total=self.received.iter().fold(0u64,|sum,(_,n)|sum.saturating_add(*n));
        (total>=max_mb.saturating_mul(1_000_000)).then_some(total as f64/1e6)
    }
    fn update(&mut self,now:Instant,elapsed:f64,bytes:[Option<u64>;4],limits:[f64;4])->Vec<(usize,f64)>{
        let mut hits=Vec::new();
        if elapsed>12.0 || elapsed<0.1 || self.last.is_some_and(|t|now.duration_since(t).as_secs_f64()>12.0) {
            self.streak=[0;4];
            self.last=Some(now);
            return hits
        }
        self.last=Some(now);
        for i in 0..4 {
            let rate=bytes[i].unwrap_or(0) as f64/elapsed/1e6;
            if limits[i]>0.0 && rate>=limits[i] {
                self.streak[i]=self.streak[i].saturating_add(1);
                if self.streak[i]>=3 {hits.push((i,rate));}
            } else {self.streak[i]=0;}
        }
        hits
    }
}
struct Target {key:Key,name:String,path:String,auto:bool,armed:Instant}
#[derive(Default)]
struct Engine {
    target:Option<Target>,
    lease:Option<lease::Lease>,
    pending:Option<Instant>,
    windows:HashMap<Key,Window>,
    last:HashMap<(Key,usize),Instant>,
    limits:[f64;4],
    max_mb:u64,
    cooldown:Option<Instant>,
}
static ENGINE:LazyLock<Mutex<Engine>>=LazyLock::new(Default::default);
const LABELS:[&str;8]=["读 I/O","写 I/O","TCP 发送","TCP 接收","敏感目录访问","范围外访问","近 60 秒 TCP 接收","当日接收超预算"];
pub fn eligible(name:&str,path:&str)->bool{
    let Some(stem)=std::path::Path::new(path).file_name().and_then(|s|s.to_str()) else{return false};
    let lower=stem.to_ascii_lowercase();
    let Some(exe)=lower.strip_suffix(".exe") else{return false};
    !exe.contains("service") && !name.contains("待核") && include_str!("tools.tsv").lines().any(|line|line.split_once('\t')==Some((exe,name)))
}
impl Engine {
    fn active(&self)->bool {self.lease.as_ref().is_some_and(lease::Lease::running)}
    fn reset(&mut self){
        self.target=None;
        self.lease=None;
        self.pending=None;
        self.windows.clear();
        self.last.clear();
    }
    fn engage(&mut self,now:Instant)->String{
        self.pending=None;
        let Some(t)=&self.target else{return "观察".into()};
        if self.active() || self.cooldown.is_some_and(|at|now.duration_since(at)<Duration::from_secs(60)){
            return "冷却中，仅提醒".into()
        }
        self.cooldown=Some(now);
        match lease::pause(t.key.0,f64::from_bits(t.key.1),t.path.clone(),Duration::from_secs(15)){
            Ok(lease)=>{self.lease=Some(lease);"已暂停 15 秒".into()}
            Err(e)=>format!("暂停失败 · {e}")
        }
    }
    fn event(&mut self,now:Instant,k:Key,name:&str,index:usize,detail:String,can_act:bool)->Option<String>{
        if self.last.get(&(k,index)).is_some_and(|time|now.duration_since(*time)<Duration::from_secs(60)){
            return None
        }
        self.last.insert((k,index),now);
        let mut action="仅提醒".to_owned();
        if let Some(t)=&self.target {
            if can_act && t.key==k && t.name==name && !self.active() {
                if t.auto {action=self.engage(now)}
                else {
                    self.pending=Some(now);
                    action="可在 30 秒内确认暂停".into();
                }
            }
        }
        Some(format!("{name} PID {} · {} {detail} · {action}",k.0,LABELS[index]))
    }
    fn command(&mut self,v:&Value,now:Instant)->Option<Value>{
        self.last.retain(|_,t|now.duration_since(*t)<Duration::from_secs(60));
        if self.pending.is_some_and(|t|now.duration_since(t)>=Duration::from_secs(30)){self.pending=None}
        match v[1].as_str()? {
            "status"=>return Some(json!({
                "available":lease::supported(),"paused":self.active(),"pending":self.pending.is_some(),
                "mode":self.target.as_ref().map_or("observe",|t|if t.auto{"auto"}else{"ask"}),
                "pid":self.target.as_ref().map(|t|t.key.0),
                "name":self.target.as_ref().map(|t|&t.name),
                "tracked":self.windows.len()
            })),
            "reset"=>self.reset(),
            "resume"=>{self.lease=None;self.pending=None;self.cooldown=Some(now);}
            "approve"=>{
                if self.pending.is_none(){return Some(json!("已过期"))}
                return Some(json!(self.engage(now)))
            }
            "arm"=>{
                let k=key(&v[2])?;
                let name=v[2][2].as_str()?;
                let path=v[2][3].as_str()?;
                let mode=v[3].as_str()?;
                if !matches!(mode,"auto"|"ask") || !eligible(name,path) || !lease::supported(){
                    return Some(json!({"error":"仅支持本机内置规则匹配的独立 AI 进程和支持可撤销暂停的 Windows 系统"}))
                }
                if let Err(e)=lease::validate(k.0,f64::from_bits(k.1),path){
                    return Some(json!({"error":e}))
                }
                self.reset();
                self.target=Some(Target{key:k,name:name.into(),path:path.into(),auto:mode=="auto",armed:now});
            }
            "files"=>{
                let mut events=Vec::new();
                for row in v[2].as_array()? {
                    let k=key(row)?;
                    let name=row[2].as_str()?;
                    let age=row[4].as_f64()?;
                    let fresh=(0.0..=10.0).contains(&age) && self.target.as_ref().is_some_and(|t|now.duration_since(t.armed).as_secs_f64()>=age);
                    let index=match row[3].as_str()? {"敏感目录"=>4,"范围外"=>5,_=>continue};
                    if let Some(s)=self.event(now,k,name,index,"· 请核对目录规则".into(),fresh){events.push(s)}
                }
                return Some(json!(events))
            }
            "sample"=>{
                let elapsed=v[2].as_f64()?;
                let mut limits=[0.;4];
                for i in 0..4 {limits[i]=v[3][i].as_f64()?;}
                let max_mb=v[3][4].as_u64().unwrap_or(0);
                if limits!=self.limits || max_mb!=self.max_mb {
                    self.windows.clear();self.limits=limits;self.max_mb=max_mb;
                }
                let mut direct=HashSet::new();
                let mut live=HashSet::new();
                let mut events=Vec::new();
                for row in v[4].as_array()? {
                    let k=key(row)?;
                    if !live.insert(k){continue}
                    let name=row[2].as_str()?;
                    let w=self.windows.entry(k).or_default();
                    let (read,write)=if row[3].is_null(){
                        // Descendants get separate baselines and never inherit permission to pause.
                        let current=crate::monitor::verified_counters(k.0,f64::from_bits(k.1));
                        let delta=w.previous.zip(current).map(|(a,b)|(b.0.saturating_sub(a.0),b.1.saturating_sub(a.1)));
                        w.previous=current;
                        (delta.map(|p|p.0),delta.map(|p|p.1))
                    } else {(row[3].as_u64(),row[4].as_u64())};
                    let bytes=[read,write,row[5].as_u64(),row[6].as_u64()];
                    let direct_sample=!row[3].is_null() && v[5]!="notify";
                    if !row[3].is_null() {direct.insert(k);}
                    let rates=w.update(now,elapsed,bytes,limits);
                    if let Some(mb)=w.volume(now,bytes[3],max_mb) {
                        if let Some(s)=self.event(now,k,name,6,format!("{mb:.1} MB"),direct_sample && elapsed<=12.0){
                            events.push(s);
                        }
                    }
                    if row[7]==true{
                        if let Some(s)=self.event(now,k,name,7,"· 已测流量".into(),direct_sample){events.push(s)}
                    }
                    for (index,rate) in rates {
                        if let Some(s)=self.event(now,k,name,index,format!("{rate:.2} MB/s · 连续 3 次超限"),direct_sample){
                            events.push(s);
                        }
                    }
                }
                self.windows.retain(|k,_|live.contains(k));
                if let Some(t)=&self.target{
                    if !direct.contains(&t.key) {
                        events.push(format!("{} PID {} · 目标退出或失去采样，已切回观察模式",t.name,t.key.0));
                        self.reset()
                    }
                }
                return Some(json!(events))
            }
            _=>return None
        }
        Some(json!(true))
    }
}
pub fn run(v:&Value)->Option<Value>{ENGINE.lock().ok()?.command(v,Instant::now())}

#[cfg(test)]
pub fn exercise_fixture(pid:u32,born:f64,path:String,automatic:bool,check:impl FnOnce()){
    let mut e=Engine::default();
    let start=Instant::now();
    e.target=Some(Target{key:Key(pid,born.to_bits()),path,name:"fixture".into(),auto:automatic,armed:start});
    let observe=json!(["protect","sample",3,[1,1,1,1],[[pid,born,"fixture",0,6000000,0,6000000,true]],"notify"]);
    for _ in 0..3{e.command(&observe,start).unwrap();}
    assert!(!e.active() && e.pending.is_none() && e.target.is_some());
    e.windows.clear();
    e.last.clear();
    if automatic {
        let payload=json!(["protect","sample",3,[1,1,1,1,500],[[pid,born,"fixture",0,6_000_000,null,null]]]);
        for _ in 0..2 {
            assert_eq!(e.command(&payload,start).unwrap(),json!([]));
            assert!(!e.active());
        }
        let hit=e.command(&payload,start).unwrap();
        assert!(hit[0].as_str().unwrap().contains("已暂停"));
    } else {
        e.command(&json!(["protect","files",[[pid,born,"fixture","敏感目录",0]]]),start).unwrap();
        assert!(e.pending.is_some() && !e.active());
        assert_eq!(e.command(&json!(["protect","approve"]),start).unwrap(),"已暂停 15 秒");
    }
    assert!(e.active());
    check();
    e.command(&json!(["protect","reset"]),start).unwrap();
    assert!(!e.active());
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn thresholds_and_gaps(){
        let now=Instant::now();
        let mut engine=Engine::default();
        let sample=|born,net:Option<u64>,gap|json!(["protect","sample",gap,[2,2,2,2],[[8,born,"A",0,0,null,net]]]);
        for (i,(born,net,gap)) in [(1,Some(6000000),3),(1,Some(6000000),3),(1,None,3),(1,Some(6000000),3),(2,Some(6000000),3),(2,Some(6000000),15),(2,Some(6000000),3),(2,Some(6000000),3),(2,Some(6000000),3),(2,Some(6000000),3)].into_iter().enumerate(){
            let events=engine.command(&sample(born,net,gap),now).unwrap();
            assert_eq!(events.as_array().unwrap().len(),usize::from(i==8));
        }
        assert!(!engine.active());
    }
    #[test]fn slow_download_and_expiry(){
        let now=Instant::now();
        let mut w=Window::default();
        assert_eq!(w.volume(now,Some(300_000_000),500),None);
        assert_eq!(w.volume(now+Duration::from_secs(45),Some(200_000_000),500),Some(500.0));
        assert_eq!(w.volume(now+Duration::from_secs(60),Some(1),500),None);
        assert_eq!(w.volume(now+Duration::from_secs(61),None,500),None);
    }
    #[test]fn scoped_and_expiring(){
        let now=Instant::now();
        let mut e=Engine::default();
        e.target=Some(Target{key:Key(8,1f64.to_bits()),name:"Codex".into(),path:String::new(),auto:false,armed:now});
        let files=json!(["protect","files",[[9,1,"Codex","敏感目录",0],[8,2,"Codex","范围外",0],[8,1,"Codex","敏感目录",11]]]);
        e.command(&files,now).unwrap();
        assert!(e.pending.is_none());
        e.command(&json!(["protect","files",[[8,1,"Codex","范围外",0]]]),now).unwrap();
        assert!(e.pending.is_some());
        assert_eq!(e.command(&json!(["protect","approve"]),now+Duration::from_secs(31)).unwrap(),"已过期");
        assert!(!eligible("Codex",r"C:\Python\python.exe"));
        assert!(!eligible("Codex",r"C:\codex-windows-sandbox-service.exe"));
    }
}
