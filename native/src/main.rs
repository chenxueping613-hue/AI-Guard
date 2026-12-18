#![windows_subsystem="windows"]
use guard_core::monitor;
mod win;
use monitor::{Frame,Monitor};
use win::*;
use std::{collections::VecDeque,ptr::null_mut,cell::RefCell,time::Instant};

struct State{
 frames:VecDeque<Frame>,held:Option<(Vec<Frame>,usize)>,
 dark:bool,offset:usize,failed:bool,rx:std::sync::mpsc::Receiver<Option<Frame>>
}
fn preference()->std::path::PathBuf{
 std::env::current_exe().unwrap().with_file_name("native-theme.txt")
}
impl State{
 fn new()->Self{
  let (tx,rx)=std::sync::mpsc::sync_channel(2);
  std::thread::spawn(move||{
   let start=Instant::now();
   let mut last=start;
   let mut monitor=Monitor::default();
   loop{
    let now=Instant::now();
    let result=monitor.sample(now.duration_since(last).as_secs_f64().max(0.001),start.elapsed().as_secs());
    if result.is_some(){last=now}
    if tx.send(result).is_err(){break}
    std::thread::sleep(std::time::Duration::from_secs(3));
   }
  });
  Self{frames:VecDeque::new(),held:None,dark:std::fs::read_to_string(preference()).ok().as_deref()==Some("dark"),offset:0,failed:false,rx}
 }
 fn freeze(&mut self){
  if self.held.is_none()&&!self.frames.is_empty(){
   self.held=Some((self.frames.iter().cloned().collect(),self.frames.len()-1));
  }
 }
 fn click(&mut self,x:i32,y:i32,w:i32,h:i32){
  if y<65 && x>w-200{
   self.dark=x>w-112;
   let _=std::fs::write(preference(),if self.dark{"dark"}else{"light"});
  }else if y>h-65{
   if x<160{
    if self.held.is_some(){self.held=None}else{self.freeze()}
   }else if x>=180 && x<=w-160{
    self.freeze();
    if let Some((rows,i))=&mut self.held{
     *i=((x-180) as usize*(rows.len()-1))/(w-340) as usize;
    }
   }
  }
 }
 fn paint(&self,c:Canvas,w:i32,h:i32){
  let (bg,panel,fg,sub,grid,green,accent)=if self.dark{
   (0x0b0e0c,0x151a17,0xf4f9ee,0xa1ada2,0x324132,0xc0ff37,0xbaff39)
  }else{(0xf3f6ef,0xffffff,0x162612,0x51634e,0xd7e6cc,0x487907,0xb3f54d)};
  let blank=Frame::default();
  let (f,i,n)=match &self.held{
   Some((v,i))=>(&v[*i],*i,v.len()),
   None=>(self.frames.back().unwrap_or(&blank),self.frames.len().saturating_sub(1),self.frames.len())
  };
  let apps=f.rows.len();
  let pids:u32=f.rows.iter().map(|r|r.n).sum();
  let tcp:u32=f.rows.iter().map(|r|r.tcp).sum();
  let read:f64=f.rows.iter().map(|r|r.read).sum();
  let write:f64=f.rows.iter().map(|r|r.write).sum();
  c.fill(0,0,w,h,bg);c.fill(0,0,w,68,panel);
  for k in 0..3{c.fill(26+k*8,22,5,23,green)}
  c.text(60,13,138,24,fg,"AI GUARD");
  c.text(208,19,270,14,sub,"活动雷达    /    RUST   0.4  ALPHA");
  let state=if self.held.is_some(){"历史快照"}else if self.failed{"采样失败 · 上次结果"}else if n==0{"等待采样"}else{"实时监测"};
  c.text(w-380,19,170,15,green,state);
  for (j,label) in ["浅色","深色"].iter().enumerate(){
   let x=w-200+j as i32*88;
   let active=self.dark==(j==1);
   c.fill(x,16,84,36,if active{accent}else{bg});
   c.text(x+25,21,55,14,if active{0x172308}else{sub},label);
  }
  let cw=(w-84)/4;
  for (j,(label,value)) in [("活跃工具",apps.to_string()),("读取 I/O    MB/s",format!("{read:.3}")),("写入 I/O    MB/s",format!("{write:.3}")),("已建立 TCP",if f.network{tcp.to_string()}else{"—".into()})].iter().enumerate(){
   let x=24+j as i32*(cw+12);
   c.fill(x,86,cw,99,panel);c.text(x+18,96,cw-30,14,sub,label);
   c.text(x+18,126,cw-30,30,if j==2{green}else{fg},if n==0{"—"}else{value});
  }
  let top=201;let bottom=h-91;let split=w*45/100;
  c.fill(24,top,split-32,bottom-top,panel);
  c.text(43,top+10,260,14,green,"ACTIVITY RADAR    /    进程分布");
  let x=split/2+8;let y=(top+bottom)/2+6;
  let radius=((bottom-top-100)/2).min(split/2-67);
  for k in 1..=4{c.ring(x,y,radius*k/4,grid,false)}
  c.line(x-radius,y,x+radius,y,grid);c.line(x,y-radius,x,y+radius,grid);
  for (j,row) in f.rows.iter().enumerate(){
   let a=std::f64::consts::TAU*j as f64/apps as f64-1.57;
   let len=radius as f64*0.82;
   let (u,v)=(x+(len*a.cos()) as i32,y+(len*a.sin()) as i32);
   c.line(x,y,u,v,green);
   c.ring(u,v,5+row.n.min(10) as i32,green,true);
   if apps<=7{c.text(u-38,v+13,105,13,fg,row.name)}
  }
  c.ring(x,y,40,accent,true);
  c.text(x-24,y-22,60,22,0x18260b,&format!("{pids:>3}"));
  c.text(x-13,y+5,39,12,0x263619,"进程");
  c.text(43,bottom-35,split-54,13,sub,"每个圆点代表一个工具，大小随进程数变化");
  let left=split+8;let width=w-left-24;
  c.fill(left,top,width,bottom-top,panel);
  c.text(left+18,top+10,width-36,18,fg,"工具活动");
  let cols=[18,width*34/100,width*49/100,width*69/100,width*89/100];
  for (j,label) in ["名称","进程","读 MB/s","写 MB/s","TCP"].iter().enumerate(){c.text(left+cols[j],top+51,90,13,sub,label)}
  let count=((bottom-top-128)/42).max(1) as usize;
  for (k,row) in f.rows.iter().skip(self.offset.min(apps.saturating_sub(count))).take(count).enumerate(){
   let yy=top+82+k as i32*42;
   c.line(left+17,yy,w-40,yy,grid);
   for (j,label) in [row.name.to_string(),row.n.to_string(),format!("{:.3}",row.read),format!("{:.3}",row.write),if f.network{row.tcp.to_string()}else{"—".into()}].iter().enumerate(){
    c.text(left+cols[j],yy+8,*cols.get(j+1).unwrap_or(&width)-cols[j]-4,14,if j==3{green}else{fg},label);
   }
  }
  if apps==0{c.text(left+18,top+98,width-36,15,sub,"暂无匹配的工具")}
  c.text(left+18,bottom-36,width-32,13,sub,&format!("未读取 I/O 的进程 {} 个  ·  I/O 包含管道和网络{}",f.missing,if apps>count{"  ·  滚轮查看更多"}else{""}));
  c.fill(24,h-64,130,40,accent);
  c.text(56,h-58,90,15,0x12200b,if self.held.is_some(){"返回实时"}else{"暂停画面"});
  let end=180+(w-340)*i as i32/(n as i32-1).max(1);
  c.fill(180,h-46,w-340,4,grid);c.fill(180,h-46,end-180,4,green);c.ring(end,h-44,7,green,true);
  c.text(w-140,h-57,130,14,fg,&format!("+{:02}:{:02}   {}/{}",f.elapsed/60,f.elapsed%60,if n==0{0}else{i+1},n));
 }
}
thread_local!{static APP:RefCell<State>=RefCell::new(State::new());}
unsafe extern "system" fn handler(h:H,m:u32,w:usize,l:isize)->isize{
 let mut r=Rect::default();
 GetClientRect(h,&mut r);
 match m{
  0x24=>{let size=l as *mut i32;*size.add(6)=980;*size.add(7)=690;}
  2=>PostQuitMessage(0),
  0x113|0x201|0x20a=>{
   APP.with(|app|{
    let mut a=app.borrow_mut();
    if m==0x201{a.click((l&65535) as i32,(l>>16) as i32,r.w,r.h)}
    else if m==0x20a{a.offset=if (w>>16) as i16>0{a.offset.saturating_sub(1)}else{(a.offset+1).min(32)}}
    else if let Ok(result)=a.rx.try_recv(){
     a.failed=result.is_none();
     if let Some(frame)=result{if a.frames.len()==60{a.frames.pop_front();}a.frames.push_back(frame);}
    }else{return}
    InvalidateRect(h,null_mut(),0);
   });
  }
  0x318=>APP.with(|a|a.borrow().paint(Canvas(w as H),r.w,r.h)),
  15=>{
   let mut ps=[0usize;16];let dc=BeginPaint(h,ps.as_mut_ptr());
   if r.w>0 && r.h>0{
    let mem=CreateCompatibleDC(dc);let bmp=CreateCompatibleBitmap(dc,r.w,r.h);
    let old=SelectObject(mem,bmp);
    APP.with(|a|a.borrow().paint(Canvas(mem),r.w,r.h));
    BitBlt(dc,0,0,r.w,r.h,mem,0,0,0x00cc0020);
    SelectObject(mem,old);DeleteObject(bmp);DeleteDC(mem);
   }
   EndPaint(h,ps.as_ptr());
  }
  _=>return DefWindowProcW(h,m,w,l)
 }
 0
}
mod desktop;
fn main(){
 if !std::env::args().any(|v|v=="--lite") {
    if let Err(err)=desktop::run() {
        desktop::report(&err.to_string());
        std::process::exit(1);
    }
    return
 }
 unsafe{
 let name=wide("AI Guard Native");
 let module=GetModuleHandleW(null_mut());
 let cls=Class{style:3,handler,a:0,b:0,module,icon:null_mut(),cursor:LoadCursorW(null_mut(),32512 as _),bg:null_mut(),menu:null_mut(),name:name.as_ptr()};
 assert_ne!(RegisterClassW(&cls),0);
 let h=CreateWindowExW(0,name.as_ptr(),name.as_ptr(),0x10cf0000,i32::MIN,0,1180,775,null_mut(),null_mut(),module,null_mut());
 assert!(!h.is_null());
 SetTimer(h,1,500,null_mut());
 let mut msg=[0usize;8];
 while GetMessageW(msg.as_mut_ptr(),null_mut(),0,0)>0{DispatchMessageW(msg.as_ptr());}
}}


