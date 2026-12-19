use std::net::{IpAddr,SocketAddr};

#[derive(Default)]
pub struct Snapshot {
    entries: Vec<(String,u32,String,u16,Option<(u64,u64)>)>,
    available: bool,
    omitted: usize,
}
impl Snapshot {
    pub fn begin(&mut self,available:bool){
        self.entries.clear();
        self.omitted=0;
        self.available=available;
    }
    pub fn add(&mut self,tool:&str,pid:u32,ip:&str,port:u16)->Option<usize>{
        if self.entries.len()>=2048 {self.omitted+=1;return None}
        self.entries.push((tool.into(),pid,ip.into(),port,None));
        Some(self.entries.len()-1)
    }
    pub fn measured(&mut self,slot:Option<usize>,up:u64,down:u64){
        if let Some(i)=slot {self.entries[i].4=Some((up,down))}
    }
    pub fn print(&self){
        if !self.available {println!("TCP 表不可用，无法判断当前连接");return}
        if self.entries.is_empty(){println!("最近采样未见已建立的 TCP 连接");return}
        println!("最近采样 · 远端地址 · 两次采样间增量（字节）");
        for (name,pid,ip,port,traffic) in &self.entries{
            println!("{name} PID {pid} · {}",describe(ip,*port,*traffic))
        }
        if self.omitted>0{println!("另有 {} 条未显示",self.omitted)}
    }
}
fn describe(ip:&str,port:u16,traffic:Option<(u64,u64)>)->String{
    let remote=ip.parse::<IpAddr>().map(|v|SocketAddr::new(v,port).to_string())
        .unwrap_or_else(|_|format!("{ip}:{port}"));
    let volume=traffic.map_or_else(||"流量未知".into(),|(tx,rx)|format!("发送 {tx} B · 接收 {rx} B"));
    format!("{remote} · {volume}")
}
#[test]fn address_and_volume(){
    assert_eq!(describe("::1",443,None),"[::1]:443 · 流量未知");
    assert_eq!(describe("192.0.2.1",80,Some((0,123))),"192.0.2.1:80 · 发送 0 B · 接收 123 B");
    let mut s=Snapshot::default();
    s.add("test",1,"::1",443);
    s.begin(false);
    assert!(s.entries.is_empty());
}
