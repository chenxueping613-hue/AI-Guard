//! Match audit metadata only. Never open paths mentioned by an event.
use serde_json::Value;
use std::{collections::HashMap,sync::OnceLock,time::{Instant,Duration}};

fn category(path:&str,home:&str)->Option<(&'static str,&'static str)>{
    let leaf=path.rsplit('\\').next()?;
    if leaf==".env" || leaf.starts_with(".env.") && !matches!(leaf,".env.example"|".env.sample"|".env.template"){
        return Some(("",".env"))
    }
    if home.is_empty(){return None}
    let relative=path.strip_prefix(home.trim_end_matches('\\'))?.strip_prefix('\\')?;
    match relative{
        ".claude.json"=>Some(("Claude","Claude .claude.json")),
        ".claude\\.credentials.json"=>Some(("Claude","Claude .claude/.credentials.json")),
        ".git-credentials"=>Some(("",".git-credentials")),
        ".npmrc"=>Some(("",".npmrc")),
        ".codex\\auth.json"=>Some(("Codex","Codex .codex/auth.json")),
        _=>match relative.split('\\').next()?{
            ".cursor"=>Some(("Cursor","Cursor 配置目录")),
            ".ssh"=>Some(("",".ssh")),
            ".aws"=>Some(("",".aws")),
            ".azure"=>Some(("",".azure")),
            ".kube"=>Some(("",".kube")),
            ".gnupg"=>Some(("",".gnupg")),
            _=>None
        }
    }
}
fn classify(path:&str,home:&str,tool:&str,read:bool)->Option<Value>{
    let (owner,target)=category(path,home)?;
    let cross=read && !owner.is_empty() && !owner.eq_ignore_ascii_case(tool);
    Some(serde_json::json!({"target":target,"cross":cross}))
}
pub fn preset(path:&str,tool:&str,read:bool)->Option<Value>{
    static HOME:OnceLock<String>=OnceLock::new();
    let home=HOME.get_or_init(||std::env::var("USERPROFILE").unwrap_or_default().replace('/',"\\").to_lowercase());
    classify(path,home,tool,read)
}

// Target identity is local to this process. Only the category and count leave this module.
use super::event::{Event,Kind};
use std::collections::HashSet;
use std::hash::{BuildHasher,RandomState};
#[derive(Debug,Hash,Clone,Eq,PartialEq)]
struct Key{tool:String,pid:u32,born:u64,cross:bool,target:String}
struct Group{start:Instant,paths:HashSet<u64>}
#[derive(Default)]
pub struct Alerts{
    entries:HashMap<Key,Group>,
    ids:RandomState,
    warned:bool,
}
impl Alerts{
    pub fn collect(&mut self,hits:&[Value])->Vec<Event>{
        self.collect_at(hits,Instant::now())
    }
    fn collect_at(&mut self,hits:&[Value],now:Instant)->Vec<Event>{
        self.entries.retain(|_,g|now.saturating_duration_since(g.start)<Duration::from_secs(60));
        let mut changed=Vec::new();
        let mut full=false;
        for hit in hits{
            let (Some(tool),Some(pid),Some(born),Some(path),Some(target),Some(cross))=(
                hit[2].as_str(),hit[0].as_u64().and_then(|n|u32::try_from(n).ok()),
                hit[1].as_f64(),hit[5].as_str(),hit[9]["target"].as_str(),hit[9]["cross"].as_bool()
            ) else{continue};
            if hit[6]!="访问 4663"{continue}
            let key=Key{tool:tool.into(),pid,born:born.to_bits(),cross,target:target.into()};
            if self.entries.len()>=1024 && !self.entries.contains_key(&key){full=true;continue}
            let group=self.entries.entry(key.clone()).or_insert_with(||Group{start:now,paths:HashSet::new()});
            let id=self.ids.hash_one(path.trim_start_matches(r"\\?\").replace('/',r"\").to_lowercase());
            if group.paths.len()>=256 && !group.paths.contains(&id){full=true;continue}
            if group.paths.insert(id) && !changed.contains(&key){changed.push(key)}
        }
        if full && !self.warned {eprintln!("敏感目标统计达到容量上限，部分提醒可能不完整")}
        self.warned=full;
        changed.into_iter().map(|key|{
            let targets=self.entries[&key].paths.len();
            Event::new(key.tool,Kind::Sensitive{pid:key.pid,cross:key.cross,target:key.target,targets})
        }).collect()
    }
}
#[test] fn scope_and_owner(){
    let home=r"c:\users\demo";
    let path=r"c:\users\demo\.codex\auth.json";
    assert_eq!(classify(path,home,"Claude",true).unwrap()["cross"],true);
    for (tool,read) in [("Codex",true),("Claude",false)]{
        assert_eq!(classify(path,home,tool,read).unwrap()["cross"],false);
    }
    for p in [r"c:\users\demo2\.ssh\key",r"c:\users\demo\.ssh-old\key",r"d:\repo\.env.example"]{
        assert!(category(p,home).is_none());
    }
    for p in [r"d:\repo\.env",r"c:\users\demo\.aws\config",r"c:\users\demo\.npmrc",r"c:\users\demo\.git-credentials",r"c:\users\demo\.claude.json",r"c:\users\demo\.cursor\settings"]{
        assert!(category(p,home).is_some());
    }
}
#[test] fn alert_redaction(){
    let mut a=Alerts::default();
    let row=|pid:u32,born:f64,path:&str|serde_json::json!([pid,born,"A","",0,path,"访问 4663","0x1",false,{"target":".env","cross":false}]);
    let now=Instant::now();
    let x=row(12,1.,r"D:\private\.env");
    let y=row(12,1.,r"D:\another\.env");
    let out=a.collect_at(&[x.clone(),x.clone(),y.clone()],now);
    assert_eq!(out.len(),1);
    assert_eq!(out[0].to_string(),"A · 敏感路径访问 · .env · PID 12 · 累计 2 个目标");
    assert!(a.collect_at(&[row(12,1.,"D:/PRIVATE/.env"),y],now).is_empty());
    assert_eq!(a.collect_at(&[row(13,1.,"other"),row(12,2.,"other")],now).len(),2);
    let more=a.collect_at(&[row(12,1.,"D:/other/.env")],now+Duration::from_secs(59));
    assert_eq!(more[0].lines().1,"PID 12 · 4663 · 累计 3 个目标");
    let out=a.collect_at(&[x.clone()],now+Duration::from_secs(60));
    assert_eq!(out[0].to_string(),"A · 敏感路径访问 · .env · PID 12");
    let mut denied=x;
    denied[6]=serde_json::json!("拒绝 4656");
    assert!(Alerts::default().collect(&[denied]).is_empty());
}
