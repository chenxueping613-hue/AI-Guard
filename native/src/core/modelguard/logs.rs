//! Opt-in, bounded JSONL metadata scan. Never print raw records or retain messages.
use super::{label, local, Outcome};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

const MIB: u64 = 1024 * 1024;
const MAX_FILES: usize = 64;
const MAX_ROWS: usize = 20000;

#[derive(Default)]
struct Group {
    samples: Vec<u64>,
    zeros: usize,
    missing: usize,
    claude: usize,
    limited: usize,
    thinking: usize,
    output: Vec<u64>,
}
impl Group {
    fn describe(&self) -> String {
        if self.claude != 0 {
            let warn = if self.claude >= 10 && self.limited * 100 >= 15 * self.claude {
                " · 建议核查输出上限"
            } else {
                ""
            };
            let mut values = self.output.clone();
            values.sort_unstable();
            let percentile = if values.is_empty() {
                "未提供输出用量".into()
            } else {
                format!(
                    "输出 P50 {} / P90 {}",
                    values[values.len() / 2],
                    values[values.len() * 9 / 10]
                )
            };
            return format!(
                "回复 {} · 达到 max_tokens 上限 {} 次{warn} · 包含思考块 {} · {percentile}",
                self.claude, self.limited, self.thinking
            );
        }
        let n = self.samples.len();
        let mut notes = vec![];
        let count = n + self.zeros;
        let mut text = format!(
            "推理非零 {n} · 明确为零 {} · 未提供 {}",
            self.zeros, self.missing
        );
        if count < 5 {
            notes.push("有效样本不足".to_owned())
        }
        if count >= 6 && self.zeros * 2 >= count {
            notes.push("至少半数明确为零".to_owned())
        }
        if n > 0 {
            let mut ordered = self.samples.clone();
            ordered.sort_unstable();
            let p90 = ordered[n * 9 / 10];
            text += &format!(" · P50 {} / P90 {p90}", ordered[n / 2]);
            let hits = ordered
                .iter()
                .filter(|x| matches!(**x, 516 | 1034 | 1552 | 2070))
                .count();
            let mut freq = BTreeMap::new();
            for v in &ordered {
                *freq.entry(v).or_insert(0usize) += 1;
            }
            if n >= 5 && hits * 100 >= 15 * n {
                notes.push(format!("边界值集中 {hits}/{n}"))
            }
            if let Some((v, c)) = freq.into_iter().max_by_key(|x| x.1) {
                if c >= 5 && c * 4 >= n {
                    notes.push(format!("{v} 重复 {c} 次"))
                }
            }
            let mean = |v: &[u64]| v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
            if n >= 5 && mean(&ordered) < 180. && p90 < 420 {
                notes.push("非零推理用量偏低".to_owned())
            }
            if n >= 12 {
                let (old, new) = self.samples.split_at(n - (n / 4).max(4));
                let change = mean(new) / mean(old) - 1.;
                if change <= -0.35 {
                    notes.push(format!("近期非零推理均值下降 {:.0}%", -change * 100.))
                }
            }
        }
        if !notes.is_empty() {
            text += "\n    观察项 · ";
            text += &notes.join(" · ")
        }
        text
    }
}

