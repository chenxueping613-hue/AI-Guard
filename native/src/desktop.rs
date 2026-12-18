use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{env,io::{BufRead,BufReader,Write},os::windows::process::CommandExt,process::{Command,Stdio}};
use tao::{dpi::LogicalSize,event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoopBuilder},window::WindowBuilder};
use wry::WebViewBuilder;

enum Msg { Ui(String), Snapshot(String), End(bool) }

pub fn report(reason:&str) {
    #[link(name="user32")]
    extern "system" {fn MessageBoxW(h:usize,body:*const u16,title:*const u16,flags:u32)->i32;}
    let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    unsafe {MessageBoxW(0,wide(reason).as_ptr(),wide("AI Guard").as_ptr(),16);}
}

fn html() -> String {
    include_str!("../../panel.html")
        .replace("/*STYLE*/",concat!(include_str!("../../panel.css"),include_str!("../../radar.css")))
        .replace("/*CODE*/",concat!(include_str!("../../panel.js"),include_str!("../../radar.js")))
        .replace("FONT_normal",&STANDARD.encode(include_bytes!("../../assets/barlow-condensed-latin-700-normal.woff2")))
        .replace("FONT_italic",&STANDARD.encode(include_bytes!("../../assets/barlow-condensed-latin-700-italic.woff2")))
        .replace("/*VENDOR*/",include_str!("../../assets/visuals.js"))
}

const BRIDGE:&str=r#"
(()=>{ const command=(action,arg=null)=>window.ipc.postMessage(JSON.stringify([action,arg]));
window.pywebview={api:{command}};
document.addEventListener('mousedown',e=>{
 if(e.button===0 && e.target.closest('.drag')) command(e.detail===2?'maximize':'drag');
});
window.addEventListener('load',()=>command('ready'));})();
"#;

pub fn run()->Result<(),Box<dyn std::error::Error>> {
    let exe=env::current_exe()?;
    let root=exe.ancestors().nth(4).ok_or("无法定位 AI Guard 目录")?;
    if !root.join("shell_ui.py").is_file() || !exe.with_file_name("guard_core.dll").is_file(){
        return Err("请从项目 native/target/release 目录运行完整构建。".into())
    }
    let python=[root.join(".venv/Scripts/python.exe"),root.join("../env/Scripts/python.exe")]
        .into_iter().find(|path|path.is_file()).ok_or("未找到 AI Guard 的 Python 兼容环境")?;
    let verify=env::args().any(|s|s=="--verify-ui");
    let trace=move |state:&str| if verify {
        if let Ok(mut file)=std::fs::OpenOptions::new().create(true).append(true).open(env::current_exe().unwrap().with_file_name("verify.log")){
            let _=writeln!(file,"{state}");
        }
    };
    trace("start");
    let events=EventLoopBuilder::<Msg>::with_user_event().build();
    let window=WindowBuilder::new().with_title("AI Guard").with_decorations(false)
        .with_inner_size(LogicalSize::new(1380.,900.)).with_min_inner_size(LogicalSize::new(1050.,710.))
        .build(&events)?;
    let ui=events.create_proxy();
    let first=std::cell::Cell::new(true);
    let view=WebViewBuilder::new().with_incognito(true)
        .with_navigation_handler(move |url| {
            trace(&url.chars().take(18).collect::<String>());
            first.replace(false) && (url=="about:blank" || url.starts_with("data:text/html"))
        })
        .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req|{let _=ui.send_event(Msg::Ui(req.into_body()));})
        .with_html(html().replace("<script>",&format!("<script>{BRIDGE}</script><script>"))).build(&window)?;
    trace("webview");
    let mut child=Command::new(python)
        .args(["-B","-u","shell_ui.py","--native-worker"]).arg(&exe)
        .current_dir(&root).creation_flags(0x08000000)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input=child.stdin.take();
    let output=child.stdout.take().unwrap();
    let proxy=events.create_proxy();
    std::thread::spawn(move||{
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if proxy.send_event(Msg::Snapshot(line)).is_err(){break}
        }
        let _=proxy.send_event(Msg::End(child.wait().is_ok_and(|s|s.success())));
    });
    let mut ready=false;
    if verify {
        let timeout=events.create_proxy();
        std::thread::spawn(move||{
            std::thread::sleep(std::time::Duration::from_secs(32));
            let _=timeout.send_event(Msg::Ui(r#"["failed",null]"#.into()));
        });
    }
    let mut pending=None;
    let mut passed=false;
    events.run(move|event,_,flow|{
        *flow=ControlFlow::Wait;
        match event {
            Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>{input.take();}
            Event::UserEvent(Msg::End(ok))=>{
                if verify && (!ok || !passed) {std::process::exit(1);}
                if !ok {report("后台服务异常退出，请检查本地运行环境。");}
                *flow=ControlFlow::Exit;
            }
            Event::UserEvent(Msg::Ui(line))=>{
                let Ok((action,_))=serde_json::from_str::<(String,Value)>(&line) else{return};
                trace(&action);
                match action.as_str(){
                    "ready"=>{
                        ready=true;
                        if verify {let _=view.evaluate_script(include_str!("verify.js"));}
                    }
                    "verified" if verify=>{passed=true;input.take();}
                    "failed" if verify=>{input.take();}
                    "drag"=>{let _=window.drag_window();}
                    "minimize"=>window.set_minimized(true),
                    "maximize"=>window.set_maximized(!window.is_maximized()),
                    "close"=>{input.take();}
                    _=>if let Some(pipe)=input.as_mut(){
                        if writeln!(pipe,"{line}").is_err(){input.take();}
                    }
                }
            }
            Event::UserEvent(Msg::Snapshot(line))=>match line.as_str(){
                "show"=>{window.set_visible(true);window.set_focus();}
                "hide"=>window.set_visible(false),
                _=>if let Ok(value@Value::Object(_))=serde_json::from_str(&line){trace(value["page"].as_str().unwrap_or("?"));pending=Some(value)}
            }
            _=>{}
        }
        if ready {
            if let Some(data)=pending.take(){
                let _=view.evaluate_script(&format!("window.refresh({data})"));
            }
        }
    })
}
