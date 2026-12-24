mod audit;
mod creations;
mod health;
mod modelguard;
mod event;
use event::{Event,Kind};
mod endpoints;
mod privacy;
mod portable;
mod notice;
mod card;
mod burst;
mod caps;
mod behavior;
mod download;
mod diagnose;
mod isolate;
mod selfcheck;
use guard_core::{dispatch,monitor::{self,Process}};
use serde_json::{json,Value};
use std::{io::{self,BufRead},collections::HashMap,time::{Instant,Duration},sync::mpsc,thread};

fn call(v:Value)->Value{dispatch(v).expect("internal protocol error")}
fn alerts(v:Value){
 for event in v.as_array().into_iter().flatten(){println!("[{:.0}] {}",audit::now(),event.as_str().unwrap_or("?"))}
}
#[derive(Default)]
struct Sampler{
 net_only:bool,
 tcp_available:bool,
 endpoints:endpoints::Snapshot,
 bursts:burst::Bursts,
 trends:HashMap<String,Vec<u64>>,
 watch:behavior::Watch,
 transfers:HashMap<(u32,u64,String,u16,String,u16),(String,u64)>,
 io:HashMap<(u32,u64),(u64,u64)>,
 tcp:HashMap<(u32,u64,String,u16,String,u16),(u64,u64)>
}
impl Sampler{
 // Credit a delayed delta only while its entire measurement interval fits
 // the window. Longer gaps still contribute to the daily total.
 fn minute_sample(&mut self,p:&Process,t:u64,elapsed:f64,bytes:u64)->bool{
  if elapsed>60.0{return false}
  let bucket=if elapsed>12.0{t.saturating_sub(elapsed.ceil() as u64-1)}else{t};
  self.bursts.measure_at(t,bucket,&p.tool,p.pid,p.born,bytes);
  true
 }
 fn collect(&mut self,procs:&[Process],elapsed:f64,enable:bool,limits:&[u64],verbose:bool)->(usize,usize){
  let old=std::mem::take(&mut self.io);
  let previous=std::mem::take(&mut self.tcp);
  let mut volume:HashMap<u32,[u64;2]>=HashMap::new();
  let mut tcp_count=0;
  let mut measured=0;

  let mut failures=std::collections::BTreeMap::<u32,usize>::new();
  let mut batch=Vec::new();
  let mut missing=0;
  let mut read=0u64;let mut write=0u64;
  let sockets=monitor::sockets();
  let valid_tcp=sockets.is_some();
  self.tcp_available=valid_tcp;
  self.endpoints.begin(valid_tcp);
  if sockets.is_none(){eprintln!("TCP 表不可用")}
  for (pid,local,lp,remote,rp) in sockets.unwrap_or_default(){
   let Some(p)=procs.iter().find(|p|p.pid==pid) else{continue};
   tcp_count+=1;
   let slot=self.endpoints.add(&p.tool,pid,&remote,rp);

   let (up,down)=match guard_core::traffic::query(&json!(["traffic",[local,lp],[remote,rp],enable])){
    Ok(v)=>v, Err(code)=>{*failures.entry(code).or_default()+=1;continue}
   };
   let key=(pid,p.born.to_bits(),local,lp,remote,rp);
   if let Some(&(a,b))=previous.get(&key){
    if a<=up && b<=down{
     measured+=1;
     self.endpoints.measured(slot,up-a,down-b);
     if self.transfers.len()<4096{
      let item=self.transfers.entry(key.clone()).or_insert_with(||(p.tool.clone(),0));
      item.1=item.1.saturating_add(down-b);
     }
     let counters=volume.entry(pid).or_default();
     counters[0]+=up-a;counters[1]+=down-b;
    }
   }
   self.tcp.insert(key,(up,down));
  }
  if self.net_only{return (measured,tcp_count)}
  self.transfers.retain(|key,(tool,bytes)|{
   if self.tcp.contains_key(key){return true}
   if valid_tcp{self.watch.ended(tool,&key.4,key.5,*bytes);}
   false
  });
  for (code,n) in failures{
   if self.watch.quiet && !verbose{continue}
   let why=match code{0=>"未启用，请使用管理员模式 --enable-tcp".into(),5=>"权限不足，请用管理员模式运行".into(),50=>"系统不支持此连接统计".into(),_=>std::io::Error::from_raw_os_error(code as i32).to_string()};
   println!("TCP {n} 条不可测 · {why} ({code})");
  }
  let mut rates=HashMap::<String,u64>::new();
  let sample_time=audit::now() as u64;
  if elapsed>60. && !volume.is_empty(){eprintln!("采样间隔超过 60 秒，本轮接收量仅计入当日统计")}
  for p in procs{
   let id=(p.pid,p.born.to_bits());
   let net=volume.get(&p.pid);
   if let Some(n)=net{
    if self.minute_sample(p,sample_time,elapsed,n[1]){
     *rates.entry(p.tool.clone()).or_default()+=n[1];
    }
   }
   let Some(current)=monitor::verified_counters(p.pid,p.born) else{
    missing+=1;self.watch.record(p,0,0,net.map_or(0,|n|n[1]));continue
   };
   self.io.insert(id,current);
   let &(r,w)=old.get(&id).unwrap_or(&current);
   let dr=current.0.saturating_sub(r);
   let dw=current.1.saturating_sub(w);
   read+=dr;write+=dw;

   let _=self.watch.record(p,dr,dw,net.map_or(0,|n|n[1]));
   let mut row=json!([p.pid,p.born,p.tool,dr,dw,net.map(|n|n[0]),net.map(|n|n[1]),false]);
   if !p.direct{row[3]=Value::Null;row[4]=Value::Null;}
   batch.push(row);
   if verbose {println!("{} PID {} {} · R {:.2} W {:.2} MB/s · TCP ↑↓ {} · {}",p.tool,p.pid,
    if p.direct{"主匹配"}else{"子进程"},dr as f64/elapsed/1e6,dw as f64/elapsed/1e6,
    net.map_or_else(||"未知".into(),|n|format!("{:.2}/{:.2} MB/s",n[0] as f64/elapsed/1e6,n[1] as f64/elapsed/1e6)),p.image);}
  }
  self.trends.retain(|k,_|rates.contains_key(k));
  for (name,n) in rates{
   let history=self.trends.entry(name).or_default();
   if history.len()==16{history.remove(0);}
   history.push((n as f64/elapsed) as u64);
  }
  alerts(call(json!(["protect","sample",elapsed,&limits[..4],batch,"notify"])));
  let status=call(json!(["protect","status"]));
  if !self.watch.quiet || verbose {println!("{} · 进程 {} · I/O 缺失 {} · 读/写 {:.2}/{:.2} MB/s · TCP 可测 {}/{} · 暂停 {}",
   status["mode"],procs.len(),missing,read as f64/elapsed/1e6,write as f64/elapsed/1e6,measured,tcp_count,status["paused"]);}
  (measured,tcp_count)
 }
}

