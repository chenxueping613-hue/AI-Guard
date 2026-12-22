use super::event::Event;
use std::{sync::mpsc,thread,time::{Duration,Instant}};
#[link(name="user32")]
extern "system" {
 fn SystemParametersInfoW(action:u32,param:u32,out:*mut i32,flags:u32)->i32;
 fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:usize,menu:usize,instance:usize,param:usize)->usize;
 fn ShowWindow(hwnd:usize,cmd:i32)->i32;
 fn UpdateWindow(hwnd:usize)->i32;
 fn IsWindowVisible(hwnd:usize)->i32;
 fn DestroyWindow(hwnd:usize)->i32;
 fn PeekMessageW(msg:*mut usize,hwnd:usize,min:u32,max:u32,remove:u32)->i32;
 fn DispatchMessageW(msg:*const usize)->isize;
}
// A non-activating popup on a dedicated message thread. Never wait on the sampler.
pub fn popup(text:&Event,seconds:u64)->bool {chart(text,seconds,&[])}
pub fn chart(text:&Event,seconds:u64,trend:&[u64])->bool {
 let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
 let title=wide(&format!("\r\nAI Guard    /    活动提醒\r\n\r\n{text}"));
 let mut area=[0;4];
 unsafe{
  if SystemParametersInfoW(48,0,area.as_mut_ptr(),0)==0{return false}
  let w=338.min(area[2]-area[0]);
  let h=90;
  let window=CreateWindowExW(0x08000088,wide("STATIC").as_ptr(),title.as_ptr(),
   0x8000010e,area[2]-w-12,area[3]-h-12,w,h,0,0,0,0);
  if window==0{return false}
  let Some(_bitmap)=super::card::draw(window,w,h,text,trend) else{DestroyWindow(window);return false};
  ShowWindow(window,4);
  UpdateWindow(window);
  let shown=IsWindowVisible(window)!=0;
  let start=Instant::now();
  'visible: while start.elapsed()<Duration::from_secs(seconds){
   let mut msg=[0usize;10];
   while PeekMessageW(msg.as_mut_ptr(),0,0,0,1)!=0{if msg[1] as u32==0x201{break 'visible} DispatchMessageW(msg.as_ptr());}
   thread::sleep(Duration::from_millis(40));
  }
  DestroyWindow(window);
  shown
 }
}
pub fn worker()->mpsc::SyncSender<(Vec<u64>,Event)>{
 let (tx,rx)=mpsc::sync_channel::<(Vec<u64>,Event)>(32);
 thread::spawn(move||for (trend,text) in rx{
  if !chart(&text,4,&trend){eprintln!("桌面通知不可用，请查看控制台")}
 });
 tx
}
