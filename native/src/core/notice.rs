use super::event::{Event,Kind};
use std::{sync::{mpsc,Arc,Mutex},thread,time::{Duration,Instant}};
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
type Item=(Vec<u64>,Event);
const CAPACITY:usize=5;
fn priority(e:&Event)->u8{
 match e.kind{
  Kind::Sensitive{cross:true,..}=>3,
  Kind::Sensitive{..}|Kind::MonitorError(_)=>2,
  Kind::Minute{..}|Kind::Daily{..}|Kind::Model{..}=>1,
  _=>0,
 }
}
fn same(a:&Event,b:&Event)->bool{
 if a.source!=b.source{return false}
 match (&a.kind,&b.kind){
  (Kind::Created{pid:x,..},Kind::Created{pid:y,..})=>x==y,
  (Kind::Writes{pid:x,..},Kind::Writes{pid:y,..})=>x==y,
  (Kind::Sensitive{pid:x,cross:c,target:s,..},Kind::Sensitive{pid:y,cross:d,target:t,..})=>x==y&&c==d&&s==t,
  (Kind::MonitorError(x),Kind::MonitorError(y))=>x==y,
  (Kind::Model{..},Kind::Model{..})=>a.kind==b.kind,
  (Kind::Minute{..},Kind::Minute{..})|(Kind::Daily{..},Kind::Daily{..})|(Kind::NewNames{..},Kind::NewNames{..})=>true,
  _=>false,
 }
}
#[derive(Default)]
struct Queue{items:Vec<Item>,overflow:usize}
impl Queue{
 fn push(&mut self,item:Item){
  if let Some(existing)=self.items.iter_mut().find(|(_,e)|same(e,&item.1)){
   *existing=item;
   return
  }
  // Stable order within each priority. The least urgent tail becomes a summary.
  let pos=self.items.partition_point(|(_,e)|priority(e)>=priority(&item.1));
  self.items.insert(pos,item);
  if self.items.len()>CAPACITY{
   self.items.pop();
   self.overflow=self.overflow.saturating_add(1);
  }
 }
 fn pop(&mut self)->Option<Item>{
  if !self.items.is_empty(){return Some(self.items.remove(0))}
  if self.overflow==0{return None}
  let count=std::mem::take(&mut self.overflow);
  Some((vec![],Event::new("AI Guard",Kind::Summary{count})))
 }
}
pub struct Worker{queue:Arc<Mutex<Queue>>,wake:mpsc::SyncSender<()>}
impl Worker{
 pub fn send(&self,item:Item){
  self.queue.lock().unwrap().push(item);
  // A pending wake already covers all queued items.
  if let Err(mpsc::TrySendError::Disconnected(_))=self.wake.try_send(()){
   eprintln!("桌面通知不可用，请查看控制台")
  }
 }
}
pub fn worker()->Worker{
 let (wake,rx)=mpsc::sync_channel(1);
 let queue=Arc::new(Mutex::new(Queue::default()));
 let pending=queue.clone();
 thread::spawn(move||for () in rx{
  loop{
   // Release the queue lock before entering the window message loop.
   let item=pending.lock().unwrap().pop();
   let Some((trend,text))=item else{break};
   if !chart(&text,4,&trend){eprintln!("桌面通知不可用，请查看控制台")}
  }
 });
 Worker{queue,wake}
}
#[cfg(test)]
mod tests{
 use super::*;
 fn push(q:&mut Queue,k:Kind){q.push((vec![],Event::new("Test",k)))}
 #[test]fn sensitive_precedes_full_queue_and_overflow_is_visible(){
  let mut q=Queue::default();
  for pid in 1..=40{push(&mut q,Kind::Writes{pid,paths:30,received:None})}
  push(&mut q,Kind::Daily{bytes:5,limit:4});
  push(&mut q,Kind::Sensitive{pid:7,cross:false,target:".env".into(),targets:1});
  push(&mut q,Kind::Sensitive{pid:7,cross:true,target:"Codex".into(),targets:1});
  assert_eq!(q.items.len(),CAPACITY);
  for rank in [3,2,1,0,0]{assert_eq!(priority(&q.pop().unwrap().1),rank)}
  assert_eq!(q.pop().unwrap().1.kind,Kind::Summary{count:38});
  assert!(q.pop().is_none());
 }
 #[test]fn merge_preserves_pid_target_and_kind(){
  let mut q=Queue::default();
  for (pid,target,targets) in [(7,"A",1),(8,"A",1),(7,"B",1),(7,"A",4)]{
   push(&mut q,Kind::Sensitive{pid,cross:true,target:target.to_owned(),targets})
  }
  assert_eq!(q.items.len(),3);
  assert!(matches!(q.pop().unwrap().1.kind,Kind::Sensitive{pid:7,targets:4,..}));
  assert!(matches!(q.pop().unwrap().1.kind,Kind::Sensitive{pid:8,..}));
  assert_eq!(q.pop().unwrap().1.lines().0,"B");
  assert!(q.pop().is_none())
 }
}
