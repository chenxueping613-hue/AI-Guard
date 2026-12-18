use std::ffi::c_void;
pub type H=*mut c_void;
#[repr(C)]
#[derive(Default)]
pub struct Rect{pub x:i32,pub y:i32,pub w:i32,pub h:i32}
#[repr(C)]
pub struct Class{pub style:u32,pub handler:unsafe extern "system" fn(H,u32,usize,isize)->isize,pub a:i32,pub b:i32,pub module:H,pub icon:H,pub cursor:H,pub bg:H,pub menu:H,pub name:*const u16}
#[link(name="user32")]
extern "system"{
 pub fn RegisterClassW(c:*const Class)->u16;
 pub fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:H,menu:H,module:H,param:H)->H;
 pub fn DefWindowProcW(h:H,m:u32,w:usize,l:isize)->isize;
 pub fn LoadCursorW(module:H,id:*const u16)->H;
 pub fn GetMessageW(msg:*mut usize,h:H,min:u32,max:u32)->i32;
 pub fn DispatchMessageW(msg:*const usize)->isize;
 pub fn PostQuitMessage(code:i32);
 pub fn SetTimer(h:H,id:usize,ms:u32,cb:H)->usize;
 pub fn InvalidateRect(h:H,r:*const Rect,erase:i32)->i32;
 pub fn BeginPaint(h:H,ps:*mut usize)->H;
 pub fn EndPaint(h:H,ps:*const usize)->i32;
 pub fn GetClientRect(h:H,r:*mut Rect)->i32;
 pub fn FillRect(dc:H,r:*const Rect,b:H)->i32;
 pub fn DrawTextW(dc:H,text:*const u16,n:i32,r:*mut Rect,flags:u32)->i32;
}
#[link(name="kernel32")]
extern "system"{pub fn GetModuleHandleW(name:*const u16)->H;}
#[link(name="gdi32")]
extern "system"{
 pub fn CreateCompatibleDC(dc:H)->H;
 pub fn CreateCompatibleBitmap(dc:H,w:i32,h:i32)->H;
 pub fn BitBlt(dc:H,x:i32,y:i32,w:i32,h:i32,src:H,sx:i32,sy:i32,op:u32)->i32;
 pub fn DeleteDC(dc:H)->i32;
 pub fn SelectObject(dc:H,o:H)->H;
 pub fn DeleteObject(o:H)->i32;
 fn CreateSolidBrush(color:u32)->H;
 fn CreatePen(style:i32,width:i32,color:u32)->H;
 fn GetStockObject(id:i32)->H;
 fn Ellipse(dc:H,x:i32,y:i32,r:i32,b:i32)->i32;
 fn MoveToEx(dc:H,x:i32,y:i32,p:H)->i32;
 fn LineTo(dc:H,x:i32,y:i32)->i32;
 fn CreateFontW(height:i32,width:i32,esc:i32,angle:i32,weight:i32,italic:u32,underline:u32,strike:u32,charset:u32,out:u32,clip:u32,quality:u32,pitch:u32,name:*const u16)->H;
 fn SetTextColor(dc:H,color:u32)->u32;
 fn SetBkMode(dc:H,mode:i32)->i32;
}
pub fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
fn rgb(c:u32)->u32{c.swap_bytes()>>8}
pub struct Canvas(pub H);
impl Canvas{
 pub fn fill(&self,x:i32,y:i32,w:i32,h:i32,c:u32){unsafe{
  let brush=CreateSolidBrush(rgb(c));
  FillRect(self.0,&Rect{x,y,w:x+w,h:y+h},brush);
  DeleteObject(brush);
 }}
 pub fn text(&self,x:i32,y:i32,w:i32,size:i32,c:u32,s:&str){unsafe{
  let font=CreateFontW(-size,0,0,0,if size>=18{700}else{500},0,0,0,1,0,0,5,0,wide("Microsoft YaHei UI").as_ptr());
  let old=SelectObject(self.0,font);
  SetTextColor(self.0,rgb(c));SetBkMode(self.0,1);
  DrawTextW(self.0,wide(s).as_ptr(),-1,&mut Rect{x,y,w:x+w,h:y+size+10},0x8824);
  SelectObject(self.0,old);DeleteObject(font);
 }}
 pub fn ring(&self,x:i32,y:i32,r:i32,c:u32,solid:bool){unsafe{
  let pen=CreatePen(0,1,rgb(c));
  let brush=if solid{CreateSolidBrush(rgb(c))}else{GetStockObject(5)};
  let a=SelectObject(self.0,pen);let b=SelectObject(self.0,brush);
  Ellipse(self.0,x-r,y-r,x+r+1,y+r+1);
  SelectObject(self.0,a);SelectObject(self.0,b);DeleteObject(pen);
  if solid{DeleteObject(brush);}
 }}
 pub fn line(&self,x:i32,y:i32,a:i32,b:i32,c:u32){unsafe{
  let pen=CreatePen(0,1,rgb(c));let old=SelectObject(self.0,pen);
  MoveToEx(self.0,x,y,std::ptr::null_mut());LineTo(self.0,a,b);
  SelectObject(self.0,old);DeleteObject(pen);
 }}
}