fn settings(input:&str)->Result<(u64,u64,usize),String>{
 let v:Value=serde_json::from_str(input.trim_start_matches('﻿')).map_err(|e|format!("提醒设置.json 格式错误 {e}"))?;
 let number=|key:&str,default:u64,max:u64|match v.get(key){
  None=>Ok(default),Some(n)=>n.as_u64().filter(|x|(1..=max).contains(x)).ok_or_else(||format!("{key} 应为 1 到 {max} 的整数"))
 };
 let fields=v.as_object().ok_or("提醒设置应为 JSON 对象")?;
 for key in fields.keys(){
  if !matches!(key.as_str(),"60秒接收MB"|"当日接收MB"|"60秒文件数"){
   return Err(format!("提醒设置.json 未知设置项 {key:?}，请使用 60秒接收MB、当日接收MB 或 60秒文件数"))
  }
 }
 Ok((number("60秒接收MB",200,9999999)?,number("当日接收MB",500,9999999)?,number("60秒文件数",30,4096)? as usize))
}
#[test]fn custom_settings(){
 assert_eq!(settings("{}").unwrap(),(200,500,30));
 assert_eq!(settings(r#"{"60秒接收MB":40,"当日接收MB":800,"60秒文件数":20}"#).unwrap(),(40,800,20));
 assert!(settings(r#"{"60秒文件数":0}"#).is_err());
}
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
fn main()->Outcome<()>{
 run(std::env::args().skip(1),||{
  let path=std::env::current_exe()?.with_file_name("提醒设置.json");
  Ok(if path.try_exists()?{std::fs::read_to_string(path)?}else{"{}".into()})
 })
}
#[test]fn settings_only_for_monitor(){
 for cmd in ["--fetch","--isolate","--managed","--check-isolation","--help"]{
  let _=run([cmd.to_owned()].into_iter(),||panic!("unexpected config read for {cmd}"));
 }
 for cmd in ["--once","--recheck"]{
  assert!(run([cmd.to_owned()].into_iter(),||Ok("{".into())).unwrap_err().to_string().contains("提醒设置"));
 }
}
fn watch_name(name:&str)->Result<String,&'static str>{
 let s=name.trim();
 if s.len()<=4 || s.len()>255 || !s.to_ascii_lowercase().ends_with(".exe") ||
    s.contains(['\\','/',':','*','?','"','<','>','|','·']) || s.chars().any(char::is_control){
    return Err("请提供单个进程名，例如 MyAgent.exe，不含目录或通配符")
 }
 Ok(s.into())
}
#[test]fn watch_validation(){
 assert!(watch_name("Example Tool.exe").is_ok());
 for s in ["*.exe",r"C:\x.exe","file",".exe"]{assert!(watch_name(s).is_err())}
}
fn included(p:&Process,names:&[String])->bool{
 p.direct && p.image.rsplit('\\').next().is_some_and(|leaf|names.iter().any(|name|name.eq_ignore_ascii_case(leaf)))
}
fn selected(names:&[String],only:bool)->io::Result<Vec<Process>>{
 let mut procs=monitor::processes_with(names)?;
 if only{procs.retain(|p|included(p,names))}
 Ok(procs)
}
#[test]fn explicit_scope(){
 let mut p=Process{pid:7,born:1.,direct:true,tool:"A".into(),image:r"D:\Test\Agent.exe".into()};
 let names=vec!["agent.exe".to_string()];
 assert!(included(&p,&names));
 p.direct=false;
 assert!(!included(&p,&names));
 p.direct=true;p.image=r"D:\Test\OtherAgent.exe".into();
 assert!(!included(&p,&names));
 let args=["--watch-exe","A.exe","--only-exe","B.exe"].map(str::to_owned);
 assert!(run(args.into_iter(),||panic!()).is_err());
}
fn run(mut args:impl Iterator<Item=String>,load:impl FnOnce()->Outcome<String>)->Outcome<()>{
 let mut caps=None;
 let mut recheck=false;let mut once=false;let mut enable=false;let mut verbose=false;
 let mut count=0usize;
 let mut sampler=Sampler::default();
 sampler.watch.limit=0;
 let mut extra=Vec::new();
 let mut net_once=false;
 let mut only=false;
 let mut additive=false;
 let mut rules=json!({"allowed":[],"sensitive":[]});
 let mut limits=[100,100,10,20,0];
 while let Some(arg)=args.next(){
  match arg.as_str(){
   "--model-check"=>return modelguard::command(args.collect()),
   "--version"|"-V"=>{println!("AI Guard Core {}",env!("CARGO_PKG_VERSION"));return Ok(())}
   "--fixture-worker"=>return Ok(selfcheck::worker()?),
   "--check-isolation"=>{
    let folder=args.next().ok_or("需要新的测试目录")?;
    let online=match args.next().as_deref(){None=>false,Some("--internet")=>true,_=>return Err("参数无效".into())};
    if args.next().is_some(){return Err("参数过多".into())}
    return selfcheck::run(&folder,online)
   }
   "--fetch"=>return download::fetch(args.collect()).map(drop),
   "--managed"=>{
    let mut rest:Vec<_>=args.collect();
    if rest.len()<5 || rest[3].starts_with("--") || rest[4].starts_with("--"){return Err("--managed HTTPS_URL CACHE_DIR DAILY_MB NEW_DIRECTORY PROGRAM.exe [args...]".into())}
    let input=download::fetch(rest.drain(..3).collect())?;
    let alias=format!("input/{}",input.file_name().unwrap().to_string_lossy());
    for arg in rest.iter_mut().skip(2){if arg=="{input}"{*arg=alias.clone();}}
    rest.insert(1,"--input".into());
    rest.insert(2,input.to_string_lossy().into_owned());
    isolate::validate_input(&rest,&rules)?;
    std::process::exit(isolate::run(rest)?)
   }
   "--isolate"=>{let rest:Vec<_>=args.collect();isolate::validate_input(&rest,&rules)?;std::process::exit(isolate::run(rest)?)}
   "--recheck"=>{once=true;enable=true;recheck=true;},
   "--diagnose6"=>std::process::exit(diagnose::ipv6()),
   "--verify-codex-child"=>std::process::exit(diagnose::verify_child(args.next().ok_or("PID")?.parse()?)),
   "--preview-burst"=>{if !notice::popup(&Event::new("示例工具",Kind::Writes{pid:1234,paths:35,received:Some(1)}),4){return Err("通知不可见".into())}return Ok(())}
   "--preview"=>{if !notice::chart(&Event::new("示例工具",Kind::Minute{bytes:238_000_000,limit:200}),4,&[4,4,6,4,12,3,9,7,15,4,6,3,13,10,18]){return Err("通知不可见".into())}return Ok(())}
   "--test-alerts"=>std::process::exit(diagnose::alerts()),
   "--diagnose"=>std::process::exit(diagnose::run()),
   "--check-project"=>{
    let folder=args.next().ok_or("需要一个已有的本地目录")?;
    if args.next().is_some(){return Err("参数过多".into())}
    return health::probe(&folder).map_err(Into::into)
   }
   "--caps"=>caps=Some((args.next().ok_or("CPU")?.parse::<u32>()?,args.next().ok_or("MiB")?.parse::<usize>()?)),
   "--burst-files"=>{count=args.next().ok_or("N")?.parse()?;if !(1..=4096).contains(&count){return Err("文件数应为 1 至 4096".into())}}
   "--system-downloads"=>match portable::downloads().and_then(|path|sampler.bursts.watch(path)){
    Ok(())=>println!("已监测当前用户的下载目录"),
    Err(e)=>eprintln!("下载目录不可用，其他监测继续运行 · {e}")
   },
   "--watch-downloads"=>sampler.bursts.watch(args.next().ok_or("目录")?.into())?,
   "--daily-mb"=>{let n=args.next().ok_or("MB")?.parse::<u64>()?;if !(1..=9999999).contains(&n){return Err("预算无效".into())} sampler.watch.limit=n;}
   "--watch-log"=>sampler.watch.log(args.next().ok_or("日志路径")?.into())?,
   "--quiet"=>sampler.watch.quiet=true,
   "--watch-exe"|"--only-exe"=>{
    only|=arg=="--only-exe";
    additive|=arg=="--watch-exe";
    if only&&additive{return Err("--watch-exe 与 --only-exe 不能同时使用".into())}
    let name=watch_name(&args.next().ok_or("缺少进程名")?)?;
    if !extra.iter().any(|s:&String|s.eq_ignore_ascii_case(&name)){extra.push(name)}
   }
   "--net"=>{net_once=true;once=true;}
   "--once"=>{once=true;verbose=true},
   "--verbose"=>verbose=true,
   "--enable-tcp"=>enable=true,
   "--rules"=>{let file=args.next().ok_or("missing rules.json")?;
    let text=std::fs::read_to_string(file)?;
    rules=serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    if !audit::validate(&rules){return Err("目录规则无效".into())}
   }
   "--limits"=>for x in &mut limits{*x=args.next().ok_or("read write send receive minute")?.parse::<u64>()?;
      if *x==0 || *x>9999999{return Err("阈值超出范围".into())}},
   "--help"|"-h"=>{println!("{}",include_str!("help.txt"));return Ok(())}
   _=>return Err(format!("未知参数 {arg}").into())
  }
 }
 if net_once{
  if recheck{return Err("--net 与 --recheck 不能同时使用".into())}
  sampler.net_only=true;
  let first=Instant::now();
  sampler.collect(&selected(&extra,only)?,0.001,enable,&limits,false);
  thread::sleep(Duration::from_secs(3));
  sampler.collect(&selected(&extra,only)?,first.elapsed().as_secs_f64(),enable,&limits,false);
  sampler.endpoints.print();
  return Ok(())
 }
 // Zero is not a valid CLI threshold and denotes an omitted override.
 let (minute,daily,files)=settings(&load()?)?;
 if limits[4]==0{limits[4]=minute}
 if sampler.watch.limit==0{sampler.watch.limit=daily}
 if count==0{count=files}
 if let Some((cpu,mem))=caps{caps::apply(cpu,mem)?}
 let state=if once{None}else{std::env::var_os("LOCALAPPDATA").map(|p|std::path::PathBuf::from(p).join("AI-Guard-received.json"))};
 if let Some(ref path)=state{if let Err(e)=sampler.watch.restore(path){eprintln!("日统计读取失败 {e}")}}
 let mut saved=Instant::now();
 let since=audit::now();
 println!("AI Guard Core {} · 观察模式 · 首次采样建立基线 · 进程 I/O 包含管道及网络",env!("CARGO_PKG_VERSION"));
 println!("读/写/发送/接收 MB/s 与 60 秒接收 MB 限额 {limits:?} · TCP 无计数不代表零");
 println!("当日接收超过 {} MB 提醒 · 仅统计已监测流量",sampler.watch.limit);
 if only{println!("仅监测指定名称的直接进程，不含其他子程序 · {}",extra.join("、"))}
 let mut privacy_alerts=privacy::Alerts::default();
 let audit_enabled=rules["sensitive_presets"]!=false || enable || rules["tools"].as_object().is_some_and(|m|!m.is_empty()) ||
  ["allowed","sensitive"].iter().any(|k|!rules[*k].as_array().unwrap().is_empty());
 if audit_enabled && rules["allowed"]==json!([]) && rules["tools"].as_object().is_none_or(|m|m.is_empty()){
  println!("未设置允许目录 · 不判定范围外访问")
 }
 if !audit_enabled{println!("文件审计未配置 · 使用 --rules 指定目录规则")}
 println!("流量与文件活动仅提醒 · 每进程 60 秒内 {count} 个不同新建或写入路径 · ask / auto 仅用于目录防护");
 if !once{println!("health 监测体检 · net 连接明细 · usage 日预算 · list 列出进程 · ask PID 询问 · auto PID 自动暂停 15 秒 · approve 确认 · resume 恢复 · reset 解除 · status 状态 · quit 退出")}
 let (tx,rx)=mpsc::sync_channel(16);
 thread::spawn(move||for s in io::stdin().lock().lines().map_while(Result::ok){if tx.send(s).is_err(){break}});
 let desktop=notice::worker();
 if !once {println!("model 查看纯净度报告 · model on / off 订阅或停止新报告 · model codex / claude 离线分析")}
 let mut models:Option<modelguard::Worker>=None;
 let mut last=Instant::now();
 let mut creation=if recheck{None}else{match creations::Monitor::start(){
  Ok(m)=>{println!("新建文件归属 · 已启用 Windows ETW");Some(m)}
  Err(e)=>{eprintln!("新建文件归属不可用 · {e} · 请使用管理员入口，目录快照无法确认进程");None}
 }};
 let mut last_event=0;
 let mut health=health::Health::default();
 let mut first=true;
 'outer:loop{
  let tick=Instant::now();
  let elapsed=tick.duration_since(last).as_secs_f64().max(0.001);last=tick;
  let mut procs=selected(&extra,only)?;
  sampler.watch.begin(&mut procs);
  if let Some(m)=&creation{m.select(&procs)}
  let (measured,total)=sampler.collect(&procs,elapsed,enable,&limits,verbose||(first&&!sampler.watch.quiet));
  sampler.watch.resources(elapsed);
  let mut notices=Vec::new();
  if audit_enabled {
   match audit::poll_status(&mut last_event,&procs,&rules,since){
    Ok((mut hits,info))=>{
     health.success(&rules,&info);
     notices.extend(privacy_alerts.collect(&hits));
     for hit in &hits{sampler.bursts.audit(audit::now() as u64,hit)}
     hits.retain(|h|matches!(h[3].as_str(),Some("范围外"|"敏感目录")));
     alerts(call(json!(["protect","files",hits])));
    }
    Err(e)=>health.failure(&e),
   }
  }
  if let Some(m)=&mut creation{
   if let Err(e)=m.drain(&procs,&mut sampler.bursts,verbose){
    eprintln!("新建文件归属已停止 · {e}");creation=None;
   }
  }
  health.update(&rules,&procs,sampler.tcp_available,measured,total,first,elapsed);
  if first || once || health.changed() {health.print(false);}
  notices.extend(sampler.bursts.poll(audit::now() as u64,count,limits[4]));
  if saved.elapsed().as_secs()>=60 || !sampler.watch.daily.is_empty(){
   if let Some(ref path)=state{if let Err(e)=sampler.watch.save(path){eprintln!("日统计保存失败 {e}")}}
   saved=Instant::now();
  }
  notices.extend(sampler.watch.notices());
  if let Some(m)=&models{notices.extend(m.notices.try_iter())}
  for msg in notices{
   println!("\x07[提醒] {msg}");
   let trend=if msg.traffic(){sampler.trends.get(&msg.source).cloned().unwrap_or_default()}else{vec![]};
   if !once{desktop.send((trend,msg))}
  }
  if recheck && !first{
   let mut id=0;
   let ok=audit::poll(&mut id,&[],&json!({}),since).is_ok();
   let flags=(if ok{0}else{1}) | (if id>0{2}else{0});
   std::process::exit(((flags<<28)|(total.min(16383)<<14)|measured.min(16383)) as i32);
  }
  if once && !first{break}
  first=false;
  loop{
   let Some(wait)=Duration::from_secs(sampler.watch.interval).checked_sub(tick.elapsed()) else{break};
   let line=match rx.recv_timeout(wait){
    Ok(line)=>line,Err(mpsc::RecvTimeoutError::Disconnected)=>{thread::sleep(wait);break},Err(_)=>break
   };
   let fields:Vec<_>=line.split_whitespace().collect();
   match fields.as_slice(){
    ["net"]=>sampler.endpoints.print(),
    ["model",..] if !once=>{
     let source=line.trim_start()["model".len()..].trim().trim_matches('"');
     if models.get_or_insert_with(modelguard::Worker::start).commands.try_send(source.into()).is_err(){
      eprintln!("模型检测忙，请稍后重试")
     }
    }
    ["health"]=>{health.print(true);println!("新建文件归属 · {}",if creation.is_some(){"ETW 运行中"}else{"不可用"})},
    ["usage"]=>sampler.watch.report(),
    ["quit"]=>break 'outer,
    ["list"]=>for p in &procs{if p.direct{println!("{} PID {} {}",p.tool,p.pid,p.image)}},
    [cmd @ ("approve"|"resume"|"reset"|"status")]=>println!("{}",call(json!(["protect",cmd]))),
    [mode @ ("auto"|"ask"),id] if !once=>{
     if let Some(p)=procs.iter().find(|p|p.direct&&Some(p.pid)==id.parse().ok()){
      println!("{} {} · {}",p.tool,p.image,call(json!(["protect","arm",[p.pid,p.born,p.tool,p.image],mode])));
     }else{println!("未找到直接匹配的 AI 进程")}
    }
    _=>println!("未知命令")
   }
  }
 }
 if let Some(ref path)=state{sampler.watch.save(path)?}
 call(json!(["protect","reset"]));
 Ok(())
}

