use super::{fixtures::*, intervals, manual};
use serde_json::{json, Value};

pub struct Probe {
    pub id: String,
    pub suite: &'static str,
    pub prompt: String,
    pub limit: u32,
    pub expected: String,
}
impl Probe {
    fn new(id: &str, suite: &'static str, prompt: impl Into<String>, limit: u32) -> Self {
        Self {
            id: id.into(),
            suite,
            prompt: prompt.into(),
            limit,
            expected: String::new(),
        }
    }
    fn answer(mut self, s: impl ToString) -> Self {
        self.expected = s.to_string();
        self
    }
}
pub fn plan(mode: &str, seed: u64, api: bool, lp: bool) -> Vec<Probe> {
    let mut jobs = vec![Probe::new(
        "cutoff_forensics",
        "cutoff",
        CUTOFF_2026_SPRING,
        512,
    )];
    let mut state = seed;
    let mut roll = |m: u32| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as u32 % m
    };
    let (classic, dynamic, random, borders) = match mode {
        "cutoff" => (0, 0, 1, 0),
        "quick" => (1, 1, 1, 4),
        "standard" => (2, 1, 2, 8),
        _ => (3, 2, 3, 8),
    };
    for i in 0..classic {
        jobs.push(Probe::new(&format!("classic_{i}"), "reasoning", CLASSIC_CANDY, 1536).answer(21))
    }
    for i in 0..dynamic {
        let mut c = [roll(7) + 5, roll(7) + 5, roll(7) + 4];
        let s = [roll(6) + 5, roll(6) + 5, roll(6) + 3];
        if manual::candy(c, s) == 21 {
            c[2] += 1
        }
        let prompt=format!("不用工具。盲袋糖果按苹果、桃、西瓜顺序，圆糖数量 {c:?}，星糖数量 {s:?}。触摸仅可分辨形状，事先指定两种形状各取多少，不放回。保证得到形状不同的一颗苹果糖和一颗桃糖，最少共取多少？只输出整数。");
        jobs.push(
            Probe::new(&format!("dynamic_{i}"), "reasoning", prompt, 1024)
                .answer(manual::candy(c, s)),
        );
    }
    if classic > 0 {
        let nums: [u32; 7] = std::array::from_fn(|_| roll(18) + 2);
        let m = [97, 101, 103, 107][roll(4) as usize];
        let trace=format!("不用工具，只输出整数。a=7，依次处理 {nums:?} 的每个值 v，索引 i 从 0 起。若 i+v 为偶数，a=(3*a+v) mod {m}，否则 a=(a XOR (5*v)) mod {m}，XOR 为按位异或。每轮上述操作后若 a 能被3整除，额外令 a=(a+i+1) mod {m}。最终 a 为多少？");
        jobs.push(Probe::new("trace", "reasoning", trace, 1024).answer(manual::trace(&nums, m)));
        jobs.push(Probe::new("matrix", "reasoning", CONSTRAINT_MATRIX, 1024));
    }
    if classic >= 2 {
        jobs.push(Probe::new("program", "reasoning", intervals::PROMPT, 1536));
        let key = format!("K{:08X}{:08X}", roll(u32::MAX), roll(u32::MAX));
        let mut text =
            "从日志中只提取 LIVE_CANARY_KEY 的值，忽略 DECOY_KEY。只返回该值。\n".to_owned();
        for n in 0..320 {
            if n == 61 {
                text += &format!("LIVE_CANARY_KEY={key}\n")
            }
            text += &format!(
                "{n:04} monitor ok DECOY_KEY=K{:08X}{:08X} tick\n",
                roll(u32::MAX),
                roll(u32::MAX)
            );
        }
        while text.len() < 16000 {
            text += ".....\n"
        }
        text += "仅返回 LIVE_CANARY_KEY 的值。";
        jobs.push(Probe::new("needle", "reasoning", text, 128).answer(key));
    }
    if api {
        for &(id, prompt) in TOKENIZER_DISCRIMINATORS {
            jobs.push(Probe::new(
                id,
                "tokenizer",
                format!("只回复 OK：{prompt}"),
                8,
            ));
        }
    }
    for i in 0..random {
        jobs.push(Probe::new(
            &format!("random_{i}"),
            "fingerprint",
            RANDOM_FINGERPRINT,
            1024,
        ))
    }
    if lp {
        for &(id, p) in BORDER_LOGPROB_PROMPTS.iter().take(borders) {
            jobs.push(Probe::new(id, "logprob", p, 1))
        }
    }
    if mode == "deep" {
        jobs.push(Probe::new("pelican", "visual", PELICAN_SVG, 4096))
    }
    jobs
}
fn plain(s: &str) -> &str {
    let s = s.trim();
    if s.starts_with("```") && s.ends_with("```") {
        if let Some((_, body)) = s.split_once('\n') {
            return body.trim_end_matches('`').trim();
        }
    }
    s
}
fn matrix(s: &str) -> usize {
    let Ok(v) = serde_json::from_str::<Value>(s) else {
        return 0;
    };
    let mut last = 0;
    let order = ["schema_version", "items", "total_weight", "checksum"]
        .iter()
        .all(|k| {
            let pat = format!("\"{k}\"");
            let Some(i) = s.find(&pat) else { return false };
            let ok = i > last && s.matches(&pat).count() == 1;
            last = i;
            ok
        });
    let mut checks = usize::from(v.as_object().is_some_and(|m| m.len() == 4) && order)
        + usize::from(v["schema_version"] == "v2");
    let Some(items) = v["items"].as_array().filter(|x| x.len() == 4) else {
        return checks;
    };
    checks += usize::from(items.iter().all(|i| {
        i.as_object().is_some_and(|m| {
            m.len() == 4
                && ["id", "code", "weight", "tag"]
                    .iter()
                    .all(|k| m.contains_key(*k))
        })
    }));
    checks += usize::from(items.iter().enumerate().all(|(i, x)| {
        x["id"] == i + 1 && x["code"] == ["ALPHA-01", "BETA-02", "GAMMA-03", "DELTA-04"][i]
    }));
    let weights: Vec<_> = items.iter().filter_map(|x| x["weight"].as_u64()).collect();
    if weights.len() != 4 || weights.iter().any(|&x| x > 29) {
        return checks;
    }
    checks += usize::from(
        weights
            .iter()
            .all(|x| matches!(*x, 11 | 13 | 17 | 19 | 23 | 29))
            && weights.windows(2).all(|a| a[0] < a[1])
            && items.iter().all(|x| x["tag"] == "prime"),
    );
    let total = weights.iter().sum::<u64>();
    checks + usize::from(v["total_weight"] == total) + usize::from(v["checksum"] == total * 7 + 4)
}
fn cutoff(s: &str) -> usize {
    // Match the supplied benchmark key only. Do not infer a training date from misses.
    let t: String = s
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '·' | '.'))
        .collect();
    [
        (t.contains("onebattleafteranother") || t.contains("一战再战"))
            && (t.contains("michaelbjordan") || t.contains("迈克尔b乔丹")),
        t.contains("macbookneo"),
        t.contains("petermagyar")
            || t.contains("pétermagyar")
            || t.contains("magyarpéter")
            || t.contains("magyarpeter")
            || t.contains("马扎尔"),
        t.contains("antonelli") || t.contains("安东内利"),
    ]
    .into_iter()
    .filter(|x| *x)
    .count()
}
fn svg(s: &str) -> (f64, usize) {
    // Structural score only. Never render, persist, or resolve any generated markup.
    let s = s.to_ascii_lowercase();
    if !s.starts_with("<svg ")
        || !s.ends_with("</svg>")
        || [
            "<script",
            "href",
            "<!",
            "<foreignobject",
            "url(",
            "javascript:",
            "onload",
            "onerror",
        ]
        .iter()
        .any(|k| s.contains(k))
    {
        return (0., 0);
    }
    let mut circles = 0;
    let mut lines = 0;
    let mut paths = 0;
    let mut body = 0;
    for tag in s.split('<').skip(1) {
        if !tag.contains('>') {
            return (0., 0);
        }
        match tag
            .split([' ', '\r', '\n', '\t', '>', '/'])
            .next()
            .unwrap_or("")
        {
            "circle" => circles += 1,
            "line" => lines += 1,
            "path" => paths += 1,
            "ellipse" | "polygon" | "rect" | "polyline" => body += 1,
            _ => (),
        }
    }
    let n = circles + lines + paths + body;
    let points = 15 * usize::from(s.contains("viewbox="))
        + 20 * usize::from(circles >= 2)
        + 20 * usize::from(lines + paths >= 4)
        + 15 * usize::from(body + paths >= 3);
    (points as f64 + (2.5 * n as f64).min(30.), n)
}
pub fn grade(q: &Probe, text: &str, tools: bool) -> Value {
    let s = plain(text);
    let (score, detail) = match q.id.as_str() {
        "matrix" => {
            let n = matrix(text);
            (100. * n as f64 / 7., format!("{n}/7"))
        }
        "program" => {
            let n = intervals::cases(s).unwrap_or(0);
            (12.5 * n as f64, format!("{n}/8"))
        }
        "cutoff_forensics" if tools => return json!({"invalid":"tool_assisted"}),
        "cutoff_forensics" => {
            let n = cutoff(s);
            (25. * n as f64, format!("{n}/4"))
        }
        "pelican" => {
            let (n, count) = svg(s);
            return json!({"score":n,"primitives":count,"passed":n>=65. && count>=8});
        }
        "needle" => (if s == q.expected { 100. } else { 0. }, "exact".into()),
        _ => {
            let answer = s
                .lines()
                .last()
                .unwrap_or("")
                .rsplit([':', '：'])
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(['*', '`', '。', '.']);
            (if answer == q.expected { 100. } else { 0. }, "exact".into())
        }
    };
    json!({"score":score,"detail":detail,"passed":score>=99.99})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suites() {
        for (mode, n) in [("cutoff", 7), ("quick", 15), ("standard", 23), ("deep", 27)] {
            assert_eq!(plan(mode, 42, true, true).len(), n)
        }
        assert_eq!(manual::candy([7, 9, 8], [7, 6, 4]), 21);
        let jobs = plan("deep", 354, false, false);
        let needle = jobs.iter().find(|j| j.id == "needle").unwrap();
        assert!(
            needle.prompt.len() >= 16000 && needle.prompt.matches(&needle.expected).count() == 1
        );
        assert_eq!(grade(needle, &needle.expected, false)["score"], 100.0);
        assert!(jobs
            .iter()
            .filter(|q| q.id.starts_with("dynamic"))
            .all(|q| q.expected != "21"));
    }
    #[test]
    fn safe_scoring() {
        let q = plan("quick", 4, false, false).remove(0);
        assert_eq!(grade(&q, "UNKNOWN", true)["invalid"], "tool_assisted");
        assert_eq!(
            cutoff("一战再战 迈克尔·B·乔丹 MacBook Neo Péter Magyar Antonelli"),
            4
        );
        assert_eq!(svg("<svg onload='x'></svg>").0, 0.);
        assert!(svg("<svg viewBox='0 0 400 300'><circle/><circle/><path/><path/><path/><path/><line/><rect/></svg>").0>=65.);
        let sample = r#"{"schema_version":"v2","items":[{"id":1,"code":"ALPHA-01","weight":11,"tag":"prime"},{"id":2,"code":"BETA-02","weight":13,"tag":"prime"},{"id":3,"code":"GAMMA-03","weight":17,"tag":"prime"},{"id":4,"code":"DELTA-04","weight":19,"tag":"prime"}],"total_weight":60,"checksum":424}"#;
        assert_eq!(matrix(sample), 7);
        assert!(matrix(&sample.replace("424", "422")) < 7);
        assert_eq!(matrix(&format!("```json\n{sample}\n```")), 0)
    }
}
