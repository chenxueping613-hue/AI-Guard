//! Fingerprint statistics and paired comparisons, derived from ModelGuard analyzer.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
pub fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len().max(1) as f64
}
pub fn median(xs: &[f64]) -> f64 {
    let mut x = xs.to_vec();
    x.sort_by(f64::total_cmp);
    if x.is_empty() {
        0.
    } else {
        (x[(x.len() - 1) / 2] + x[x.len() / 2]) / 2.
    }
}
pub fn cv(xs: &[f64]) -> f64 {
    let m = mean(xs);
    if m == 0. {
        return 0.;
    }
    (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64).sqrt() / m
}
fn entropy(x: &[f64]) -> f64 {
    x.iter().filter(|&&n| n > 0.).map(|v| -v * v.log2()).sum()
}
pub fn numbers(s: &str) -> Vec<u16> {
    s.split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter_map(|n| n.parse::<u16>().ok())
        .filter(|n| (1..=355).contains(n))
        .take(150)
        .collect()
}
fn distribution(samples: &[u16], digit: bool) -> [f64; 10] {
    let mut bins = [0.; 10];
    for &n in samples {
        bins[if digit {
            n as usize % 10
        } else {
            (n as usize - 1) * 10 / 355
        }] += 1. / samples.len() as f64
    }
    bins
}
pub fn fingerprint(rounds: &[Vec<u16>]) -> Value {
    let samples: Vec<u16> = rounds.iter().flatten().copied().collect();
    let count = samples.len();
    if count < 10 {
        return json!({"valid":false,"total_numbers":count});
    }
    let digits = distribution(&samples, true);
    let bins = distribution(&samples, false);
    let mut diff = HashMap::new();
    for r in rounds {
        for a in r.windows(2) {
            *diff.entry(a[1] as i32 - a[0] as i32).or_insert(0usize) += 1
        }
    }
    let ratio = |n: usize| n as f64 / count as f64;
    let step = diff.values().copied().max().unwrap_or(0) as f64
        / diff.values().sum::<usize>().max(1) as f64;
    let unique = ratio(samples.iter().collect::<HashSet<_>>().len());
    let mult = ratio(samples.iter().filter(|x| **x % 5 == 0).count());
    let covered = count as f64 / (rounds.len() * 150) as f64;
    let d = entropy(&digits);
    let b = entropy(&bins);
    let score = 100.
        - (0.7 - covered).max(0.) * 60.
        - (2.4 - d).max(0.) * 28.
        - (2.5 - b).max(0.) * 25.
        - (0.35 - unique).max(0.) * 90.
        - (mult - 0.38).max(0.) * 90.
        - (step - 0.25).max(0.) * 100.;
    let values: Vec<_> = samples.iter().map(|&n| n as f64).collect();
    json!({"valid":true,"total_numbers":count,"rounds":rounds.len(),"raw_sample":samples,"digit_entropy":d,"bin_entropy":b,
 "last_digit_dist":digits,"bin_dist":bins,"unique_ratio":unique,"compliance_ratio":covered,"top_diff_ratio":step,
 "mult5_ratio":mult,"mean":mean(&values),"median":median(&values),"stdev":cv(&values)*mean(&values),"intrinsic_score":score.clamp(0.,100.)})
}
fn distance(p: &[f64; 10], q: &[f64; 10]) -> (f64, f64) {
    let mut mid = [0.; 10];
    for i in 0..10 {
        mid[i] = (p[i] + q[i]) / 2.
    }
    let dot = |x: &[f64; 10], y: &[f64; 10]| x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>();
    (
        (entropy(&mid) - (entropy(p) + entropy(q)) / 2.).clamp(0., 1.),
        dot(p, q) / (dot(p, p) * dot(q, q)).sqrt(),
    )
}
fn fp_compare(c: &Value, b: &Value) -> Value {
    let samples = |r: &Value| {
        r["raw_sample"]
            .as_array()
            .into_iter()
            .flatten()
            .take(600)
            .filter_map(|x| x.as_u64())
            .filter(|n| (1..=355).contains(n))
            .map(|n| n as u16)
            .collect::<Vec<_>>()
    };
    let x = samples(c);
    let y = samples(b);
    if x.len().min(y.len()) < 10 {
        return json!({"comparable":false});
    }
    let (jd, cd) = distance(&distribution(&x, true), &distribution(&y, true));
    let (jb, cb) = distance(&distribution(&x, false), &distribution(&y, false));
    let cdf = |s: &[u16], v| s.iter().filter(|&&n| n <= v).count() as f64 / s.len() as f64;
    let ks = (1..=355)
        .map(|i| (cdf(&x, i) - cdf(&y, i)).abs())
        .fold(0., f64::max);
    let sim = 100.
        * (0.35 * (1. - jd * 2.5).max(0.)
            + 0.30 * (1. - jb * 2.5).max(0.)
            + 0.20 * cd
            + 0.15 * (1. - 2. * ks).max(0.));
    json!({"comparable":true,"jsd_digits":jd,"jsd_bins":jb,"cosine_digits":cd,"cosine_bins":cb,"ks_stat":ks,
 "similarity_score":sim.clamp(0.,100.),"shifted":jd>=0.085||jb>=0.09||ks>=0.18||sim<72.})
}
fn tok_compare(c: &Value, b: &Value) -> Value {
    let mut rel = vec![];
    let mut max = 0f64;
    for (id, x) in b["deltas"].as_object().into_iter().flatten() {
        if id == "base_ctrl" {
            continue;
        }
        if let (Some(a), Some(v)) = (x.as_i64(), c["deltas"][id].as_i64()) {
            let delta = (a as f64 - v as f64).abs();
            rel.push(delta / (a as f64).abs().max(1.));
            max = max.max(delta)
        }
    }
    if rel.is_empty() {
        return json!({"comparable":false});
    }
    json!({"comparable":true,"max_abs_token_diff":max,"mean_rel_diff":mean(&rel),"mismatched":max>=6.||mean(&rel)>=0.18})
}
fn lp_compare(c: &Value, b: &Value) -> Value {
    let mut flips = vec![];
    let mut diffs = vec![];
    for base in b["items"].as_array().into_iter().flatten().take(8) {
        let Some(id) = base["prompt_id"].as_str() else {
            continue;
        };
        let Some(cur) = c["items"]
            .as_array()
            .into_iter()
            .flatten()
            .take(8)
            .find(|x| x["prompt_id"] == id)
        else {
            continue;
        };
        let (Some(token), Some(lp), Some(top)) = (
            base["top1_token"].as_str(),
            base["top1_logprob"].as_f64(),
            cur["top1_token"].as_str(),
        ) else {
            continue;
        };
        flips.push(if token == top { 0. } else { 1. });
        let prob = cur["top_alternatives"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["token"] == token)
            .and_then(|x| x["logprob"].as_f64())
            .or_else(|| cur["top1_logprob"].as_f64());
        if let Some(p) = prob {
            diffs.push((p - lp).abs().min(100.))
        }
    }
    if flips.is_empty() || diffs.is_empty() {
        return json!({"comparable":false});
    }
    let rate = mean(&flips);
    let avg = mean(&diffs);
    let peak = diffs.iter().copied().fold(0., f64::max);
    json!({"comparable":true,"matched_prompts":flips.len(),"mean_abs_delta":avg,"max_abs_delta":peak,"top1_flip_rate":rate,
 "entropy_delta":difference(&c["mean_top5_entropy"],&b["mean_top5_entropy"],false),
 "drifted":avg>=0.15||peak>=0.35||rate>=0.25})
}
pub fn logprobs(items: Vec<Value>) -> Value {
    let ent: Vec<_> = items
        .iter()
        .map(|item| {
            let mut p: Vec<_> = item["top_alternatives"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["logprob"].as_f64())
                .map(f64::exp)
                .collect();
            let sum = p.iter().sum::<f64>().max(1e-30);
            for v in &mut p {
                *v /= sum
            }
            entropy(&p)
        })
        .collect();
    json!({"supported":!items.is_empty(),"items":items,"mean_top5_entropy":mean(&ent)})
}
fn difference(a: &Value, b: &Value, pct: bool) -> Option<f64> {
    let (x, y) = (a.as_f64()?, b.as_f64()?);
    if pct {
        if y == 0. {
            return None;
        }
        Some((x - y) * 100. / y)
    } else {
        Some(x - y)
    }
}
fn sample<'a>(v: &'a Value, suite: &str) -> &'a Value {
    if let Some(x) = v["signals"].get(suite) {
        return x;
    }
    v["probes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["suite"] == suite)
        .map(|p| &p["details"])
        .unwrap_or(&Value::Null)
}
pub fn compare(c: &Value, b: &Value) -> Value {
    let (x, y) = (&c["telemetry"], &b["telemetry"]);
    let changed = |k: &str| match (x[k].as_object(), y[k].as_object()) {
        (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => {
            Some(!a.keys().any(|id| b.contains_key(id)))
        }
        _ => None,
    };
    json!({"baseline_overall_score":b["overall_score"],"score_delta":difference(&c["overall_score"],&b["overall_score"],false),
 "reasoning_score_delta":difference(&c["suite_scores"]["reasoning"],&b["suite_scores"]["reasoning"],false),
 "reasoning_tokens_delta_pct":difference(&x["avg_reasoning_tokens"],&y["avg_reasoning_tokens"],true),
 "ttft_delta_pct":difference(&x["avg_ttft_ms"],&y["avg_ttft_ms"],true),"tps_delta_pct":difference(&x["avg_tps"],&y["avg_tps"],true),
 "returned_model_changed":changed("returned_models"),"system_fingerprint_changed":changed("system_fingerprints"),
 "fingerprint_comparison":fp_compare(sample(c,"fingerprint"),sample(b,"fingerprint")),
 "tokenizer_comparison":tok_compare(sample(c,"tokenizer"),sample(b,"tokenizer")),
 "logprob_comparison":lp_compare(sample(c,"logprob"),sample(b,"logprob"))})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fingerprints() {
        let s = numbers("0, 3,-5,90,357,14");
        assert_eq!(s, vec![3, 90, 14]);
        let baseline = fingerprint(&[(1..=150).collect()]);
        let weak = fingerprint(&[vec![5; 150]]);
        assert_eq!(weak["intrinsic_score"], 0.0);
        assert_eq!(fp_compare(&weak, &baseline)["shifted"], true);
        assert_eq!(fp_compare(&baseline, &baseline)["shifted"], false);
        assert_eq!(fp_compare(&weak, &json!({}))["comparable"], false);
    }
    #[test]
    fn probability_and_tokenizer() {
        let a = json!({"items":[{"prompt_id":"p","top1_token":"x","top1_logprob":-0.1}]});
        let b = json!({"items":[{"prompt_id":"p","top1_token":"y","top1_logprob":-0.2}]});
        assert_eq!(lp_compare(&a, &b)["drifted"], true);
        assert_eq!(lp_compare(&a, &a)["drifted"], false);
        assert_eq!(
            tok_compare(&json!({"deltas":{"cjk":35}}), &json!({"deltas":{"cjk":25}}))["mismatched"],
            true
        );
        assert_eq!(tok_compare(&json!({}), &json!({}))["comparable"], false);
    }
}
