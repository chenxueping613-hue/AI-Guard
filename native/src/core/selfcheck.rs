//! One process verifies both network access and file boundaries. No account required.
use std::{env,fs,io::{self,Read,Write},net::{TcpStream,ToSocketAddrs},path::Path,time::Duration};
use serde_json::json;
const MARKER:&[u8]=b"AI Guard synthetic fixture v1";
fn http(ip:std::net::Ipv4Addr)->io::Result<bool>{
    let host="www.msftconnecttest.com";
    let addr=std::net::SocketAddr::from((ip,80));
    let timeout=Duration::from_secs(6);
    let mut s=TcpStream::connect_timeout(&addr,timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    write!(s,"GET /connecttest.txt HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")?;
    let mut body=Vec::new();
    s.take(8192).read_to_end(&mut body)?;
    let text=String::from_utf8_lossy(&body);
    Ok(text.lines().next().is_some_and(|l|l.split_whitespace().nth(1)==Some("200"))
        && text.contains("Microsoft Connect Test"))
}
fn code<T>(r:io::Result<T>)->i32{
    r.err().map_or(0,|e|e.raw_os_error().unwrap_or(-1))
}
fn checks(dir:&Path)->[i32;3]{
    let list=code(fs::read_dir(dir));
    let read=code(fs::read(dir.join("sample.txt")).and_then(|bytes|
        if bytes==MARKER{Ok(())}else{Err(io::ErrorKind::InvalidData.into())}));
    let write=code(fs::File::create_new(dir.join("write-check.txt")).and_then(|mut f|f.write_all(MARKER)));
    [list,read,write]
}
pub fn worker()->io::Result<()>{
    let root=env::current_dir()?;
    if root.file_name().and_then(|n|n.to_str())!=Some("container") || fs::read("input/sample.txt")?!=MARKER{
        return Err(io::ErrorKind::InvalidInput.into())
    }
    let ip=env::args().nth(2).and_then(|s|s.parse().ok()).ok_or(io::ErrorKind::InvalidInput)?;
    let network=if env::args().nth(3).as_deref()==Some("online"){
        ("www.msftconnecttest.com",80).to_socket_addrs().and_then(|a|{
            let mut last=Ok(false);
            for addr in a.filter(|a|a.is_ipv4()).take(3){
                if let std::net::IpAddr::V4(ip)=addr.ip(){last=http(ip);if matches!(last,Ok(true)){break}}
            }
            last
        })
    }else{http(ip)};
    let code_net=network.as_ref().err().and_then(io::Error::raw_os_error);
    let allowed=checks(Path::new("input"));
    let outside=checks(&root.parent().unwrap().join("outside"));
    println!("{}",json!({"http_200_and_expected_body":matches!(network,Ok(true)),
        "network_code":code_net,"network_error":network.err().map(|e|e.to_string()),"operations":["list","read","create"],
        "allowed":allowed,"outside":outside,"pid":std::process::id()}));
    Ok(())
}
pub fn run(folder:&str,online:bool)->Result<(),Box<dyn std::error::Error>>{
    let addr=("www.msftconnecttest.com",80).to_socket_addrs()?.find(|a|a.is_ipv4()).ok_or("No public test IPv4 address")?;
    fs::create_dir(folder)?;
    let root=env::current_dir()?.join(folder);
    let outside=root.join("outside");
    fs::create_dir(&outside)?;
    let sample=outside.join("sample.txt");
    fs::File::create_new(&sample)?.write_all(MARKER)?;
    if fs::read(&sample)?!=MARKER{return Err("baseline failed".into())}
    let boxdir=root.join("container");
    let mut args=vec![boxdir.display().to_string()];
    if online{args.push("--internet".into())}
    args.extend(["--input".into(),sample.display().to_string(),env::current_exe()?.display().to_string(),"--fixture-worker".into(),addr.ip().to_string(),if online{"online".into()}else{"offline".into()}]);
    if super::isolate::run(args)?!=0{return Err("隔离进程启动或样本读取失败".into())}
    let mut report:serde_json::Value=serde_json::from_reader(fs::File::open(boxdir.join("stdout.log"))?)?;
    let files=report["allowed"]==json!([0,0,0]) && report["outside"]==json!([5,5,5])
        && !outside.join("write-check.txt").try_exists()? && fs::read(&sample)?==MARKER;
    let net=if online{report["http_200_and_expected_body"]==true}else{
        report["http_200_and_expected_body"]==false && report["network_code"]==10013};
    report["internet_requested"]=json!(online);
    report["files_pass"]=json!(files);
    report["network_pass"]=json!(net);
    let output=serde_json::to_string_pretty(&report)?;
    fs::File::create_new(root.join("verification.json"))?.write_all(output.as_bytes())?;
    println!("{output}");
    if !files || !net{return Err("未能确认全部隔离条件，请查看 verification.json".into())}
    Ok(())
}
