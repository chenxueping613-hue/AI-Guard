use super::{input, label, local, probes::Probe, wire::Reply, Outcome};
use crate::download::model_http::exchange;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Target {
    pub kind: String,
    pub model: String,
    pub base: String,
    pub effort: String,
    pub stream: bool,
    pub key_var: String,
}
pub(super) struct Endpoint {
    host: String,
    port: u16,
    tls: bool,
    root: String,
}
pub(super) fn endpoint(url: &str) -> Outcome<Endpoint> {
    let tls = url.starts_with("https://");
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("需要 HTTPS 地址或本机回环地址")?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = authority
        .split_once(':')
        .unwrap_or((authority, if tls { "443" } else { "80" }));
    let host = if host == "localhost" {
        "127.0.0.1"
    } else {
        host
    };
    if (!tls && host != "127.0.0.1")
        || host.is_empty()
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || path.len() > 500
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b))
        || path.contains("..")
    {
        return Err("地址无效，仅支持 HTTPS 或本机 HTTP，不允许查询参数、用户名和密码".into());
    }
    let port = port.parse::<u16>()?;
    if port == 0 {
        return Err("端口不能为 0".into());
    }
    Ok(Endpoint {
        host: host.into(),
        port,
        tls,
        root: path.trim_matches('/').to_owned(),
    })
}
fn cli(kind: &str) -> bool {
    matches!(kind, "codex" | "claude" | "gemini-cli" | "cli")
}
impl Target {
    pub fn validate(&self) -> Outcome<()> {
        if label(Some(&self.model)) == "未标明"
            || self.model.starts_with('-')
            || self.model.contains("..")
            || self.model.contains("//")
        {
            return Err("模型标识无效".into());
        }
        if !matches!(
            self.effort.as_str(),
            "" | "low" | "medium" | "high" | "xhigh"
        ) {
            return Err("推理档位无效".into());
        }
        if cli(&self.kind) {
            let p = Path::new(&self.base);
            if !p.is_absolute()
                || !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                || !local(p)?.is_file()
            {
                return Err("请指定可信 CLI 的绝对 EXE 路径".into());
            }
            if unsafe { super::IsUserAnAdmin() } != 0 {
                return Err("请在普通权限窗口运行 CLI 测试".into());
            }
        } else {
            if !matches!(
                self.kind.as_str(),
                "chat" | "responses" | "anthropic" | "gemini"
            ) {
                return Err("接口类型无效".into());
            }
            endpoint(&self.base)?;
            if !self.key_var.is_empty()
                && (!self.key_var.ends_with("_API_KEY")
                    || self.key_var.len() > 80
                    || !self
                        .key_var
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c == b'_' || c.is_ascii_digit()))
            {
                return Err("只接受以 _API_KEY 结尾的环境变量名，请勿输入密钥值".into());
            }
        }
        Ok(())
    }
    pub fn api(&self) -> bool {
        !cli(&self.kind)
    }
    pub fn ask() -> Outcome<Self> {
        let kind = input(
            "接口 chat / responses / anthropic / gemini 或 codex / claude / gemini-cli / cli > ",
        )?;
        let base = input(if cli(&kind) {
            "可信本机 CLI 的完整 EXE 路径 > "
        } else {
            "完整 API 基址，含版本，例如 https://api.openai.com/v1 > "
        })?;
        let model = input("模型名 > ")?;
        let key_var = if cli(&kind) {
            String::new()
        } else {
            input("API Key 环境变量名，如 OPENAI_API_KEY。无需鉴权回车，勿填密钥 > ")?
        };
        let effort = if matches!(kind.as_str(), "chat" | "responses" | "codex" | "anthropic") {
            input("推理档位 low / medium / high / xhigh，回车使用默认 > ")?
        } else {
            String::new()
        };
        let stream = !cli(&kind) && input("采集流式节拍？按回车开启，输入 n 关闭 > ")? != "n";
        let target = Self {
            kind,
            base,
            model,
            key_var,
            effort,
            stream,
        };
        target.validate()?;
        Ok(target)
    }
    pub fn invoke(&self, q: &Probe) -> Outcome<Reply> {
        if !self.api() {
            return self.cli_call(q);
        }
        let ep = endpoint(&self.base)?;
        let mut headers = String::from("Content-Type: application/json; charset=utf-8\r\n");
        if self.kind == "anthropic" {
            headers += "anthropic-version: 2023-06-01\r\n"
        }
        if !self.key_var.is_empty() {
            let key = std::env::var(&self.key_var).map_err(|_| "未设置指定的密钥环境变量")?;
            if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
                return Err("环境变量格式无效".into());
            }
            headers += match self.kind.as_str() {
                "gemini" => "x-goog-api-key: ",
                "anthropic" => "x-api-key: ",
                _ => "Authorization: Bearer ",
            };
            headers += &key;
            headers += "\r\n";
        }
        let (route, body) = self.payload(q);
        let path = if ep.root.is_empty() {
            format!("/{route}")
        } else {
            format!("/{}/{route}", ep.root)
        };
        let mut reply = Reply::default();
        let ms = exchange(
            &ep.host,
            ep.port,
            ep.tls,
            &path,
            &headers,
            Some(&serde_json::to_vec(&body)?),
            |chunk, ms| reply.feed(chunk, ms),
        )?;
        reply.finish(ms)
    }
    fn payload(&self, q: &Probe) -> (String, Value) {
        let lp = q.suite == "logprob";
        let stream = self.stream && !lp && q.suite != "tokenizer";
        let messages = json!([{"role":"user","content":q.prompt}]);
        let effort = !self.effort.is_empty() && q.suite == "reasoning";
        match self.kind.as_str() {
            "anthropic" => {
                let mut body = json!({"model":self.model,"messages":messages,"max_tokens":q.limit,"stream":stream});
                if effort {
                    let n = match self.effort.as_str() {
                        "low" => 1024,
                        "medium" => 2048,
                        "high" => 4096,
                        _ => 8192,
                    };
                    body["thinking"] = json!({"type":"enabled","budget_tokens":n});
                    body["max_tokens"] = json!(n + q.limit);
                }
                ("messages".into(), body)
            }
            "gemini" => {
                let name = self.model.strip_prefix("models/").unwrap_or(&self.model);
                let method = if stream {
                    "streamGenerateContent?alt=sse"
                } else {
                    "generateContent"
                };
                (
                    format!("models/{name}:{method}"),
                    json!({"contents":[{"role":"user","parts":[{"text":q.prompt}]}],"generationConfig":{"maxOutputTokens":q.limit}}),
                )
            }
            "responses" => {
                let mut body = json!({"model":self.model,"input":q.prompt,"max_output_tokens":q.limit.max(16),"stream":stream,"store":false});
                if effort {
                    body["reasoning"] = json!({"effort":self.effort})
                }
                ("responses".into(), body)
            }
            _ => {
                let mut v = json!({"model":self.model,"messages":messages,"stream":stream});
                let modern = ["gpt-5", "gpt-6", "o1", "o3", "o4", "codex"]
                    .iter()
                    .any(|s| self.model.contains(s));
                v[if modern {
                    "max_completion_tokens"
                } else {
                    "max_tokens"
                }] = json!(q.limit);
                if stream {
                    v["stream_options"] = json!({"include_usage":true})
                }
                if lp {
                    v["logprobs"] = json!(true);
                    v["top_logprobs"] = json!(5);
                    v["temperature"] = json!(0)
                }
                if q.suite == "fingerprint" && !modern {
                    v["temperature"] = json!(1)
                }
                if effort {
                    v["reasoning_effort"] = json!(self.effort)
                }
                ("chat/completions".into(), v)
            }
        }
    }
    fn cli_call(&self, q: &Probe) -> Outcome<Reply> {
        let mut cmd = Command::new(&self.base);
        match self.kind.as_str() {
            "codex" => {
                cmd.args([
                    "exec",
                    "--json",
                    "--skip-git-repo-check",
                    "--sandbox",
                    "read-only",
                    "-m",
                    &self.model,
                ]);
                if !self.effort.is_empty() {
                    cmd.args(["-c", &format!("model_reasoning_effort=\"{}\"", self.effort)]);
                }
                cmd.arg("-");
            }
            "claude" => {
                cmd.args([
                    "-p",
                    "--output-format",
                    "json",
                    "--tools",
                    "",
                    "--model",
                    &self.model,
                ]);
            }
            "gemini-cli" => {
                cmd.args(["--output-format", "json", "-m", &self.model]);
            }
            _ => {}
        }
        let now = Instant::now();
        let mut child = cmd
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let prompt = q.prompt.clone();
        thread::spawn(move || {
            let _ = input.write_all(prompt.as_bytes());
        });
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut data = Vec::new();
            let result = output.take(2097153).read_to_end(&mut data).map(|_| data);
            let _ = tx.send(result);
        });
        while child.try_wait()?.is_none() {
            if now.elapsed().as_secs() > 120 {
                let _ = child.kill();
                let _ = child.wait();
                return Err("CLI 超时".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        if !child.wait()?.success() {
            return Err("CLI 调用失败".into());
        }
        let raw = rx.recv_timeout(Duration::from_secs(2))??;
        if raw.len() > 2097152 {
            return Err("CLI 响应过大".into());
        }
        parse_cli(
            &self.kind,
            std::str::from_utf8(&raw)?,
            now.elapsed().as_secs_f64() * 1000.,
        )
    }
}
fn parse_cli(kind: &str, s: &str, ms: f64) -> Outcome<Reply> {
    let mut r = Reply::default();
    r.ms = ms;
    if kind == "codex" {
        for line in s.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                r.absorb(&v, ms)?;
            }
        }
    } else if kind == "cli" {
        r.text = s.trim().into();
    } else {
        r.absorb(
            &serde_json::from_str(s).map_err(|_| "CLI 响应格式无效")?,
            ms,
        )?
    }
    r.first = None;
    if r.text.is_empty() {
        return Err("CLI 没有返回文本".into());
    }
    Ok(r)
}
pub fn discover(network: bool) -> Outcome<String> {
    let mut lines = vec![];
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let codex = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or(profile.join(".codex"));
        for (name, p) in [
            ("Codex", codex.join("config.toml")),
            ("Claude", profile.join(".claude/settings.json")),
            ("Gemini", profile.join(".gemini/settings.json")),
            ("Continue", profile.join(".continue/config.json")),
            ("Continue YAML", profile.join(".continue/config.yaml")),
            ("CC-Switch", profile.join(".cc-switch/cc-switch.db")),
        ] {
            if local(&p).is_ok() {
                lines.push(format!("{name} · 存在配置（未读取内容）"))
            }
        }
    }
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "OPENAI_BASE_URL",
        "ANTHROPIC_BASE_URL",
    ] {
        if std::env::vars_os().any(|(k, _)| k == key) {
            lines.push(format!("{key} · 已设置"))
        }
    }
    for name in ["codex", "claude", "gemini"] {
        if let Some(path) = std::env::var_os("PATH").and_then(|v| {
            std::env::split_paths(&v)
                .map(|d| d.join(format!("{name}.exe")))
                .find(|p| p.is_absolute() && local(p).is_ok() && p.is_file())
        }) {
            lines.push(format!("{name} · {}", path.display()))
        }
    }
    if network {
        for (name, port, path) in [
            ("Ollama", 11434, "/api/tags"),
            ("LM Studio", 1234, "/v1/models"),
        ] {
            let mut buf = Vec::new();
            if exchange("127.0.0.1", port, false, path, "", None, |s, _| {
                buf.extend_from_slice(s);
                Ok(())
            })
            .is_err()
            {
                lines.push(format!("{name} · 未响应"));
                continue;
            }
            if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                for m in v["data"]
                    .as_array()
                    .or(v["models"].as_array())
                    .into_iter()
                    .flatten()
                    .take(40)
                {
                    lines.push(format!(
                        "{name} · http://127.0.0.1:{port}/v1 · {}",
                        label(m["id"].as_str().or(m["name"].as_str()))
                    ))
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push("未发现已知客户端或配置，可手动指定接口。".into())
    }
    Ok(lines.join("\n"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        for url in [
            "http://remote.test",
            "https://user:pwd@host",
            "https://server/a?key=x",
            "https://host/\n",
            "http://127.0.0.1.example",
        ] {
            assert!(endpoint(url).is_err())
        }
        assert!(endpoint("https://test.test/v1").is_ok());
        assert!(endpoint("http://localhost:1234/v1").is_ok())
    }
    #[test]
    fn cli_formats() {
        let r=parse_cli("codex","{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"ok\"}}\n{\"usage\":{\"output_tokens\":2}}",300.).unwrap();
        assert_eq!(r.text, "ok");
        assert_eq!(r.output, Some(2));
        assert_eq!(
            parse_cli("claude", r#"{"result":"pass"}"#, 10.)
                .unwrap()
                .text,
            "pass"
        );
        assert_eq!(
            parse_cli("gemini-cli", r#"{"response":"hi"}"#, 2.)
                .unwrap()
                .text,
            "hi"
        );
    }
}
