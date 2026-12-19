type H=usize;
#[link(name="gdi32")]
extern "system"{
 fn SetStretchBltMode(dc:H,mode:i32)->i32;
 fn StretchBlt(dst:H,x:i32,y:i32,w:i32,h:i32,src:H,sx:i32,sy:i32,sw:i32,sh:i32,op:u32)->i32;
 fn SetPixelV(dc:H,x:i32,y:i32,color:u32)->i32;
 fn GetTextExtentPoint32W(dc:H,s:*const u16,n:i32,size:*mut i32)->i32;
 fn CreateCompatibleDC(h:H)->H;
 fn CreateCompatibleBitmap(h:H,w:i32,height:i32)->H;
 fn DeleteDC(h:H)->i32;
 fn CreateSolidBrush(color:u32)->H;
 fn SelectObject(dc:H,obj:H)->H;
 fn DeleteObject(obj:H)->i32;
 fn SetTextColor(dc:H,color:u32)->u32;
 fn SetBkMode(dc:H,mode:i32)->i32;
 fn CreateFontW(height:i32,width:i32,angle:i32,orientation:i32,weight:i32,italic:u32,underline:u32,strike:u32,charset:u32,out:u32,clip:u32,quality:u32,family:u32,name:*const u16)->H;
 fn CreateRoundRectRgn(x:i32,y:i32,r:i32,b:i32,w:i32,h:i32)->H;
}
#[link(name="user32")]
extern "system"{
 fn SetWindowRgn(win:H,r:H,redraw:i32)->i32;
 fn GetDC(h:H)->H;
 fn ReleaseDC(h:H,dc:H)->i32;
 fn DrawTextW(dc:H,s:*const u16,n:i32,r:*mut i32,flags:u32)->i32;
 fn FillRect(dc:H,r:*const i32,brush:H)->i32;
 fn SendMessageW(h:H,m:u32,w:H,l:H)->H;
}
pub struct Bitmap(H);
impl Drop for Bitmap{fn drop(&mut self){unsafe{DeleteObject(self.0);}}}
pub unsafe fn draw(win:H,w:i32,h:i32,text:&str,trend:&[u64])->Option<Bitmap>{
 let screen=GetDC(win);
 let dc=CreateCompatibleDC(screen);
 let bmp=CreateCompatibleBitmap(screen,w*3,h*3);
 ReleaseDC(win,screen);
 let bitmap=Bitmap(bmp);
 if dc==0||bmp==0{DeleteDC(dc);return None}
 let old=SelectObject(dc,bmp);
 let rect=|r:[i32;4],color|{
  let brush=CreateSolidBrush(color);
  FillRect(dc,r.map(|v|v*3).as_ptr(),brush);DeleteObject(brush);
 };
 let label=|s:&str,mut r:[i32;4],size:i32,weight,color,flags:u32|{
  let face:Vec<_>=if s.is_ascii(){"Segoe UI\0"}else{"Microsoft YaHei UI\0"}.encode_utf16().collect();
  r=r.map(|v|v*3);
  let font=CreateFontW(-size*3,0,0,0,weight,0,0,0,1,0,0,4,0,face.as_ptr());
  let prev=SelectObject(dc,font);
  let content:Vec<_>=s.encode_utf16().collect();
  SetTextColor(dc,color);
  DrawTextW(dc,content.as_ptr(),content.len() as i32,r.as_mut_ptr(),flags|0x800);
  let mut size=[0;2];
  GetTextExtentPoint32W(dc,content.as_ptr(),content.len() as i32,size.as_mut_ptr());
  SelectObject(dc,prev);DeleteObject(font);(size[0]+2)/3
 };
 SetBkMode(dc,1);
 rect([0,0,w,h],0xffffff);
 let mut fields=text.split(" · ");
 let name=fields.next().unwrap_or("AI Guard");
 let parts:Vec<_>=fields.collect();
 let find=|prefix:&str|parts.iter().find_map(|p|p.strip_prefix(prefix));
 let cap=find("超过 ");
 let (tag,line,sub)=if matches!(parts.first(),Some(&"跨工具读取"|&"敏感路径访问")){
  (parts[0],parts.get(1).unwrap_or(&"").to_string(),format!("{} · Windows 4663",parts.get(2).unwrap_or(&"")))
 }else if let Some(n)=find("60 秒内记录到 "){
  let count=n.split_whitespace().next().unwrap_or("0");
  let mut line=find("已测接收 ").map(|s|{
   let mb=s.strip_suffix(" MB").and_then(|v|v.parse::<f64>().ok()).unwrap_or(0.);
   if mb>=1.{format!("60 秒接收 {:.0} MB",mb.round())}else{format!("60 秒接收 {s}")}
  }).unwrap_or_else(||"未观察到接收流量".into());
  if let Some(v)=cap{line.push_str(&format!("，阈值 {v}"))}
  (parts[0].split('，').next().unwrap(),line,if count=="0"{"未记录到写入路径".into()}else{format!("写入 {count} 个路径")})
 }else if let Some(n)=find("当日已测接收 "){
  ("当日流量超限",format!("当日接收 {n}"),format!("提醒阈值 {}",cap.unwrap_or("未知")))
 }else if let Some(n)=find("60 秒内新增 "){
  ("批量新增",format!("60 秒内新增 {n}"),"来源程序未知".into())
 }else{("下载监测",parts.join(" · "),String::new())};
 let single=0x8020;
 let title_end=(16+label(name,[16,12,199,36],15,700,0x172615,single)).min(199);
 label(tag,[title_end+15,15,w-32,36],11,600,if tag=="跨工具读取"{0x2633c0}else{0x397350},single);
 label("×",[w-34,6,w-6,30],18,400,0x879085,1);
 let plot=trend.len()>1&&trend.iter().any(|n|*n>0)&&label(&line,[0,0,0,0],12,400,0x374136,0x400)<=188;
 label(&line,[16,39,if plot{207}else{w-12},61],12,400,0x374136,single);
 label(&sub,[16,62,w-78,84],11,400,0x6d796c,single);
 label("AI Guard",[w-80,62,w-16,84],11,600,0x53795f,2);
 if plot{
  let peak=*trend.iter().max().unwrap() as f64;
  for x in 0..=324{
   let pos=x as f64*(trend.len()-1) as f64/324.;
   let i=(pos as usize).min(trend.len()-2);
   let f=pos-i as f64;
   let y=54.-21.*((1.-f)*trend[i] as f64+f*trend[i+1] as f64)/peak;
   for row in 93..180{
    let delta=row as f64/3.-y;
    let a=(1.65-delta.abs()*0.87).clamp(0.,1.);
    let fill=if delta>0.{(180-row) as f64/210.}else{0.};
    let ch=|c:f64|((255.-(255.-c)*(a+(1.-a)*fill)).round()) as u32;
    SetPixelV(dc,630+x,row,ch(112.)|(ch(174.)<<8)|(ch(61.)<<16));
   }
  }
 }
 let dest=CreateCompatibleDC(dc);
 let small=Bitmap(CreateCompatibleBitmap(dc,w,h));
 let backup=SelectObject(dest,small.0);
 SetStretchBltMode(dest,4);
 let ok=StretchBlt(dest,0,0,w,h,dc,0,0,w*3,h*3,0x00CC0020);
 SelectObject(dest,backup);DeleteDC(dest);
 SelectObject(dc,old);DeleteDC(dc);drop(bitmap);
 if ok==0{return None}
 let region=CreateRoundRectRgn(0,0,w+1,h+1,29,29);
 if SetWindowRgn(win,region,0)==0{DeleteObject(region);}
 SendMessageW(win,0x172,0,small.0);
 Some(small)
}