#[cfg(test)]
mod tests {
 use super::*;
 #[link(name="user32")]
 extern "system" {fn GetDC(h:H)->H;fn ReleaseDC(h:H,d:H)->i32;}
 #[link(name="gdi32")]
 extern "system" {fn GetPixel(h:H,x:i32,y:i32)->u32;}
 #[test]
 fn paint_and_review(){
  let mut a=State::new();
  a.frames.push_back(a.rx.recv().unwrap().unwrap());
  a.frames.push_back(Frame::default());
  a.click(180,660,1100,700);
  assert_eq!(a.held.as_ref().unwrap().1,0);
  a.click(70,660,1100,700);
  assert!(a.held.is_none());
  unsafe{
   let dc=GetDC(null_mut());
   let mem=CreateCompatibleDC(dc);
   let bmp=CreateCompatibleBitmap(dc,1100,700);
   let old=SelectObject(mem,bmp);
   for dark in [false,true]{
    a.dark=dark;
    a.paint(Canvas(mem),1100,700);
    assert_eq!(GetPixel(mem,3,3),if dark{0x171a15}else{0xffffff});
    assert_eq!(GetPixel(mem,30,650),if dark{0x39ffba}else{0x4df5b3});
    assert_ne!(GetPixel(mem,30,650),GetPixel(mem,30,100));
   }
   SelectObject(mem,old);DeleteObject(bmp);DeleteDC(mem);ReleaseDC(null_mut(),dc);
  }
 }
}
