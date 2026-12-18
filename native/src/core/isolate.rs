//! Launch a worker in a fresh AppContainer. Never grant rights on an existing tree.
use std::{ffi::c_void,fs,io,os::windows::io::AsRawHandle,path::Path,process::Command,ptr::null_mut};
type H=*mut c_void;
#[repr(C)]
struct Capability{sid:H,attributes:u32}
#[repr(C)]
struct Caps{sid:H,list:H,count:u32,reserved:u32}
#[repr(C)]
#[derive(Default)]
struct Startup{
 size:u32,reserved:H,desktop:H,title:H,coords:[u32;7],flags:u32,show:u16,bytes:u16,
 extra:H,input:H,output:H,error:H,attrs:H
}
#[repr(C)]
#[derive(Default)]
struct Info{process:H,thread:H,pid:u32,tid:u32}
#[link(name="userenv",kind="raw-dylib")]
extern "system"{fn CreateAppContainerProfile(name:*const u16,display:*const u16,description:*const u16,caps:H,n:u32,sid:*mut H)->i32;
 fn DeleteAppContainerProfile(name:*const u16)->i32;}
#[link(name="advapi32")]
extern "system"{
 fn ConvertSidToStringSidW(sid:H,text:*mut *mut u16)->i32;
 fn CreateWellKnownSid(kind:u32,domain:H,sid:H,len:*mut u32)->i32;
 fn FreeSid(sid:H)->H;
}
#[link(name="kernel32")]
extern "system"{
 fn LocalFree(h:H)->H;
 fn SetHandleInformation(h:H,mask:u32,value:u32)->i32;
 fn InitializeProcThreadAttributeList(list:H,count:u32,flags:u32,size:*mut usize)->i32;
 fn UpdateProcThreadAttribute(list:H,flags:u32,attr:usize,value:H,bytes:usize,prev:H,len:H)->i32;
 fn DeleteProcThreadAttributeList(list:H);
 fn CreateProcessW(exe:*const u16,line:*mut u16,p:H,t:H,inherit:i32,flags:u32,env:H,cwd:*const u16,s:*mut Startup,info:*mut Info)->i32;
 fn WaitForSingleObject(h:H,ms:u32)->u32;
 fn GetExitCodeProcess(h:H,code:*mut u32)->i32;
 fn CloseHandle(h:H)->i32;
 fn GetSystemDirectoryW(buf:*mut u16,len:u32)->u32;
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn quote(s:&str)->String{
 let mut out=String::from("\"");let mut n=0;
 for c in s.chars(){
  if c=='\\'{n+=1;continue}
  out.push_str(&"\\".repeat(if c=='"'{2*n+1}else{n}));out.push(c);n=0;
 }
 out.push_str(&"\\".repeat(2*n));out.push('"');out
}
fn check(ok:i32)->io::Result<()>{if ok==0{Err(io::Error::last_os_error())}else{Ok(())}}
use std::sync::atomic::{AtomicBool,Ordering};
static INTERRUPTED:AtomicBool=AtomicBool::new(false);
extern "system"{
 fn SetConsoleCtrlHandler(callback:extern "system" fn(u32)->i32,add:i32)->i32;
 fn TerminateProcess(process:H,code:u32)->i32;
}
extern "system" fn ctrl(event:u32)->i32{
 if event>1{return 0}
 INTERRUPTED.store(true,Ordering::SeqCst);
 1
}
struct Profile(Vec<u16>,H);
impl Drop for Profile{
 fn drop(&mut self){
  unsafe{
   FreeSid(self.1);
   let hr=DeleteAppContainerProfile(self.0.as_ptr());
   if hr<0{eprintln!("删除 AppContainer Profile 失败 {hr:X}")}
  }
 }
}
struct Handler;
impl Handler{
 fn install()->io::Result<Self>{
  INTERRUPTED.store(false,Ordering::SeqCst);
  unsafe{check(SetConsoleCtrlHandler(ctrl,1))?}
  Ok(Self)
 }
}
impl Drop for Handler{
 fn drop(&mut self){unsafe{SetConsoleCtrlHandler(ctrl,0);}}
}
fn wait_child(process:H)->io::Result<i32>{
 unsafe{
  loop{
   match WaitForSingleObject(process,100){
    0=>break,
    258 if INTERRUPTED.load(Ordering::SeqCst)=>{
     if TerminateProcess(process,130)==0 && WaitForSingleObject(process,0)!=0{return Err(io::Error::last_os_error())}
     if WaitForSingleObject(process,u32::MAX)!=0{return Err(io::Error::last_os_error())}
     break
    }
    258=>continue,
    _=>return Err(io::Error::last_os_error())
   }
  }
  let mut code=0;
  check(GetExitCodeProcess(process,&mut code))?;
  Ok(code as i32)
 }
}
#[test]fn temporary_profile_cleanup(){
 let name=wide(&format!("AIGuard.Test.{}.{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
 // A second creation of the exact same name requires the first profile to be gone.
 for _ in 0..2{
  let mut sid=null_mut();
  let hr=unsafe{CreateAppContainerProfile(name.as_ptr(),name.as_ptr(),name.as_ptr(),null_mut(),0,&mut sid)};
  assert!(hr>=0,"create profile {hr:X}");
  let _owned=Profile(name.clone(),sid);
 }
}
#[test]fn interrupt_wait(){
 let _guard=Handler::install().unwrap();
 assert_eq!(ctrl(5),0);
 assert!(!INTERRUPTED.load(Ordering::SeqCst));
 let mut child=Command::new(std::env::current_exe().unwrap()).args(["--exact","isolate::sleep_worker"]).env("GUARD_SLEEP_TEST","yes").spawn().unwrap();
 assert_eq!(ctrl(0),1);
 let code=wait_child(child.as_raw_handle()).unwrap();
 assert_eq!(child.wait().unwrap().code(),Some(130));
 assert_eq!(code,130);
 INTERRUPTED.store(false,Ordering::SeqCst);
}
#[test]fn sleep_worker(){
 if std::env::var_os("GUARD_SLEEP_TEST").is_some(){std::thread::sleep(std::time::Duration::from_secs(5))}
}
pub fn run(args:Vec<String>)->Result<i32,Box<dyn std::error::Error>>{
 let mut args=args;
 let online=args.get(1).is_some_and(|s|s=="--internet");
 if online{args.remove(1);}
 let host_login=online && args.get(1).is_some_and(|s|s=="--codex-device");
 let login=host_login || (online && args.get(1).is_some_and(|s|s=="--codex-login"));
 if login{args.remove(1);}
 let input=if args.get(1).is_some_and(|s|s=="--input") && args.len()>=4{
  args.remove(1);Some(args.remove(1))
 }else{None};
 if args.len()<2{return Err("--isolate NEW_DIRECTORY PROGRAM.exe [args...]".into())}
 let source=Path::new(&args[1]).canonicalize()?;
 if !source.is_file() || !source.extension().is_some_and(|s|s.eq_ignore_ascii_case("exe")){return Err("需要独立 EXE".into())}
 if login && (!source.file_name().is_some_and(|n|n.eq_ignore_ascii_case("codex.exe")) || args.get(2).map(String::as_str)!=Some("exec")){
  return Err("--codex-login requires codex.exe exec".into())
 }
 fs::create_dir(&args[0])?;
 let root=fs::canonicalize(&args[0])?;
 let root=root.to_str().ok_or("invalid path")?.trim_start_matches(r"\\?\");
 if !root.as_bytes().get(1).is_some_and(|v|*v==b':'){return Err("需要本地 NTFS 路径".into())}
 let dir=Path::new(root);
 let exe=dir.join(source.file_name().unwrap());
 let name=format!("AIGuard.{}.{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
 unsafe{
  let mut sid=null_mut();
  let profile=wide(&name);
  // WinCapabilityInternetClientSid, no private network or listening capability.
  let mut buf=[0u32;17];
  let mut size=size_of_val(&buf) as u32;
  let mut client=Capability{sid:buf.as_mut_ptr().cast(),attributes:4};
  let list=if online{
   check(CreateWellKnownSid(85,null_mut(),client.sid,&mut size))?;
   (&mut client as *mut Capability).cast()
  }else{null_mut()};
  let count=u32::from(online);
  let _handler=Handler::install()?;
  let hr=CreateAppContainerProfile(profile.as_ptr(),profile.as_ptr(),profile.as_ptr(),list,count,&mut sid);
  if hr<0{return Err(format!("AppContainer SID {hr:X}").into())}
  let _profile=Profile(profile,sid);
  let mut text=null_mut();
  check(ConvertSidToStringSidW(sid,&mut text))?;
  let mut len=0;while *text.add(len)!=0{len+=1}
  let id=String::from_utf16_lossy(std::slice::from_raw_parts(text,len));
  LocalFree(text.cast());
  let mut system=[0u16;512];let n=GetSystemDirectoryW(system.as_mut_ptr(),512);
  if n==0||n>=512{return Err("System32 unavailable".into())}
  let system=String::from_utf16_lossy(&system[..n as usize]);
  let acl=Path::new(&system).join("icacls.exe");
  for options in [vec!["/grant".to_string(),format!("*{id}:(OI)(CI)M")]]{
   if !Command::new(&acl).arg(root).args(options).status()?.success(){return Err("无法配置隔离目录，已停止".into())}
  }
  fs::copy(&source,&exe)?;
  if let Some(input)=input{
   let path=Path::new(&input);
   if !path.is_file(){return Err("需要普通文件".into())}
   let folder=dir.join("input");fs::create_dir(&folder)?;
   fs::copy(path,folder.join(path.file_name().unwrap()))?;
  }
  fs::create_dir(dir.join("home"))?;
  let launch=|params:&[String],tag:&str|->Result<i32,Box<dyn std::error::Error>>{
  if INTERRUPTED.load(Ordering::SeqCst){return Ok(130)}
  let input=fs::File::open("NUL")?;
  let output=fs::File::create_new(dir.join(format!("{tag}stdout.log")))?;
  let error=fs::File::create_new(dir.join(format!("{tag}stderr.log")))?;
  let mut handles=[input.as_raw_handle(),output.as_raw_handle(),error.as_raw_handle()];
  for h in handles {check(SetHandleInformation(h,1,1))?}
  let mut bytes=0;
  InitializeProcThreadAttributeList(null_mut(),2,0,&mut bytes);
  let mut storage=vec![0usize;bytes.div_ceil(8)];
  let attrs=storage.as_mut_ptr().cast();
  check(InitializeProcThreadAttributeList(attrs,2,0,&mut bytes))?;
  let mut caps=Caps{sid,list,count,reserved:0};
  check(UpdateProcThreadAttribute(attrs,0,0x20009,(&mut caps as *mut Caps).cast(),size_of::<Caps>(),null_mut(),null_mut()))?;
  check(UpdateProcThreadAttribute(attrs,0,0x20002,handles.as_mut_ptr().cast(),size_of_val(&handles),null_mut(),null_mut()))?;
  let mut startup=Startup{size:size_of::<Startup>() as u32,flags:0x100,input:handles[0],output:handles[1],error:handles[2],attrs,..Default::default()};
  let mut info=Info::default();
  let app=exe.to_str().unwrap();
  let command=std::iter::once(app).chain(params.iter().map(String::as_str)).map(quote).collect::<Vec<_>>().join(" ");
  let win=Path::new(&system).parent().unwrap().display();
  let mut env=wide(&format!("APPDATA={root}\\home\0CODEX_HOME={root}\\home\0HOME={root}\\home\0LOCALAPPDATA={root}\\home\0PATH={system}\0SystemRoot={win}\0TEMP={root}\0TMP={root}\0USERPROFILE={root}\\home\0WINDIR={win}\0"));
  let result=check(CreateProcessW(wide(app).as_ptr(),wide(&command).as_mut_ptr(),null_mut(),null_mut(),1,0x08080400,env.as_mut_ptr().cast(),wide(root).as_ptr(),&mut startup,&mut info));
  DeleteProcThreadAttributeList(attrs);result.map_err(|e|format!("CreateProcess {e}"))?;
  CloseHandle(info.thread);
  println!("InternetClient={online} · AppContainer {id} · PID {} · {root}",info.pid);
  let status=wait_child(info.process);
  CloseHandle(info.process);
  let code=status?;
  println!("Exit {code:#x} · {tag}stdout.log / {tag}stderr.log");
  Ok(code)
  };
  if login{
   println!("请在本机查看 login-stdout.log 或 login-stderr.log 并完成设备登录，不要分享验证码。");
   let code=if host_login {
    // No sandboxed code has executed yet. Only start the installed CLI, never the staged copy.
    let expected=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?).join("Programs/OpenAI/Codex/bin/codex.exe").canonicalize()?;
    if source!=expected{return Err("请使用已安装的 Codex CLI".into())}
    let child=Command::new(&source).args(["login","--device-auth"]).env("CODEX_HOME",dir.join("home"))
      .stdout(fs::File::create_new(dir.join("login-stdout.log"))?)
      .stderr(fs::File::create_new(dir.join("login-stderr.log"))?).spawn()?;
    wait_child(child.as_raw_handle())?
   }else{launch(&["login".into(),"--device-auth".into()],"login-")?};
   if code!=0{return Ok(code)}
  }
  let result=launch(&args[2..],"");
  if login{
   if !matches!(launch(&["logout".into()],"logout-"),Ok(0)){eprintln!("隔离账号退出失败，请检查独立 home 目录")}
  }
  result
 }
}
pub fn validate_input(args:&[String],rules:&serde_json::Value)->Result<(),Box<dyn std::error::Error>>{
 use std::os::windows::fs::MetadataExt;
 use serde_json::json;
 let mut i=1;
 if args.get(i).is_some_and(|s|s=="--internet"){
  i+=1;
  if args.get(i).is_some_and(|s|matches!(s.as_str(),"--codex-login"|"--codex-device")){i+=1}
 }
 if !args.get(i).is_some_and(|v|v=="--input"){return Ok(())}
 let file=Path::new(args.get(i+1).ok_or("缺少路径")?);
 let exe=Path::new(args.get(i+2).ok_or("缺少 EXE")?);
 let stem=exe.file_stem().and_then(|s|s.to_str()).ok_or("无效应用名")?;
 let name=include_str!("../tools.tsv").lines().filter_map(|s|s.split_once('\t')).find(|(x,_)|x.eq_ignore_ascii_case(stem)).map_or(stem,|(_,n)|n);
 let scope=&rules["tools"][name];
 let abs=std::path::absolute(file)?;
 for item in abs.ancestors(){
  if item.symlink_metadata()?.file_attributes()&0x400!=0{return Err("拒绝经重解析点导入".into())}
 }
 let normal=|p:&Path|->Result<String,Box<dyn std::error::Error>>{Ok(p.canonicalize()?.to_str().ok_or("目录编码无效")?.to_lowercase())};
 let group=|v:&serde_json::Value|->Result<Vec<serde_json::Value>,Box<dyn std::error::Error>>{
  let mut out=vec![];
  for v in v.as_array().into_iter().flatten(){out.push(json!(normal(Path::new(v.as_str().ok_or("目录无效")?))?))}
  Ok(out)
 };
 let mut allowed=group(&scope["allowed"])?;
 if allowed.is_empty(){allowed=group(&rules["allowed"])?}
 let mut sensitive=group(&rules["sensitive"])?;sensitive.extend(group(&scope["sensitive"])?);
 let label=guard_core::classify(&normal(file)?,&allowed,&sensitive);
 if matches!(label,"范围外"|"敏感目录"){return Err(format!("{label} · 已在复制前拒绝导入").into())}
 Ok(())
}
