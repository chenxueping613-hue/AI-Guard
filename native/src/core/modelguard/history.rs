//! Independent local records. The optional SQLite reader is only used for explicit legacy imports.
use super::{engine, input, local, metrics, read, report, Outcome};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}
pub fn directory() -> Outcome<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("本地数据目录不可用")?;
    let root = local(Path::new(&base))?;
    let path = root.join("AI-Guard-ModelChecks");
    if path.try_exists()? {
        local(&path)?;
    }
    Ok(path)
}
pub fn records() -> Outcome<Vec<(u64, PathBuf)>> {
    let d = directory()?;
    if !d.try_exists()? {
        return Ok(vec![]);
    }
    let mut files = vec![];
    for item in fs::read_dir(d)?.take(20000) {
        let f = item?;
        if !f.file_type()?.is_file() {
            continue;
        }
        let path = f.path();
        if path.extension().is_none_or(|v| v != "json") {
            continue;
        }
        if let Some(id) = path
            .file_stem()
            .and_then(|n| n.to_str())
            .and_then(|s| s.strip_prefix("run-"))
            .and_then(|n| n.parse::<u64>().ok())
        {
            files.push((id, path))
        }
    }
    files.sort_unstable();
    Ok(files)
}
pub fn latest() -> Outcome<Option<(u64, PathBuf)>> {
    Ok(records()?.pop())
}
pub fn load(path: &Path) -> Outcome<Value> {
    let raw = read(path, 2097152)?;
    report::parse(&raw)?;
    Ok(serde_json::from_slice(
        raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw),
    )?)
}
pub fn save(v: &Value) -> Outcome<PathBuf> {
    let d = directory()?;
    if !d.try_exists()? {
        fs::create_dir(&d)?
    }
    let id = stamp();
    let path = d.join(format!("run-{id}.json"));
    let stage = d.join(format!(".{id}.part"));
    let mut file = fs::File::create_new(&stage)?;
    let result = (|| -> Outcome<()> {
        file.write_all(&serde_json::to_vec_pretty(v)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&stage, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&stage);
    }
    result?;
    Ok(path)
}
pub fn pick(prompt: &str) -> Outcome<Option<PathBuf>> {
    let list = records()?;
    for (i, (id, p)) in list.iter().rev().take(10).enumerate() {
        if let Ok(v) = load(p) {
            println!(
                "  {} · {id} · {} · {} · {}",
                i + 1,
                super::label(v["target"]["model"].as_str()),
                v["overall_score"]
                    .as_f64()
                    .map(|n| format!("{n:.1} 分"))
                    .unwrap_or_else(|| super::label(v["verdict"].as_str())),
                super::label(v["mode"].as_str())
            )
        }
    }
    let v = input(prompt)?;
    if v.is_empty() {
        return Ok(None);
    }
    if let Ok(i) = v.parse::<usize>() {
        let item = list
            .iter()
            .rev()
            .take(10)
            .nth(i.checked_sub(1).ok_or("序号无效")?)
            .ok_or("序号无效")?;
        return Ok(Some(item.1.clone()));
    }
    Ok(Some(v.into()))
}
pub fn compare(a: &Path, b: &Path) -> Outcome<String> {
    let a = load(a)?;
    let b = load(b)?;
    if a["engine"] == "guard-audit-1" || b["engine"] == "guard-audit-1" {
        return Ok(format!(
            "A {}\nB {}\n统计报告仅并列显示，正式检验请用 KBF 或 DFA 的对照检测。",
            report::parse(&serde_json::to_vec(&a)?)?.summary,
            report::parse(&serde_json::to_vec(&b)?)?.summary
        ));
    }
    let mut text = String::new();
    if a["mode"] != b["mode"] || a["seed"] != b["seed"] || a["engine"] != b["engine"] {
        text += "参数、题目或引擎不同，结果仅供参考。\n"
    }
    let name = |v: &Value| super::label(v["target"]["model"].as_str());
    text += &format!(
        "参考 A {} · 待测 B {}\n{}",
        name(&a),
        name(&b),
        engine::diff_summary(&metrics::compare(&b, &a))
    );
    Ok(text)
}
pub fn browse() -> Outcome<String> {
    let a = pick("选择报告序号或 JSON 路径，回车返回 > ")?.ok_or("未选报告")?;
    let v = load(&a)?;
    let mut s = report::parse(&serde_json::to_vec(&v)?)?.summary;
    println!("{s}\n{}", a.display());
    match input("输入 ab 对比，md 导出摘要，其他返回 > ")?.as_str() {
        "ab" => {
            let b = pick("选择待测 B 报告 > ")?.ok_or("未选报告")?;
            s = compare(&a, &b)?
        }
        "md" => {
            let folder = directory()?;
            if !folder.try_exists()? {
                fs::create_dir(&folder)?;
            }
            let out = folder.join(format!("summary-{}.md", stamp()));
            let mut file = fs::File::create_new(&out)?;
            writeln!(file, "# AI Guard · 模型体检\n\n```text\n{s}\n```")?;
            s = format!("已保存 {}", out.display());
        }
        _ => s.clear(),
    }
    Ok(s)
}
pub fn manual_suite() -> Outcome<String> {
    let seed = stamp();
    let mut answers = std::collections::BTreeMap::new();
    let mut jobs = vec![];
    for job in super::probes::plan("deep", seed, false, false) {
        if matches!(
            job.id.as_str(),
            "classic_1" | "classic_2" | "dynamic_1" | "random_1" | "random_2"
        ) {
            continue;
        }
        println!("\n【{}】\n{}\n", job.id, job.prompt);
        let answer = input("粘贴单行回答，或输入 @本地文本路径读取多行回答；回车跳过，q 结束 > ")?;
        if answer == "q" {
            break;
        }
        if answer.is_empty() {
            continue;
        }
        let text = if let Some(path) = answer.strip_prefix('@') {
            String::from_utf8(read(Path::new(path.trim_matches('"')), 131072)?)?
        } else {
            answer
        };
        answers.insert(job.id.clone(), text);
        jobs.push(job);
    }
    if jobs.is_empty() {
        return Ok("未收到回答".into());
    }
    let mut v = engine::run("manual", "manual", "manual", seed, &jobs, None, |q| {
        let mut r = super::wire::Reply::default();
        r.text = answers.remove(&q.id).unwrap();
        Ok(r)
    })?;
    if jobs.len() < 9 {
        v["verdict"] = json!("PARTIAL");
        v["incomplete"] = json!(true)
    }
    publish(&v)
}
pub fn publish(v: &Value) -> Outcome<String> {
    let details = report::parse(&serde_json::to_vec(v)?)?.summary;
    let path = save(v)?;
    Ok(format!("{details}\n报告 · {}", path.display()))
}