#[derive(Default)]
struct Scan {
    groups: BTreeMap<String, Group>,
    seen: BTreeMap<String, bool>,
    rows: usize,
    skipped: usize,
    files: usize,
    partial: bool,
}
impl Scan {
    fn row(&mut self, d: &Value, model: &mut String) {
        let p = &d["payload"];
        if d["type"] == "turn_context" || p["type"] == "turn_context" {
            let m = label(p["model"].as_str().or(d["model"].as_str()));
            let effort = label(p["effort"].as_str().or(p["reasoning_effort"].as_str()));
            *model = format!("Codex · {m} · {effort}");
            return;
        }
        let msg = &d["message"];
        let claude = msg["role"] == "assistant";
        let key = if claude {
            if msg["stop_reason"].as_str().is_none() && !msg["usage"]["output_tokens"].is_u64() {
                return;
            }
            if let Some(id) = msg["id"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() < 160)
            {
                if let Some(limited) = self.seen.get_mut(id) {
                    if !*limited && msg["stop_reason"] == "max_tokens" {
                        if let Some(g) = self
                            .groups
                            .get_mut(&format!("Claude · {}", label(msg["model"].as_str())))
                        {
                            g.limited += 1;
                            *limited = true;
                        }
                    }
                    return;
                }
                if self.seen.len() >= MAX_ROWS {
                    self.partial = true;
                    return;
                }
                self.seen
                    .insert(id.to_owned(), msg["stop_reason"] == "max_tokens");
            }
            format!("Claude · {}", label(msg["model"].as_str()))
        } else {
            model.clone()
        };
        let u = if p["type"] == "token_count" || d["type"] == "token_count" {
            p["info"]
                .get("last_token_usage")
                .filter(|x| x.is_object())
                .unwrap_or(&p["usage"])
        } else if !d["usage"].is_object() {
            &p["usage"]
        } else {
            &d["usage"]
        };
        if !claude && !u.is_object() {
            return;
        }
        let r = [
            &u["reasoning_output_tokens"],
            &u["reasoning_tokens"],
            &u["output_tokens_details"]["reasoning_tokens"],
            &u["completion_tokens_details"]["reasoning_tokens"],
        ]
        .into_iter()
        .find_map(Value::as_u64);
        let output = u["output_tokens"]
            .as_u64()
            .or(u["completion_tokens"].as_u64())
            .unwrap_or(0);
        if !claude && output == 0 && r.unwrap_or(0) == 0 {
            return;
        }
        if self.groups.len() >= 48 && !self.groups.contains_key(&key) {
            self.partial = true;
            return;
        }
        let g = self.groups.entry(key).or_default();
        if claude {
            g.claude += 1;
            if let Some(n) = msg["usage"]["output_tokens"].as_u64() {
                g.output.push(n)
            }
            if msg["content"].as_array().is_some_and(|xs| {
                xs.iter()
                    .any(|x| x["type"] == "thinking" || x["type"] == "redacted_thinking")
            }) {
                g.thinking += 1
            }
            if msg["stop_reason"] == "max_tokens" {
                g.limited += 1;
            }
        } else {
            match r {
                Some(0) => g.zeros += 1,
                Some(v) => g.samples.push(v),
                None => g.missing += 1,
            }
        }
        self.rows += 1;
    }
    fn file(&mut self, path: &Path, start: u64, length: u64) -> Outcome<()> {
        let mut file = fs::File::open(path)?;
        let mut context = "Codex · 未标明".to_owned();
        if start > 0 {
            file.seek(SeekFrom::Start(start - 1))?;
        }
        let mut stream = BufReader::new(file.take(length + u64::from(start > 0)));
        if start > 0 {
            stream.skip_until(b'\n')?;
        }
        self.files += 1;
        let mut buf = Vec::new();
        while self.rows < MAX_ROWS {
            buf.clear();
            if stream.by_ref().take(MIB + 1).read_until(b'\n', &mut buf)? == 0 {
                break;
            }
            if buf.len() > MIB as usize {
                if !buf.ends_with(b"\n") {
                    stream.skip_until(b'\n')?;
                }
                self.skipped += 1;
                context = "Codex · 未标明".to_owned();
                continue;
            }
            match serde_json::from_slice::<Value>(buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf))
            {
                Ok(d) => self.row(&d, &mut context),
                Err(_) => {
                    self.skipped += 1;
                    context = "Codex · 未标明".to_owned()
                }
            }
        }
        if self.rows >= MAX_ROWS {
            self.partial = true
        }
        Ok(())
    }
}
pub fn run(path: &Path) -> Outcome<String> {
    let path = local(path)?;
    let mut scan = Scan::default();
    let mut candidates = Vec::new();
    let mut todo = vec![(path, 0)];
    let mut remaining = 12000usize;
    while let Some((p, depth)) = todo.pop() {
        let Ok(meta) = p.symlink_metadata() else {
            scan.partial = true;
            continue;
        };
        if meta.file_attributes() & 0x400 != 0 {
            scan.partial = true;
            continue;
        }
        if meta.is_dir() {
            if depth >= 10 {
                scan.partial = true;
                continue;
            }
            let Ok(entries) = fs::read_dir(&p) else {
                scan.partial = true;
                continue;
            };
            for e in entries {
                if remaining == 0 {
                    scan.partial = true;
                    break;
                }
                remaining -= 1;
                if let Ok(e) = e {
                    todo.push((e.path(), depth + 1))
                } else {
                    scan.partial = true
                }
            }
        } else if meta.is_file()
            && p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"))
        {
            candidates.push((
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                p,
                meta.len(),
            ));
        }
    }
    candidates.sort_unstable();
    let mut budget = 64 * MIB;
    let mut selected: Vec<(PathBuf, u64, u64)> = vec![];
    for (_, p, size) in candidates.into_iter().rev() {
        if budget == 0 || selected.len() >= MAX_FILES {
            scan.partial = true;
            break;
        }
        let len = size.min(16 * MIB).min(budget);
        if len < size {
            scan.partial = true;
        }
        selected.push((p, size - len, len));
        budget -= len;
    }
    for (p, start, len) in selected.into_iter().rev() {
        if scan.rows >= MAX_ROWS {
            break;
        }
        if local(&p).is_err() || scan.file(&p, start, len).is_err() {
            scan.partial = true
        }
    }
    let mut result = format!(
        "本机日志 · {} 个文件 · {} 条用量记录 · 跳过 {} 行{}",
        scan.files,
        scan.rows,
        scan.skipped,
        if scan.partial { " · 部分采样" } else { "" }
    );
    if scan.rows == 0 {
        result += "\n没有可分析的记录，无法判断。"
    }
    for (key, g) in scan.groups {
        result += &format!("\n  {key}\n    {}", g.describe());
    }
    result += "\n按文件修改时间及行序抽样。任务难度、上下文和设置均会影响结果，不能据此判定换模。";
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn missing_is_not_zero() {
        let mut s = Scan::default();
        let mut m = "Test".to_string();
        for _ in 0..8 {
            s.row(&json!({"usage":{"output_tokens":122}}), &mut m)
        }
        assert_eq!(s.groups["Test"].missing, 8);
        assert_eq!(s.groups["Test"].zeros, 0);
        assert!(!s.groups["Test"].describe().contains("半数"));
        for _ in 0..6 {
            s.row(
                &json!({"usage":{"output_tokens":122,"reasoning_output_tokens":0}}),
                &mut m,
            )
        }
        assert!(s.groups["Test"].describe().contains("半数"));
    }
    #[test]
    fn model_and_effort_separate() {
        let mut s = Scan::default();
        let mut m = String::new();
        for effort in ["low", "high"] {
            s.row(
                &json!({"type":"turn_context","payload":{"model":"model-1","effort":effort}}),
                &mut m,
            );
            for _ in 0..5 {
                s.row(&json!({"payload":{"type":"token_count","info":{"last_token_usage":{"reasoning_output_tokens":516}}}}),&mut m)
            }
        }
        assert_eq!(s.groups.len(), 2);
        assert!(s.groups[&m].describe().contains("边界值集中 5/5"));
    }
    #[test]
    fn detects_drift() {
        let g = Group {
            samples: vec![800, 900, 820, 810, 900, 900, 940, 850, 210, 220, 230, 240],
            ..Group::default()
        };
        assert!(g.describe().contains("均值下降"));
    }
    #[test]
    fn claude_final_chunk_updates_stop_reason() {
        let mut s = Scan::default();
        for reason in [None, Some("max_tokens"), Some("max_tokens")] {
            s.row(&json!({"message":{"role":"assistant","model":"claude","id":"msg","usage":{"output_tokens":2},"stop_reason":reason}}),&mut String::new());
        }
        assert_eq!(s.rows, 1);
        assert_eq!(s.groups["Claude · claude"].limited, 1);
    }
    #[test]
    fn claude_stops_and_dedup() {
        let mut s = Scan::default();
        for i in 0..20 {
            s.row(&json!({"message":{"role":"assistant","model":"claude","id":(i%10).to_string(),"stop_reason":if i%10<2{"max_tokens"}else{"end_turn"}}}),&mut String::new())
        }
        let g = &s.groups["Claude · claude"];
        assert_eq!(g.claude, 10);
        assert_eq!(g.limited, 2);
        assert!(g.describe().contains("核查输出上限"));
    }
}