#[test]fn delayed_tcp_sample(){
 let p=Process{pid:9,born:1.,tool:"Test".into(),image:"Test.exe".into(),direct:true};
 for span in [12.,12.1,15.,30.,59.9,60.,60.01,120.]{
  let mut s=Sampler::default();
  let eligible=s.minute_sample(&p,120,span,200_000_001);
  assert_eq!(eligible,span<=60.);
  assert_eq!(s.bursts.poll(120,30,200).len(),usize::from(eligible));
 }
 let mut s=Sampler::default();
 s.minute_sample(&p,120,30.,200_000_000);
 assert!(s.bursts.poll(120,30,200).is_empty());
 s.minute_sample(&p,151,3.,1);
 assert!(s.bursts.poll(151,30,200).is_empty());
}

#[cfg(test)] mod deep_samples {
 use super::*;
 fn p()->Process{Process{tool:"Case16".into(),pid:11,born:1.,image:String::new(),direct:true}}
 #[test]fn poll_at_60s_end(){
  let mut s=Sampler::default();
  assert!(s.minute_sample(&p(),120,60.,200_000_001));
  assert_eq!(s.bursts.poll(120,30,200).len(),1);
 }
 #[test]fn next_clock_tick_does_not_erase_threshold(){
  let mut s=Sampler::default();
  assert!(s.minute_sample(&p(),120,60.,200_000_001));
  assert_eq!(s.bursts.poll(121,30,200).len(),1,"threshold was exceeded at sample time, audit processing crossed second");
 }
 #[test]fn two_pids_one_tool(){
  let mut s=Sampler::default();let a=p();let mut b=p();b.pid=12;
  for (t,n) in [(100,100_000_000),(115,100_000_000),(118,1)]{
    s.minute_sample(if t==115{&b}else{&a},t,if t==115{15.}else{3.},n);
    assert_eq!(s.bursts.poll(t,30,200).len(),usize::from(t==118));
  }
 }
 #[test]fn user_limits_typo(){
  assert!(settings(r#"{"60秒接收Mb":1,"当日接收MB":20,"60秒文件数":5}"#).is_err(),"typo silently accepted");
 }
 #[test]fn user_limits_bounds(){
  for key in ["60秒接收MB","当日接收MB","60秒文件数"]{
   for invalid in ["0","-1","null","123.1","false","10000000"]{
    assert!(settings(&format!(r#"{{"{key}":{invalid}}}"#)).is_err())
   }
  }
 }
}
