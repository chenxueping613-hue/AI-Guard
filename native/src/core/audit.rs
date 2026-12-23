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
fn allowed_for<'a>(rules:&'a Value,tool:&str)->&'a Value{
 let local=&rules["tools"][tool]["allowed"];
 if local.as_array().is_some_and(|a|!a.is_empty()){local}else{&rules["allowed"]}
}
pub fn roots(rules:&Value,tool:&str)->Vec<String>{
 allowed_for(rules,tool).as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}
// Compare complete Windows components without opening a path from an event.
pub fn in_root(path:&str,root:&str)->bool{
 use std::path::{Path,PathBuf,Component};
 fn clean(raw:&str)->Option<PathBuf>{
  let mut s=norm(raw);
  if raw.starts_with(r"\\?\"){
   if let Some(unc)=s.strip_prefix(r"unc\"){s=format!(r"\\{unc}")}
  }
  let p=Path::new(&s);
  if !p.is_absolute(){return None}
  let mut out=PathBuf::new();
  for part in p.components(){
   match part{
    Component::ParentDir=>{if !out.pop(){return None}},
    _=>out.push(part.as_os_str())
   }
  }
  Some(out)
 }
 matches!((clean(path),clean(root)),(Some(p),Some(r)) if p.starts_with(&r))
}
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
// Bound one monitoring tick without skipping the older part of a burst.
const POLL_LIMIT:usize=1024;
const FORWARD_CHANNEL:u32=0x101; // EvtQueryChannelPath | EvtQueryForwardDirection
fn query_after(last:u64)->String{
 format!("*[System[(EventID=4663 or (EventID=4656 and band(Keywords,4503599627370496))) and EventRecordID>{last} and TimeCreated[timediff(@SystemTime)<=20000]]]")
}
#[derive(Default)]
pub struct PollStatus{
 pub scanned:usize,
 pub saturated:bool,
 // Attributed 4663 events for this poll only, including ordinary in-scope reads.
 pub observed:Vec<(String,String,bool,bool)>,
}
// Commit only after a complete successful page. The extra lookahead record
// is deliberately NOT committed; the next query starts strictly after last.
fn page(last:&mut u64,mut next:impl FnMut()->io::Result<Option<String>>,
        mut visit:impl FnMut(u64,&str,&mut PollStatus))->io::Result<PollStatus>{
 let mut status=PollStatus::default();
 let mut cursor=*last;
 while let Some(xml)=next()?{
  let id=xml.split_once("<EventRecordID>").and_then(|(_,r)|r.split('<').next()?.trim().parse::<u64>().ok())
   .ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"缺少审核记录号"))?;
  if id<=cursor{return Err(io::Error::new(io::ErrorKind::InvalidData,"审核记录号未递增"))}
  if status.scanned==POLL_LIMIT{status.saturated=true;break}
  status.scanned+=1;
  visit(id,&xml,&mut status);
  cursor=id;
 }
 *last=cursor;
 Ok(status)
}
#[cfg(test)]
fn parse(xml:&str,procs:&[Process],rules:&Value,since:f64)->Option<Value>{
 parse_observed(xml,procs,rules,since,&mut PollStatus::default())
}
fn parse_observed(xml:&str,procs:&[Process],rules:&Value,since:f64,status:&mut PollStatus)->Option<Value>{
 let field=|key:&str|->Option<String>{
  let rest=xml.split_once(&format!("Name='{key}'>")).or_else(||xml.split_once(&format!("Name=\"{key}\">")))?.1;
  Some(rest.split_once("</Data>")?.0.replace("&lt;","<").replace("&gt;",">").replace("&quot;","\"").replace("&apos;","'").replace("&amp;","&"))
 };
 let num=|v:&str|v.strip_prefix("0x").map_or_else(||v.parse::<u32>().ok(),|s|u32::from_str_radix(s,16).ok());
 if field("ObjectType")?!="File"{return None}
 let mask_text=field("AccessMask")?;
 let mask=num(&mask_text)?;
 if mask & 0x10007==0{return None}
 let pid=num(&field("ProcessId")?)?;
 let p=procs.iter().find(|p|p.pid==pid)?;
 let when=stamp(xml)?;
 if when<since.max(p.born) || norm(&field("ProcessName")?)!=norm(&p.image){return None}
 let scope=&rules["tools"][&p.tool];
 let allowed=paths(allowed_for(rules,&p.tool));
 let mut sensitive=paths(&rules["sensitive"]);sensitive.extend(paths(&scope["sensitive"]));
 let path=field("ObjectName")?;
 if !std::path::Path::new(&path).is_absolute() || path.starts_with(r"\Device\"){return None}
 let normalized=norm(&path);
 let label=guard_core::classify(&normalized,&allowed,&sensitive);
 let denied=match event_id(xml)?{4656=>true,4663=>false,_=>return None};
 let read=!denied && mask & 1 != 0;
 let write=!denied && mask & 6 != 0;
 if !denied{status.observed.push((p.tool.clone(),path.clone(),read,write))}
 let preset=if rules["sensitive_presets"]!=false{
  super::privacy::preset(&normalized,&p.tool,read)
 }else{None};
 let label=if preset.is_some(){"敏感目录"}else{label};
 if !write && !matches!(label,"范围外"|"敏感目录"){return None}
 Some(json!([pid,p.born,p.tool,label,now()-when,path,if denied{"拒绝 4656"}else{"访问 4663"},mask_text,write,preset]))
}
pub fn poll(last:&mut u64,procs:&[Process],rules:&Value,since:f64)->io::Result<Vec<Value>>{
 poll_status(last,procs,rules,since).map(|(hits,_)|hits)
}
pub fn poll_status(last:&mut u64,procs:&[Process],rules:&Value,since:f64)->io::Result<(Vec<Value>,PollStatus)>{
 let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
 let query=wide(&query_after(*last));
 let mut hits=Vec::new();
 let status=unsafe{
  let h=EvtQuery(0,wide("Security").as_ptr(),query.as_ptr(),FORWARD_CHANNEL);
  if h==0{return Err(io::Error::last_os_error())}
  let q=Owned(h);
  let mut buf=vec![0u16;32768];
  page(last,||{
   let (mut raw,mut count,mut used)=(0,0,0);
   if EvtNext(q.0,1,&mut raw,100,0,&mut count)==0{
    let err=io::Error::last_os_error();
    if err.raw_os_error()==Some(259){return Ok(None)}
    return Err(err)
   }
   let event=Owned(raw);
   if EvtRender(0,event.0,1,(buf.len()*2) as u32,buf.as_mut_ptr(),&mut used,&mut count)==0{return Err(io::Error::last_os_error())}
   Ok(Some(String::from_utf16_lossy(&buf[..used as usize/2])))
  },|id,xml,status|{
   if let Some(item)=parse_observed(xml,procs,rules,since,status){
    if matches!(item[3].as_str(),Some("范围外"|"敏感目录")){println!("AUDIT id={id} pid={} tool={} result={} scope={} mask={} path={}",item[0],item[2],item[6],item[3],item[7],if item[9].is_object(){&item[9]["target"]}else{&item[5]});}
    if item[6]=="访问 4663"{hits.push(item)}
   }
  })?
 };
 Ok((hits,status))
}
#[test]fn forward_pages_do_not_skip_bursts(){
 assert_eq!(FORWARD_CHANNEL,0x101);
 for total in [300,POLL_LIMIT,POLL_LIMIT*2+47]{
  let mut last=0;let mut ids=Vec::new();
  loop{
   assert!(query_after(last).contains(&format!("EventRecordID>{last} ")));
   let mut records=(1..=total).map(|n|n as u64*3).filter({let prev=last;move |n|*n>prev});
   let info=page(&mut last,||Ok(records.next().map(|n|format!("<EventRecordID>{n}</EventRecordID>"))),
     |id,_,_|ids.push(id)).unwrap();
   assert!(info.scanned<=POLL_LIMIT);
   assert_eq!(info.saturated,ids.len()<total);
   if !info.saturated{break}
  }
  assert_eq!(ids,(1..=total).map(|n|n as u64*3).collect::<Vec<_>>());
 }
}
#[test]fn failed_scan_does_not_commit(){
 for bad in [Err(io::Error::other("read failed")),Ok(Some("bad xml".into())),Ok(Some("<EventRecordID>8</EventRecordID>".into()))]{
  let mut last=7;
  let mut rows=[Ok(Some("<EventRecordID>9</EventRecordID>".to_owned())),bad].into_iter();
  assert!(page(&mut last,||rows.next().unwrap(),|_,_,_|{}).is_err());
  assert_eq!(last,7);
 }
}
#[test]fn effective_directories(){
 let rules=json!({"allowed":["D:/Global"],"sensitive":[],"tools":{
  "Test":{"allowed":["D:/Project/"],"sensitive":[]},"Empty":{"allowed":[],"sensitive":[]}
 }});
 assert_eq!(roots(&rules,"Test"),vec!["D:/Project/"]);
 assert_eq!(roots(&rules,"Empty"),vec!["D:/Global"]);
 assert_eq!(roots(&rules,"Other"),vec!["D:/Global"]);
 assert!(roots(&json!({}),"Test").is_empty());
 assert!(in_root(r"D:\Project","d:/PROJECT/"));
 assert!(in_root(r"\\?\D:\Project\test.txt","d:/project"));
 assert!(in_root(r"\\?\UNC\server\share\one\file",r"\\SERVER\SHARE\one"));
 assert!(in_root(r"D:\Project\file","d:/"));
 assert!(!in_root(r"D:\Project2\file","d:/Project"));
 assert!(!in_root(r"D:\Project\..\another","d:/Project"));
 assert!(!in_root(r"D:\Project",""));
}
#[test]fn successful_reads_are_observed_without_changing_alerts(){
 let procs=[Process{pid:8,born:1.,tool:"Test".into(),image:r"D:\test.exe".into(),direct:true}];
 let xml=r"<EventID>4663</EventID><TimeCreated SystemTime='2026-12-18T10:20:00.000Z'/><Data Name='ObjectType'>File</Data><Data Name='ProcessId'>8</Data><Data Name='ProcessName'>D:\test.exe</Data><Data Name='AccessMask'>0x1</Data><Data Name='ObjectName'>D:\Work\File.txt</Data>";
 let rules=json!({"allowed":["D:/Other"],"tools":{"Test":{"allowed":["D:/Work"]}}});
 let mut s=PollStatus::default();
 for ignored in [xml.replace("4663","4656"),xml.replace("test.exe","other.exe"),xml.replace("Id'>8","Id'>9")]{
  assert!(parse_observed(&ignored,&procs,&rules,0.,&mut s).is_none());
 }
 let denied=parse_observed(&xml.replace("4663","4656"),&procs,&json!({"sensitive":["D:/Work"]}),0.,&mut s).unwrap();
 assert_eq!(denied[6],"拒绝 4656");
 assert!(s.observed.is_empty());
 assert!(parse_observed(xml,&procs,&rules,0.,&mut s).is_none());
 assert_eq!(s.observed,vec![("Test".to_owned(),r"D:\Work\File.txt".to_owned(),true,false)]);
 for (mask,read) in [("0x2",false),("0x5",true)]{
  let hit=parse_observed(&xml.replace("0x1",mask),&procs,&rules,0.,&mut s).unwrap();
  assert_eq!(hit[8],true);
  let row=s.observed.last().unwrap();
  assert_eq!((row.2,row.3),(read,true));
 }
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
 assert_eq!(parse(&env,&procs,&rules,0.).unwrap()[9],json!({"target":".env","cross":false}));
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
 assert_eq!(msgs.len(),1);
 assert_eq!(msgs[0].to_string(),"Claude · 跨工具读取 · Codex .codex/auth.json · PID 8");
 let denied=parse(&xml.replace("4663","4656"),&procs,&rules,0.).unwrap();
 assert_eq!(denied[6],"拒绝 4656");
 assert_eq!(denied[9]["cross"],false);
 assert!(parse(&xml,&procs,&rules,now()+1.).is_none());
}
