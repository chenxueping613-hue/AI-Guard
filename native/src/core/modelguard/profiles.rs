//! Opt-in public model and service hints. Do not import login data or persist configuration.
use super::{label, read, Outcome};
use serde_json::Value;
use std::{collections::BTreeSet, path::PathBuf};

fn service(url: &str) -> Option<String> {
    // Never print a path, query string, embedded user info or fragment.
    let (scheme, tail) = url.split_once("://")?;
    let host = tail.split(['/', '?', '#']).next()?;
    let origin = format!("{scheme}://{host}");
    super::provider::endpoint(&origin).ok()?;
    Some(origin)
}
fn hint(lines: &mut BTreeSet<String>, source: &str, key: &str, value: &str) {
    if lines.len() >= 80 {
        return;
    }
    let v = value.trim().trim_matches(['"', '\'']);
    match key {
        "model"
        | "modelName"
        | "ANTHROPIC_MODEL"
        | "ANTHROPIC_DEFAULT_OPUS_MODEL"
        | "ANTHROPIC_DEFAULT_SONNET_MODEL"
        | "ANTHROPIC_DEFAULT_HAIKU_MODEL"
        | "GEMINI_MODEL"
        | "OPENAI_MODEL" => {
            let m = label(Some(v));
            if m != "未标明" {
                lines.insert(format!("{source} · 型号 {m}"));
            }
        }
        "base_url"
        | "baseURL"
        | "apiBase"
        | "OPENAI_BASE_URL"
        | "ANTHROPIC_BASE_URL"
        | "GOOGLE_GEMINI_BASE_URL" => {
            if let Some(u) = service(v) {
                lines.insert(format!("{source} · 服务 {u}"));
            }
        }
        _ => {}
    }
}
fn fields(lines: &mut BTreeSet<String>, source: &str, obj: &Value) {
    if let Some(map) = obj.as_object() {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                hint(lines, source, k, s)
            }
        }
    }
}
fn parse(lines: &mut BTreeSet<String>, source: &str, ext: &str, s: &str) {
    if ext == "json" {
        let Ok(v) = serde_json::from_str::<Value>(s) else {
            return;
        };
        fields(lines, source, &v);
        fields(lines, source, &v["env"]);
        if let Some(s) = v["model"]["name"].as_str() {
            hint(lines, source, "model", s)
        }
        for item in v["models"].as_array().into_iter().flatten().take(40) {
            fields(lines, source, item)
        }
    } else {
        let mut known = true;
        for row in s.lines() {
            let row = row.trim();
            if ext == "toml" && row.starts_with('[') {
                known = row.starts_with("[model_providers.") || row.starts_with("[profiles.");
                continue;
            }
            if !known {
                continue;
            }
            let sep = if ext == "toml" { '=' } else { ':' };
            if let Some((key, value)) = row.trim_start_matches("- ").split_once(sep) {
                hint(
                    lines,
                    source,
                    key.trim(),
                    value.split('#').next().unwrap_or(""),
                );
            }
        }
    }
}
pub fn list() -> Outcome<String> {
    if unsafe { super::IsUserAnAdmin() } != 0 {
        return Err("请在普通权限下查看服务配置".into());
    }
    let root = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("用户目录不可用")?);
    let codex = std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or(root.join(".codex"));
    let mut lines = BTreeSet::new();
    for (source, path) in [
        ("Codex", codex.join("config.toml")),
        ("Claude", root.join(".claude/settings.json")),
        ("Gemini", root.join(".gemini/settings.json")),
        ("Continue", root.join(".continue/config.json")),
        ("Continue", root.join(".continue/config.yaml")),
    ] {
        if let Ok(raw) = read(&path, 1024 * 1024) {
            if let Ok(s) = std::str::from_utf8(&raw) {
                parse(
                    &mut lines,
                    source,
                    path.extension().unwrap().to_str().unwrap(),
                    s.trim_start_matches('\u{feff}'),
                )
            }
        }
    }
    for key in [
        "OPENAI_BASE_URL",
        "ANTHROPIC_BASE_URL",
        "GOOGLE_GEMINI_BASE_URL",
        "GEMINI_MODEL",
        "OPENAI_MODEL",
        "ANTHROPIC_MODEL",
    ] {
        if let Ok(value) = std::env::var(key) {
            hint(&mut lines, "环境变量", key, &value)
        }
    }
    if lines.is_empty() {
        return Ok("未找到可显示的服务或型号，可在主动检测时手动指定。".into());
    }
    Ok(format!(
        "仅供核对，服务地址已省略路径。未发起请求。 \n{}",
        lines.into_iter().collect::<Vec<_>>().join("\n")
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allowlisted_config_fields_only() {
        let mut lines = BTreeSet::new();
        parse(&mut lines,"A","toml","model='fixture'\n[model_providers.demo]\nbase_url=\"https://demo.test/private?secret=HIDE\"\n[other]\nmodel='HIDE'");
        parse(
            &mut lines,
            "B",
            "json",
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://bad:HIDE@demo.test","ANTHROPIC_MODEL":"demo","ANTHROPIC_API_KEY":"HIDE"}}"#,
        );
        parse(
            &mut lines,
            "C",
            "yaml",
            "- model: third\n  apiBase: http://localhost:1234/v1\n  apiKey: HIDE",
        );
        assert_eq!(lines.len(), 5);
        assert!(lines.contains("A · 服务 https://demo.test"));
        assert!(!lines
            .iter()
            .any(|s| s.contains("HIDE") || s.contains("private")));
    }
}
