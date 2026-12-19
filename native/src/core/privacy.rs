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
fn classify(path:&str,home:&str,tool:&str,read:bool)->Option<String>{
    let (owner,name)=category(path,home)?;
    let kind=if read && !owner.is_empty() && !owner.eq_ignore_ascii_case(tool){
        "跨工具读取"
    }else{"敏感路径访问"};
    Some(format!("{kind} · {name}"))
}
pub fn preset(path:&str,tool:&str,read:bool)->Option<String>{
    static HOME:OnceLock<String>=OnceLock::new();
    let home=HOME.get_or_init(||std::env::var("USERPROFILE").unwrap_or_default().replace('/',"\\").to_lowercase());
    classify(path,home,tool,read)
}

#[derive(Default)]
pub struct Alerts(HashMap<String,Instant>);
impl Alerts{
    pub fn collect(&mut self,hits:&[Value])->Vec<String>{
        let now=Instant::now();
        self.0.retain(|_,t|now.duration_since(*t)<Duration::from_secs(60));
        let mut out=Vec::new();
        for hit in hits{
            if let (Some(tool),Some(reason))=(hit[2].as_str(),hit[9].as_str()){
                let key=format!("{tool} · {reason} · PID {}",hit[0]);
                if !self.0.contains_key(&key) && self.0.len()<1024{
                    self.0.insert(key.clone(),now);
                    out.push(key);
                }
            }
        }
        out
    }
}
#[test] fn scope_and_owner(){
    let home=r"c:\users\demo";
    let path=r"c:\users\demo\.codex\auth.json";
    assert!(classify(path,home,"Claude",true).unwrap().starts_with("跨工具读取"));
    for (tool,read) in [("Codex",true),("Claude",false)]{
        assert!(classify(path,home,tool,read).unwrap().starts_with("敏感路径访问"));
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
    let row=serde_json::json!([12,0,"A","",0,"private",null,null,false,"敏感路径访问 · .env"]);
    let out=a.collect(&[row.clone(),row.clone()]);
    assert_eq!(out.len(),1);
    assert!(!out[0].contains("private"));
    assert!(a.collect(&[row]).is_empty());
}
