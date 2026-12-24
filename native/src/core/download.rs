//! Explicit user-mediated HTTPS staging. The isolated child never receives a network capability.
#[path="model_http.rs"]
pub(crate) mod model_http;
use std::{fs::{self,File},io::{self,Read,Write,IsTerminal},path::Path,ptr::null};
use sha2::{Sha256,Digest};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
#[link(name="winhttp",kind="raw-dylib")]
extern "system"{
 fn WinHttpSetTimeouts(h:usize,resolve:i32,connect:i32,send:i32,receive:i32)->i32;
 fn WinHttpOpen(agent:*const u16,access:u32,proxy:*const u16,bypass:*const u16,flags:u32)->usize;
 fn WinHttpConnect(h:usize,name:*const u16,port:u16,reserved:u32)->usize;
 fn WinHttpOpenRequest(h:usize,verb:*const u16,path:*const u16,version:*const u16,refer:*const u16,accept:*const usize,flags:u32)->usize;
 fn WinHttpSetOption(h:usize,opt:u32,data:*const u32,len:u32)->i32;
 fn WinHttpSendRequest(h:usize,headers:*const u16,len:u32,body:usize,n:u32,total:u32,ctx:usize)->i32;
 fn WinHttpReceiveResponse(h:usize,reserved:usize)->i32;
 fn WinHttpQueryHeaders(h:usize,id:u32,name:*const u16,buf:*mut u16,len:*mut u32,index:usize)->i32;
 fn WinHttpReadData(h:usize,buf:*mut u8,size:u32,read:*mut u32)->i32;
 fn WinHttpQueryDataAvailable(h:usize,n:*mut u32)->i32;
 fn WinHttpCloseHandle(h:usize)->i32;
}
struct Handle(usize);
impl Drop for Handle{fn drop(&mut self){unsafe{WinHttpCloseHandle(self.0);}}}
fn handle(v:usize)->io::Result<Handle>{if v==0{Err(io::Error::last_os_error())}else{Ok(Handle(v))}}
fn ok(v:i32)->io::Result<()>{if v==0{Err(io::Error::last_os_error())}else{Ok(())}}
fn wide(v:&str)->Vec<u16>{v.encode_utf16().chain(Some(0)).collect()}
fn numeric_header(data:&[u16])->Result<u64>{
 Ok(String::from_utf16(data)?.trim_matches('\0').trim().parse()?)
}
fn timeouts(session:usize)->io::Result<()>{
 unsafe{ok(WinHttpSetTimeouts(session,10000,15000,15000,30000))}
}
#[test]fn local_http_options(){
 assert_eq!(numeric_header(&wide("  123 \r\n")).unwrap(),123);
 assert!(numeric_header(&wide("1\02")).is_err());
 let h=unsafe{handle(WinHttpOpen(wide("AI Guard test").as_ptr(),1,null(),null(),0))}.unwrap();
 timeouts(h.0).unwrap();
}
fn request(host:&str,path:&str,verb:&str)->Result<(Handle,Handle,Handle,u64)>{
 unsafe{
  let session=handle(WinHttpOpen(wide("AI Guard").as_ptr(),0,null(),null(),0))?;
  timeouts(session.0)?;
  let site=handle(WinHttpConnect(session.0,wide(host).as_ptr(),443,0))?;
  let req=handle(WinHttpOpenRequest(site.0,wide(verb).as_ptr(),wide(path).as_ptr(),null(),null(),null(),0x00800000))?;
  // Disable cookies, redirects and automatic authentication.
  ok(WinHttpSetOption(req.0,63,&7,4))?;
  ok(WinHttpSendRequest(req.0,null(),0,0,0,0,0))?;
  ok(WinHttpReceiveResponse(req.0,0))?;
  let number=|id|->Result<u64>{
   let mut buf=[0u16;32];let mut size=64;
   ok(WinHttpQueryHeaders(req.0,id,null(),buf.as_mut_ptr(),&mut size,0))?;
   numeric_header(&buf[..size as usize/2])
  };
  if number(19)?!=200{return Err("仅接受直接返回 200 的 HTTPS 文件".into())}
  let len=number(5).map_err(|_|"服务器未提供有效 Content-Length，无法确认大小，已拒绝下载")?;
  Ok((req,site,session,len))
 }
}
fn parts(url:&str)->Result<(&str,&str)>{
 let text=url.strip_prefix("https://").ok_or("仅允许 HTTPS")?;
 let pos=text.find('/').ok_or("缺少文件路径")?;
 let (host,path)=text.split_at(pos);
 if !host.contains('.')||!host.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-') ||
 !path.bytes().all(|b|b.is_ascii_graphic() && !matches!(b,b'#'|b'\\'|b'?')){return Err("仅接受不带凭据、查询或片段的直接文件地址".into())}
 Ok((host,path))
}
fn digest(file:&Path)->Result<String>{
 if !file.symlink_metadata()?.is_file(){return Err("拒绝缓存链接".into())}
 let mut input=File::open(file)?;
 let mut h=Sha256::new();
 io::copy(&mut input,&mut h)?;
 Ok(format!("{:x}",h.finalize()))
}
fn reserve(dir:&Path,day:u32,size:u64,limit:u64)->Result<()>{
 use std::os::windows::fs::OpenOptionsExt;
 let mut ledger=File::options().create(true).read(true).append(true).share_mode(0)
  .custom_flags(0x00200000).open(dir.join(format!("budget-{day}.txt")))?;
 let mut text=String::new();
 if ledger.metadata()?.len()>1_000_000{return Err("预算记录过大".into())}
 ledger.read_to_string(&mut text)?;
 let mut used=size;
 for line in text.lines(){used=used.checked_add(line.parse()?).ok_or("预算溢出")?}
 if size==0||used>limit{return Err("空文件或超过受管下载日预算".into())}
 writeln!(ledger,"{size}")?;
 ledger.sync_data()?;
 Ok(())
}
pub fn fetch(args:Vec<String>)->Result<std::path::PathBuf>{
 let [url,folder,limit]=args.as_slice() else{return Err("--fetch HTTPS_URL CACHE_DIR DAILY_MB".into())};
 let limit=limit.parse::<u64>()?.checked_mul(1_000_000).ok_or("预算无效")?;
 let (host,path)=parts(url)?;
 let dir=Path::new(folder);
 fs::create_dir_all(dir)?;
 let key=format!("{:x}",Sha256::digest(url.as_bytes()));
 let index=dir.join(format!("{key}.sha256"));
 if index.try_exists()?{
  if !index.symlink_metadata()?.is_file() || index.metadata()?.len()!=64{return Err("缓存索引无效".into())}
  let h=fs::read_to_string(&index)?;
  if h.len()!=64||!h.bytes().all(|b|b.is_ascii_hexdigit()){return Err("缓存索引无效".into())}
  let file=dir.join(format!("{h}.bin"));
  if digest(&file)?!=h{return Err("缓存校验失败".into())}
  println!("已阻止重复下载 · {}",file.display());return Ok(file)
 }
 let size=request(host,path,"HEAD")?.3;
 if size==0||size>limit{return Err("大小无效或超预算".into())}
 println!("受管下载 {url} · {size} 字节 · 输入 ALLOW 确认，其他输入取消");
 if !io::stdin().is_terminal(){return Err("需要交互确认".into())}
 let mut answer=String::new();io::stdin().read_line(&mut answer)?;
 if answer.trim()!="ALLOW"{return Err("已取消，未发起 GET".into())}
 reserve(dir,super::behavior::date(),size,limit)?;
 let (req,_site,_session,actual)=request(host,path,"GET")?;
 if actual!=size{return Err("大小变化，拒绝保存".into())}
 let temp=dir.join(format!("{key}.part"));
 let mut out=File::create_new(&temp)?;
 let mut remaining=size;
 let mut buf=[0u8;32768];let mut hash=Sha256::new();
 while remaining>0{
  let mut n=0;
  unsafe{ok(WinHttpReadData(req.0,buf.as_mut_ptr(),remaining.min(32768) as u32,&mut n))?}
  if n==0{return Err("未完整接收".into())}
  out.write_all(&buf[..n as usize])?;hash.update(&buf[..n as usize]);remaining-=n as u64;
 }
 out.sync_all()?;drop(out);
 let h=format!("{:x}",hash.finalize());
 let file=dir.join(format!("{h}.bin"));
 if file.try_exists()?{
  if digest(&file)?!=h{return Err("已有文件校验失败".into())}
  fs::remove_file(&temp)?;
 }else{fs::hard_link(&temp,&file)?;fs::remove_file(&temp)?;}
 File::create_new(index)?.write_all(h.as_bytes())?;
 println!("完成 · {}",file.display());Ok(file)
}
#[test]fn gate(){
 assert!(parts("https://example.com/a.bin").is_ok());
 assert!(parts("https://user@example.com/a").is_err());
 assert!(parts("http://example.com/a").is_err());
 let dir=std::env::temp_dir().join(format!("guard-budget-{}-{}",std::process::id(),super::audit::now()));
 fs::create_dir(&dir).unwrap();
 reserve(&dir,1,90,100).unwrap();
 assert!(reserve(&dir,1,11,100).is_err());
 reserve(&dir,2,90,100).unwrap();
 for day in [1,2]{fs::remove_file(dir.join(format!("budget-{day}.txt"))).unwrap()}
 fs::remove_dir(dir).unwrap();
}
