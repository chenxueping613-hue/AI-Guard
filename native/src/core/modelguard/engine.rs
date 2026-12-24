//! Run a fixed test plan. Only aggregate metrics go into the portable JSON.
use super::{
    metrics::{self, mean},
    probes::{self, Probe},
    report,
    wire::{Reply, Stats},
    Outcome,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn fmt(v: &Value) -> String {
    v.as_f64()
        .map(|x| format!("{x:.2}"))
        .unwrap_or_else(|| "无数据".into())
}
pub fn diff_summary(diff: &Value) -> String {
    let f = &diff["fingerprint_comparison"];
    let t = &diff["tokenizer_comparison"];
    let l = &diff["logprob_comparison"];
    format!("与参考报告相比 · 综合分差 {} · 推理分差 {} · 推理用量变化 {}% · 首包变化 {}% · 吞吐变化 {}%\n  行为相似度 {} · 尾数 JSD {} · 分桶 JSD {} · KS {}\n  分词最大差 {} · 概率平均绝对差 {} · 首选翻转比例 {}",
 fmt(&diff["score_delta"]),fmt(&diff["reasoning_score_delta"]),fmt(&diff["reasoning_tokens_delta_pct"]),fmt(&diff["ttft_delta_pct"]),fmt(&diff["tps_delta_pct"]),
 fmt(&f["similarity_score"]),fmt(&f["jsd_digits"]),fmt(&f["jsd_bins"]),fmt(&f["ks_stat"]),fmt(&t["max_abs_token_diff"]),fmt(&l["mean_abs_delta"]),fmt(&l["top1_flip_rate"]))
}
pub fn extra(v: &Value) -> String {
    if v["engine"] != "ai-guard-rust-1" {
        return String::new();
    }
    let t = &v["telemetry"];
    let count = |key: &str| {
        t[key]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "无数据".into())
    };
    let tok = &v["signals"]["tokenizer"]["deltas"];
    let lp = &v["signals"]["logprob"]["items"];
    let mut out=format!("\n  流式首文本 {} ms · 吞吐 {} token/s · 块间隔 P50 {} ms · 抖动 CV {}\n  已报输入/输出 {}/{} · 输出达上限 {} · 工具事件 {} · 分词差分 {} 组 · 概率采样 {} 组",
 fmt(&t["avg_ttft_ms"]),fmt(&t["avg_tps"]),fmt(&t["avg_itt_p50_ms"]),fmt(&t["avg_itt_jitter_cv"]),
 count("input_tokens"),count("output_tokens"),count("output_stops"),count("tool_calls"),
 tok.as_object().map_or(0,|o|o.len().saturating_sub(1)),lp.as_array().map_or(0,Vec::len));
    out += &format!(
        "\n  推理用量均值 {} · 固定边界命中 {} · 思考块 {} · 加密推理 {} · 跳过 {} 次请求",
        fmt(&t["avg_reasoning_tokens"]),
        count("truncation_cluster_hits"),
        count("thinking_block_hits"),
        count("encrypted_reasoning_hits"),
        count("skipped_calls")
    );
    let fp = &v["signals"]["fingerprint"];
    if fp["valid"] == true {
        out += &format!(
            "\n  数字样本 {} · 尾数熵 {} · 分桶熵 {} · 不同数字占比 {:.1}%",
            fp["total_numbers"].as_u64().unwrap_or_default(),
            fmt(&fp["digit_entropy"]),
            fmt(&fp["bin_entropy"]),
            100. * fp["unique_ratio"].as_f64().unwrap_or_default()
        );
    }
    if v["cross_target"] == true {
        out += "\n  两个目标的声明型号不同，仅展示对比差异，不把型号间差异算作降档。";
    }
    if v["suite_scores"]["cutoff"]
        .as_f64()
        .is_some_and(|s| s <= 25.)
    {
        out += "\n  固定知识题命中较少。请核对知识时间范围，同型号基线不足时不据此判定降档。";
    }
    for (k, name) in [
        ("program", "编程用例"),
        ("matrix", "JSON 约束"),
        ("needle", "长上下文"),
        ("cutoff_forensics", "固定知识题"),
    ] {
        if let Some(q) = v["probes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|q| q["probe_id"] == k)
        {
            let d = &q["details"];
            let msg = if let Some(err) = d["invalid"].as_str() {
                if err == "tool_assisted" {
                    "工具介入，作废".to_owned()
                } else {
                    "未完成".into()
                }
            } else if k == "needle" {
                if d["passed"] == true {
                    "命中".into()
                } else {
                    "未命中".into()
                }
            } else {
                d["detail"]
                    .as_str()
                    .filter(|x| x.len() < 10 && x.bytes().all(|b| b.is_ascii_digit() || b == b'/'))
                    .unwrap_or("缺失")
                    .to_owned()
            };
            out += &format!("\n  {name} · {msg}")
        }
    }
    if v["baseline_diff"].is_object() {
        out += &format!("\n  {}", diff_summary(&v["baseline_diff"]))
    }
    if v["incomplete"] == true {
        out += "\n  部分响应缺失或无效，请检查接口能力和错误计数。"
    }
    if v["digit_anomaly"] == true {
        out += "\n  64 位数字的分词增量偏大，请与相同参数的可信基线比较。"
    }
    out
}
fn avg(group: &[f64]) -> Option<f64> {
    (!group.is_empty()).then(|| mean(group))
}
pub fn run(
    model: &str,
    kind: &str,
    mode: &str,
    seed: u64,
    jobs: &[Probe],
    baseline: Option<&Value>,
    mut send: impl FnMut(&Probe) -> Outcome<Reply>,
) -> Outcome<Value> {
    let mut stats = Stats::default();
    let mut rounds = vec![];
    let mut lp = vec![];
    let mut counts = BTreeMap::new();
    let mut probes = vec![];
    let mut scores = json!({});
    let mut reasoning = vec![];
    let mut streak = 0;
    let mut incomplete = false;
    let mut attempted = 0;
    let mut probability_unavailable = false;
    for (i, q) in jobs.iter().enumerate() {
        if probability_unavailable && q.suite == "logprob" {
            continue;
        }
        if kind != "mock" {
            eprintln!("[{}/{}] {}", i + 1, jobs.len(), q.id);
        }
        attempted += 1;
        let d = match send(q) {
            Err(e) => {
                eprintln!("  请求未完成 · {e}");
                if q.suite == "logprob"
                    && matches!(e.to_string().as_str(), "HTTP 400" | "HTTP 404" | "HTTP 422")
                {
                    eprintln!("  跳过其余可选概率采样，继续其他检测");
                    probability_unavailable = true;
                    incomplete = true;
                    continue;
                }
                streak += 1;
                incomplete = true;
                if streak >= 3 {
                    if stats.success == 0 {
                        return Err("连续三次请求失败，已停止".into());
                    }
                    break;
                }
                json!({"invalid":"request"})
            }
            Ok(mut r) => {
                streak = 0;
                // One-token probability probes intentionally hit the output cap.
                if matches!(q.suite, "logprob" | "tokenizer") {
                    r.capped = false;
                    r.reasoning = None;
                }
                stats.add(&r);
                match q.suite {
                    "tokenizer" => {
                        if let Some(n) = r.tokens.filter(|n| *n > 0) {
                            counts.insert(q.id.clone(), n as i64);
                        }
                        json!({"input_tokens":r.tokens})
                    }
                    "fingerprint" => {
                        let ns = metrics::numbers(&r.text);
                        let n = ns.len();
                        if n < 10 {
                            incomplete = true
                        }
                        rounds.push(ns);
                        json!({"numbers":n})
                    }
                    "logprob" => {
                        let sample = r.probability(&q.id);
                        let supported = sample.is_some();
                        if let Some(item) = sample {
                            lp.push(item)
                        }
                        json!({"supported":supported})
                    }
                    _ => {
                        let grade = if r.text.trim().is_empty() && !r.tool {
                            json!({"invalid":"no_text"})
                        } else {
                            probes::grade(q, &r.text, r.tool)
                        };
                        if let Some(n) = grade["score"].as_f64() {
                            if q.suite == "reasoning" {
                                reasoning.push(n)
                            } else {
                                scores[q.suite] = json!(n)
                            }
                        } else {
                            incomplete = true
                        }
                        grade
                    }
                }
            }
        };
        probes.push(json!({"probe_id":q.id,"suite":q.suite,"details":d}));
    }
    if stats.success == 0 {
        return Err("无有效响应".into());
    }
    let mut deltas = BTreeMap::new();
    if let Some(base) = counts.get("base_ctrl") {
        for (k, v) in &counts {
            deltas.insert(k.clone(), v - base);
        }
    }
    let family = model.to_ascii_lowercase();
    let digit_anomaly = ["gpt-", "codex", "o1", "o3", "o4"]
        .iter()
        .any(|k| family.starts_with(k))
        && deltas.get("digits_run").is_some_and(|n| *n >= 48);
    let fp = metrics::fingerprint(&rounds);
    let token = json!({"supported":deltas.len()>1,"deltas":deltas});
    let signal = json!({"tokenizer":token,"fingerprint":fp,"logprob":metrics::logprobs(lp)});
    let mismatch = stats.models.keys().any(|s| !report::same_model(model, s));
    let mut tel = stats.value(attempted);
    tel["skipped_calls"] = json!(jobs.len() - attempted);
    let repeated = tel["truncation_cluster_hits"].as_u64().unwrap_or(0);
    let n = tel["reasoning_samples"].as_array().map_or(0, Vec::len) as u64;
    let needle_missed = probes
        .iter()
        .any(|p| p["probe_id"] == "needle" && p["details"]["passed"] == false);
    let trunc = (n >= 5 && repeated * 100 >= 15 * n) || stats.stops >= 2 || needle_missed;
    scores["reasoning"] = json!(avg(&reasoning));
    let mut result = json!({"engine":"ai-guard-rust-1","target":{"provider":kind,"model":model},"mode":mode,"seed":seed,"probes":probes,
 "signals":signal,"suite_scores":scores,"telemetry":tel,"incomplete":incomplete,"digit_anomaly":digit_anomaly});
    let mut diff = baseline
        .map(|b| metrics::compare(&result, b))
        .unwrap_or(Value::Null);
    let cross = baseline.is_some_and(|b| {
        b["target"]["model"]
            .as_str()
            .is_some_and(|m| !report::same_model(model, m))
    });
    result["cross_target"] = json!(cross);
    let f = &diff["fingerprint_comparison"];
    let l = &diff["logprob_comparison"];
    let drift = f["shifted"] == true
        || l["drifted"] == true
        || diff["tokenizer_comparison"]["mismatched"] == true;
    let fall = diff["reasoning_tokens_delta_pct"]
        .as_f64()
        .is_some_and(|v| v <= -35.)
        && n >= 5;
    let mut ts = 100. - 40. * (jobs.len() - stats.success) as f64 / jobs.len() as f64;
    for (alert, weight) in [
        (mismatch, 55.),
        (digit_anomaly, 45.),
        (trunc, 40.),
        (
            !cross && diff["tokenizer_comparison"]["mismatched"] == true,
            40.,
        ),
        (!cross && fall, 25.),
        (!cross && diff["system_fingerprint_changed"] == true, 12.),
    ] {
        if alert {
            ts -= weight
        }
    }
    scores["telemetry"] = json!(ts.max(0.));
    if let Some(n) = fp["intrinsic_score"].as_f64() {
        scores["fingerprint"] = json!(f["similarity_score"]
            .as_f64()
            .filter(|_| !cross)
            .map_or(n, |s| 0.45 * n + 0.55 * s))
    }
    if !cross && l["comparable"] == true {
        scores["logprob"] = json!((100.
            - l["mean_abs_delta"].as_f64().unwrap_or_default() * 180.
            - l["top1_flip_rate"].as_f64().unwrap_or_default() * 80.)
            .clamp(0., 100.))
    }
    let prior_knowledge = !cross
        && baseline
            .and_then(|b| b["suite_scores"]["cutoff"].as_f64())
            .is_some_and(|n| n >= 75.);
    let weights = if scores["logprob"].is_number() {
        [0.4, 0.2, 0.2, 0.2]
    } else {
        [0.5, 0.25, 0.25, 0.]
    };
    let mut total = 0.;
    let mut sum = 0.;
    for (key, w) in [
        ("reasoning", weights[0]),
        ("telemetry", weights[1]),
        ("fingerprint", weights[2]),
        ("logprob", weights[3]),
        ("visual", 0.1),
        (
            "cutoff",
            if mode == "cutoff" && prior_knowledge {
                0.5
            } else {
                0.
            },
        ),
    ] {
        if let Some(v) = scores[key].as_f64() {
            total += w;
            sum += w * v
        }
    }
    let score = sum / total;
    let verdict = if mismatch {
        "MODEL_MISMATCH_OR_SWAPPED"
    } else if trunc {
        "SUSPECTED_TRUNCATION"
    } else if incomplete {
        "PARTIAL"
    } else if (!cross && (drift || fall))
        || digit_anomaly
        || score < 72.
        || avg(&reasoning).is_some_and(|v| v < 65.)
        || (prior_knowledge && scores["cutoff"].as_f64().is_some_and(|v| v <= 25.))
    {
        "SUSPECTED_DEGRADED"
    } else if scores["cutoff"].as_f64().is_some_and(|v| v <= 25.) {
        "KNOWLEDGE_UNCERTAIN"
    } else {
        "HEALTHY"
    };
    if let Some(b) = baseline {
        diff["score_delta"] = json!(b["overall_score"].as_f64().map(|v| score - v))
    }
    result["baseline_diff"] = diff;
    result["overall_score"] = json!(score);
    result["suite_scores"] = scores;
    result["verdict"] = json!(verdict);
    Ok(result)
}
