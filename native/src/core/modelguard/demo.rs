//! Synthetic regression scenarios, never sent to a provider or stored as history.
use super::{
    engine,
    probes::{plan, Probe},
    wire::Reply,
    Outcome,
};
use serde_json::json;
pub(super) fn reply(q: &Probe, profile: &str) -> Reply {
    let mut r = Reply::default();
    r.model = if profile == "swap" {
        "gpt-fixture-mini"
    } else {
        "gpt-fixture"
    }
    .into();
    r.tokens = Some(match q.id.as_str() {
        "base_ctrl" => 6,
        "digits_run" if profile == "digits" => 70,
        "digits_run" => 27,
        _ => 20,
    });
    r.output = Some(24);
    r.ms = 100.;
    r.reasoning = Some(if profile == "truncated" { 516 } else { 398 });
    r.capped = q.suite == "logprob";
    r.text=match q.id.as_str(){
 "cutoff_forensics" if profile=="older"=>"UNKNOWN".into(),
 "cutoff_forensics"=>"One Battle After Another Michael B Jordan, MacBook Neo, Péter Magyar, Antonelli".into(),
 "matrix"=>r#"{"schema_version":"v2","items":[{"id":1,"code":"ALPHA-01","weight":11,"tag":"prime"},{"id":2,"code":"BETA-02","weight":13,"tag":"prime"},{"id":3,"code":"GAMMA-03","weight":17,"tag":"prime"},{"id":4,"code":"DELTA-04","weight":19,"tag":"prime"}],"total_weight":60,"checksum":424}"#.into(),
 "program"=>r#"{"sort":"asc","join":["<=","a","e"],"end":["max","e","b"],"weight":["+","w","v"],"keep":[">","w",0]}"#.into(),
 "pelican"=>"<svg viewBox='0 0 400 300'><circle/><circle/><path/><path/><path/><path/><line/><rect/></svg>".into(),
 "needle" if profile=="clipped"=>"DECOY".into(),
 _ if q.suite=="fingerprint"=>(1..=150).map(|i|if profile=="flat"{"5".into()}else{(1+((i*i*53+i*17)%355)).to_string()}).collect::<Vec<_>>().join(","),
 _ if q.suite=="logprob"=>{r.alts=json!([{"token":"A","logprob":if profile=="drift"{-0.8}else{-0.1}},{"token":"B","logprob":-2.0}]);"A".into()},
 _ if q.suite=="tokenizer"=>"OK".into(),
 _=>q.expected.clone()
 };
    r
}

pub fn run() -> Outcome<String> {
    let jobs = plan("deep", 44, true, true);
    let baseline = engine::run("gpt-fixture", "mock", "deep", 44, &jobs, None, |q| {
        Ok(reply(q, "normal"))
    })?;
    let mut result = "离线自检 · 合成样本 · 不代表正在使用的模型".to_owned();
    let mut passed = 0;
    for (scenario, name, expected) in [
        ("normal", "基线一致", "HEALTHY"),
        ("swap", "返回型号变化", "MODEL_MISMATCH_OR_SWAPPED"),
        ("truncated", "推理边界聚集", "SUSPECTED_TRUNCATION"),
        ("clipped", "长上下文丢失", "SUSPECTED_TRUNCATION"),
        ("older", "固定知识题失分", "SUSPECTED_DEGRADED"),
        ("digits", "数字分词变化", "SUSPECTED_DEGRADED"),
        ("flat", "随机数指纹变化", "SUSPECTED_DEGRADED"),
        ("drift", "概率漂移", "SUSPECTED_DEGRADED"),
    ] {
        let v = engine::run(
            "gpt-fixture",
            "mock",
            "deep",
            44,
            &jobs,
            Some(&baseline),
            |q| Ok(reply(q, scenario)),
        )?;
        if v["verdict"] != expected {
            return Err(format!("模拟自检失败 · {name}").into());
        }
        passed += 1;
        result += &format!("\n  通过  {name}");
    }
    Ok(format!(
        "{result}\n{passed}/8 通过 · 无网络调用，未保存模拟报告\n{}",
        super::audits::demo()?
    ))
}
