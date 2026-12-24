use super::{label, Outcome};
use crate::event::{Event, Kind};
use serde_json::Value;

pub struct Report {
    pub summary: String,
    pub notification: Option<Event>,
}

pub(super) fn same_model(requested: &str, returned: &str) -> bool {
    let normalized = |s: &str| {
        s.trim()
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    let a = normalized(requested);
    let b = normalized(returned);
    let dated = |x: &str, y: &str| {
        x.strip_prefix(y)
            .and_then(|s| s.strip_prefix('-'))
            .is_some_and(|s| {
                let digits = s.replace('-', "");
                digits.len() == 8
                    && digits.bytes().all(|c| c.is_ascii_digit())
                    && (s.len() == 8
                        || (s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-'))
            })
    };
    a == b || dated(&a, &b) || dated(&b, &a)
}
fn score(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| (0.0..=100.).contains(n))
}
pub fn parse(data: &[u8]) -> Outcome<Report> {
    let v: Value = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data))
        .map_err(|_| "报告不是有效的 UTF-8 JSON 或超过 2 MiB")?;
    if v["engine"] == "guard-audit-1" {
        return super::audits::summary(&v);
    }
    let target = &v["target"];
    let t = &v["telemetry"];
    let requested = label(target["model"].as_str());
    let provider = target["provider"]
        .as_str()
        .ok_or("缺少 ModelGuard 目标信息")?;
    let verdict = v["verdict"].as_str().ok_or("没有 ModelGuard 检测结论")?;
    let ok = t["success_calls"].as_u64().ok_or("缺少有效调用计数")?;
    let total = t["total_calls"]
        .as_u64()
        .filter(|&n| n >= ok)
        .ok_or("调用总数无效")?;
    let mock = provider.trim().eq_ignore_ascii_case("mock");
    let mut returned = Vec::new();
    let mut changed = false;
    if let Some(map) = t["returned_models"].as_object() {
        for (key, count) in map {
            if count.as_u64().unwrap_or(0) == 0 {
                continue;
            }
            let model = label(Some(key));
            if requested != "未标明" && model != "未标明" && !same_model(&requested, &model) {
                changed = true
            }
            if returned.len() < 6 {
                returned.push(format!("{model} × {count}"))
            }
        }
    }
    let models = if returned.is_empty() {
        "未提供".to_owned()
    } else {
        returned.join("、")
    };
    let base = &v["baseline_diff"];
    let mut signs = vec![];
    for (flag, desc) in [
        (&base["tokenizer_comparison"]["mismatched"], "分词差异"),
        (&base["fingerprint_comparison"]["shifted"], "行为指纹变化"),
        (&base["logprob_comparison"]["drifted"], "概率分布变化"),
        (&base["returned_model_changed"], "返回型号变化"),
        (&base["system_fingerprint_changed"], "系统指纹变化"),
    ] {
        if flag == true {
            signs.push(desc)
        }
    }
    let (reason, warning) = match verdict {
        _ if ok == 0 => ("无成功调用，无法判断", false),
        _ if changed => ("请求与返回型号不同", true),
        "MODEL_MISMATCH_OR_SWAPPED" => ("模型一致性需复核", true),
        "SUSPECTED_TRUNCATION" => ("疑似截断", true),
        "SUSPECTED_DEGRADED" => ("能力或分布变化", true),
        "PARTIAL" => ("检测未完成，证据不足", false),
        "KNOWLEDGE_UNCERTAIN" => ("知识题需复核，缺少同型号参考", false),
        "HEALTHY" if v["cross_target"] == true => ("跨型号对照完成", false),
        "HEALTHY" if !signs.is_empty() => ("基线发生变化", true),
        "HEALTHY" if ok < total => ("部分请求失败，结果有限", false),
        "HEALTHY" => ("本轮未发现明显异常", false),
        _ => ("无法判断", false),
    };
    let mode = match provider {
        _ if mock => "模拟样本",
        "manual" => "手动评测",
        _ => "探测报告",
    };
    let mut summary = format!(
        "模型检测 · {mode} · {reason}\n  请求 {requested} · 返回 {models}\n  成功 {ok}/{total}"
    );
    if ok > 0 {
        if let Some(n) = score(&v["overall_score"]) {
            summary += &format!(" · 综合评分 {n:.1}/100")
        }
        let mut parts = vec![];
        for (key, title) in [
            ("reasoning", "推理"),
            ("telemetry", "遥测"),
            ("fingerprint", "指纹"),
            ("logprob", "概率"),
            ("cutoff", "知识题"),
            ("visual", "图形"),
        ] {
            if let Some(s) = score(&v["suite_scores"][key]) {
                parts.push(format!("{title} {s:.1}"))
            }
        }
        if !parts.is_empty() {
            summary += &format!("\n  {}", parts.join(" · "))
        }
        if !signs.is_empty() {
            summary += &format!("\n  对比基线 · {}", signs.join("、"))
        }
        if !base.is_object() {
            summary += "\n  未提供基线对比"
        }
    }
    summary += &super::engine::extra(&v);
    summary += "\n仅供排查，接口自报型号和测试分数不能证明底层模型身份。";
    let notification = (warning && !mock).then(|| {
        Event::new(
            "模型检测",
            Kind::Model {
                reason: reason.to_owned(),
                model: requested,
            },
        )
    });
    Ok(Report {
        summary,
        notification,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn sample() -> Value {
        json!({"target":{"model":"openai/atlas","provider":"openai_chat","api_key":"secret-123"},
  "telemetry":{"total_calls":5,"success_calls":5,"returned_models":{"atlas-2025-01-01":5},"sample_headers":{"Auth":"secret-123"}},
  "overall_score":83,"verdict":"HEALTHY","markdown_report":"secret-123"})
    }
    fn check(v: &Value) -> Report {
        parse(v.to_string().as_bytes()).unwrap()
    }
    #[test]
    fn snapshot_not_downgrade() {
        let r = check(&sample());
        assert!(r.notification.is_none());
        assert!(!r.summary.contains("secret-123"));
        assert!(same_model("models/atlas", "atlas-20260101"));
        assert!(!same_model("models/atlas", "atlas-mini"));
    }
    #[test]
    fn mismatched_and_mock() {
        let mut v = sample();
        v["telemetry"]["returned_models"] = json!({"atlas-mini":5});
        assert!(check(&v).notification.is_some());
        v["target"]["provider"] = json!("mock");
        assert!(check(&v).notification.is_none());
        assert!(check(&v).summary.contains("模拟"));
    }
    #[test]
    fn missing_calls_not_healthy() {
        let mut v = sample();
        v["telemetry"]["success_calls"] = json!(0);
        let r = check(&v);
        assert!(r.summary.contains("无法判断"));
        assert!(r.notification.is_none());
        assert!(parse(b"{}").is_err());
        assert!(parse(b"bad").is_err());
    }
    #[test]
    fn baseline_evidence() {
        let mut v = sample();
        v["baseline_diff"] = json!({"logprob_comparison":{"drifted":true}});
        let r = check(&v);
        assert!(r.summary.contains("概率分布变化"));
        assert!(r.notification.is_some());
    }
}
