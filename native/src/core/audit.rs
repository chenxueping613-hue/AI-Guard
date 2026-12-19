use std::{io,time::{SystemTime,UNIX_EPOCH}};
use serde_json::{Value,json};
use guard_core::monitor::Process;
#[link(name="wevtapi",kind="raw-dylib")]
extern "system" {
 fn EvtQuery(session:usize,path:*const u16,q:*const u16,flags:u32)->usize;
 fn EvtNext(q:usize,n:u32,items:*mut usize,timeout:u32,flags:u32,count:*mut u32)->i32;
 fn EvtRender(ctx:usize,h:usize,flags:u32,size:u32,buf:*mut u16,used:*mut u32,n:*mut u32)->i32;
 fn EvtClose(h:usize)->i32;
}
extern "system"{fn SystemTimeToFileTime(time:*const u16,out:*mut u64)->i32;}
struct Owned(usize);
impl Drop for Owned{fn drop(&mut self){unsafe{EvtClose(self.0);}}}
pub fn now()->f64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()}
fn stamp(xml:&str)->Option<f64>{
 let v=xml.split_once("SystemTime=")?.1.get(1..20)?;
 let parts:Vec<u16>=v.split(['-', 'T',':']).map(str::parse).collect::<Result<_,_>>().ok()?;
 let [y,m,d,h,i,s]=parts[..] else{return None};
 let mut ticks=0;
 if unsafe{SystemTimeToFileTime([y,m,0,d,h,i,s,0].as_ptr(),&mut ticks)}==0{return None}
 let fraction=xml.split_once("SystemTime=")?.1.get(20..)?.strip_prefix('.').and_then(|s|s.split_once('Z')).and_then(|(s,_)|format!("0.{s}").parse::<f64>().ok()).unwrap_or(0.0);
 Some(ticks as f64/1e7-11644473600.+fraction)
}
fn norm(path:&str)->String{path.trim_start_matches(r"\\?\").replace('/',r"\").to_lowercase()}
fn paths(v:&Value)->Vec<Value>{v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|s|json!(norm(s))).collect()}
pub fn validate(v:&Value)->bool{
 let valid=|g:&Value|["allowed","sensitive"].iter().all(|k|g[*k].as_array().is_some_and(|a|a.iter().all(|s|s.as_str().is_some_and(|p|std::path::Path::new(p).is_absolute()))));
 v.get("sensitive_presets").is_none_or(Value::is_boolean) && valid(v) && (v.get("tools").is_none() || v["tools"].as_object().is_some_and(|m|m.values().all(valid)))
}
fn event_id(xml:&str)->Option<u32>{
 let (_,tail)=xml.split_once("<EventID")?;
 if !tail.starts_with('>') && !tail.starts_with(char::is_whitespace){return None}
 let (_,body)=tail.split_once('>')?;
 body.split_once("</EventID>")?.0.trim().parse().ok()
}
fn parse(xml:&str,procs:&[Process],rules:&Value,since:f64)->Option<Value>{
 let field=|key:&str|->Option<String>{
  let rest=xml.split_once(&format!("Name='{key}'>")).or_else(||xml.split_once(&format!("Name=\"{key}\">")))?.1;
  Some(rest.split_once("</Data>")?.0.replace("&lt;","<").replace("&gt;",">").replace("&quot;","\"").replace("&apos;","'").replace("&amp;","&"))
 };
 let num=|v:String|v.strip_prefix("0x").map_or_else(||v.parse::<u32>().ok(),|s|u32::from_str_radix(s,16).ok());
 if field("ObjectType")?!="File" || num(field("AccessMask")?)? & 0x10007==0{return None}
 let pid=num(field("ProcessId")?)?;
 let p=procs.iter().find(|p|p.pid==pid)?;
 let when=stamp(xml)?;
 if when<since.max(p.born) || norm(&field("ProcessName")?)!=norm(&p.image){return None}
 let scope=&rules["tools"][&p.tool];
 let mut allowed=paths(&scope["allowed"]);
 if allowed.is_empty(){allowed=paths(&rules["allowed"])}
 let mut sensitive=paths(&rules["sensitive"]);sensitive.extend(paths(&scope["sensitive"]));
 let path=field("ObjectName")?;
 if !std::path::Path::new(&path).is_absolute() || path.starts_with(r"\Device\"){return None}
 let normalized=norm(&path);
 let label=guard_core::classify(&normalized,&allowed,&sensitive);
 let denied=match event_id(xml)?{4656=>true,4663=>false,_=>return None};
 let mask=num(field("AccessMask")?)?;
 let write=!denied && mask & 6 != 0;
 let preset=if rules["sensitive_presets"]!=false{
  super::privacy::preset(&normalized,&p.tool,!denied && mask&1!=0)
 }else{None};
 let label=if preset.is_some(){"敏感目录"}else{label};
 if !write && !matches!(label,"范围外"|"敏感目录"){return None}
 Some(json!([pid,p.born,p.tool,label,now()-when,path,if denied{"拒绝 4656"}else{"访问 4663"},field("AccessMask")?,write,preset]))
}
pub fn poll(last:&mut u64,procs:&[Process],rules:&Value,since:f64)->io::Result<Vec<Value>>{
 let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
 let query=wide("*[System[(EventID=4663 or (EventID=4656 and band(Keywords,4503599627370496))) and TimeCreated[timediff(@SystemTime)<=20000]]]");
 let mut hits=Vec::new();
 unsafe{
  let h=EvtQuery(0,wide("Security").as_ptr(),query.as_ptr(),0x201);
  if h==0{return Err(io::Error::last_os_error())}
  let q=Owned(h);
  let mut buf=vec![0u16;32768];
  let prev=*last;
  let mut newest=prev;
  for _ in 0..256 {
   let (mut raw,mut count,mut used)=(0,0,0);
   if EvtNext(q.0,1,&mut raw,100,0,&mut count)==0{
    let err=io::Error::last_os_error();
    if err.raw_os_error()==Some(259){break}
    return Err(err)
   }
   let event=Owned(raw);
   if EvtRender(0,event.0,1,(buf.len()*2) as u32,buf.as_mut_ptr(),&mut used,&mut count)==0{return Err(io::Error::last_os_error())}
   let xml=String::from_utf16_lossy(&buf[..used as usize/2]);
   let Some(id)=xml.split_once("<EventRecordID>").and_then(|(_,r)|r.split('<').next()?.parse::<u64>().ok()) else{continue};
   if id<=prev{break}
   newest=newest.max(id);
   if let Some(item)=parse(&xml,procs,rules,since){
    if matches!(item[3].as_str(),Some("范围外"|"敏感目录")){println!("AUDIT id={id} pid={} tool={} result={} scope={} mask={} path={}",item[0],item[2],item[6],item[3],item[7],if item[9].is_string(){&item[9]}else{&item[5]});}
    if item[6]=="访问 4663"{hits.push(item)}
   }
  }
  *last=newest;
 }
 Ok(hits)
}
#[test]fn audit_scope(){
 let p=Process{pid:8,born:1.,tool:"Fixture".into(),image:r"D:\fixture.exe".into(),direct:true};
 let xml=r"<EventID>4663</EventID><TimeCreated SystemTime='2026-12-18T10:20:00.000Z'/><Data Name='ObjectType'>File</Data><Data Name='ProcessId'>0x8</Data><Data Name='ProcessName'>D:\fixture.exe</Data><Data Name='AccessMask'>0x1</Data><Data Name='ObjectName'>D:\Private\a</Data>";
 let rules=json!({"allowed":["D:/"],"sensitive":["D:/private"]});
 assert!(validate(&rules));
 let procs=[p];
 assert_eq!(parse(xml,&procs,&rules,0.).unwrap()[3],"敏感目录");
 let denied=parse(&xml.replace("<EventID>4663","<EventID Qualifiers='0'> 4656 ").replace("0x1","0x2"),&procs,&rules,0.).unwrap();
 assert_eq!(parse(&xml.replace("0x1","0x2"),&procs,&json!({"allowed":["D:/"]}),0.).unwrap()[8],true);
 assert!(parse(&xml.replace("4663","9999"),&procs,&rules,0.).is_none());
 assert_eq!(event_id("<EventID Qualifiers='0'>4663</EventID>"),Some(4663));
 let env=xml.replace(r"D:\Private\a",r"D:\project\.env");
 assert_eq!(parse(&env,&procs,&rules,0.).unwrap()[9],"敏感路径访问 · .env");
 assert!(parse(&env,&procs,&json!({"allowed":["D:/"],"sensitive_presets":false}),0.).is_none());
 assert_eq!(denied[8],false);
 assert_eq!(denied[6],"拒绝 4656");
 assert_eq!(denied[5],r"D:\Private\a");
}

#[test]
fn cross_tool_event(){
 let home=std::env::var("USERPROFILE").unwrap();
 let xml=format!(r"<EventID Qualifiers='0'>4663</EventID><TimeCreated SystemTime='2026-12-18T10:20:00.000Z'/><Data Name='ObjectType'>File</Data><Data Name='ProcessId'>8</Data><Data Name='ProcessName'>D:\demo.exe</Data><Data Name='AccessMask'>0x1</Data><Data Name='ObjectName'>{home}\.codex\auth.json</Data>");
 let procs=[Process{pid:8,born:1.,tool:"Claude".into(),image:r"D:\demo.exe".into(),direct:true}];
 let rules=json!({"allowed":[],"sensitive":[]});
 let hit=parse(&xml,&procs,&rules,0.).unwrap();
 let msgs=super::privacy::Alerts::default().collect(&[hit]);
 assert_eq!(msgs,vec!["Claude · 跨工具读取 · Codex .codex/auth.json · PID 8"]);
 let denied=parse(&xml.replace("4663","4656"),&procs,&rules,0.).unwrap();
 assert_eq!(denied[6],"拒绝 4656");
 assert!(!denied[9].as_str().unwrap().contains("跨工具读取"));
 assert!(parse(&xml,&procs,&rules,now()+1.).is_none());
}
