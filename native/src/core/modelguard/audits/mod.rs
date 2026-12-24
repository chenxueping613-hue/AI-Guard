//! Opt-in statistical audits. No automatic baseline enrollment or background requests.
mod dfa;
mod kbf;
mod swap;
#[cfg(test)]
mod tests;
use super::{history, input, label, probes::Probe, provider::Target, wire::Reply, Outcome};
use serde_json::{json, Value};
const ENGINE: &str = "guard-audit-1";
type Sender<'a> = dyn FnMut(&Probe, bool) -> Outcome<Reply> + 'a;
fn job(suite: &'static str, prompt: String, limit: u32) -> Probe {
    Probe {
        id: suite.into(),
        suite,
        prompt,
        limit,
        expected: String::new(),
    }
}
fn reference(mode: &str, t: &Target, v: &Value, candidate: bool) -> Outcome<()> {
    if v["engine"] != ENGINE
        || v["mode"] != mode
        || v["audit"]["state"] != "REFERENCE"
        || v["verdict"] != "REFERENCE"
        || v["seed"].as_u64().is_none()
        || (candidate && v["target"]["model"] == t.model)
        || v["target"]["provider"] != t.kind
        || v["settings"]["stream"] != t.stream
        || v["settings"]["effort"] != t.effort
        || (!candidate && v["target"]["model"] != t.model)
        || v["incomplete"] != false
    {
        return Err(
            "需选择相同方法、接口和设置的可信参考指纹，主基线须同名型号，候选指纹须不同型号".into(),
        );
    }
    if mode == "kbf" {
        kbf::budget(Some(&v["audit"]))?;
    } else {
        dfa::parse(&v["audit"])?;
    }
    Ok(())
}
fn pick(mode: &str, t: &Target, candidate: bool) -> Outcome<Option<Value>> {
    let prompt = if candidate {
        "可选：候选替代型号的 DFA 参考报告，回车不估算比例 > "
    } else {
        "可信参考报告序号或 JSON 路径 > "
    };
    let Some(path) = history::pick(prompt)? else {
        if candidate {
            return Ok(None);
        }
        return Err("未选择可信基线".into());
    };
    let v = history::load(&path)?;
    reference(mode, t, &v, candidate)?;
    println!(
        "已选参考 {} · {}",
        label(v["target"]["model"].as_str()),
        path.display()
    );
    Ok(Some(v))
}
fn plan(mode: &str, t: &Target, base: Option<&Value>) -> Outcome<usize> {
    if mode == "swap" {
        if !matches!(t.kind.as_str(), "chat" | "responses" | "codex")
            || !matches!(t.effort.as_str(), "medium" | "high" | "xhigh")
        {
            return Err(
                "SWAP 需 chat、responses 或 codex，选择 medium/high/xhigh 与 low 对照".into(),
            );
        }
        return Ok(swap::PAIRS * 2);
    }
    if !t.effort.is_empty() {
        return Err("KBF 和 DFA 的推理档位请留空，使用接口默认设置".into());
    }
    match mode {
        "kbf" => kbf::budget(base.map(|b| &b["audit"])),
        "dfa" => Ok(dfa::BUDGET),
        _ => Err("未知检测".into()),
    }
}
fn execute(
    mode: &str,
    t: &Target,
    base: Option<&Value>,
    candidate: Option<&Value>,
    seed: u64,
    order: u32,
    mut call: impl FnMut(&Probe, bool) -> Outcome<Reply>,
) -> Outcome<Value> {
    let planned = plan(mode, t, base)?;
    let mut calls = 0;
    let mut send = |q: &Probe, paid: bool| {
        calls += 1;
        eprint!("\r{mode} · {calls}/{planned}     ");
        let r = call(q, paid)?;
        if !r.model.is_empty()
            && r.model != "未标明"
            && !super::report::same_model(&t.model, &r.model)
        {
            return Err(format!(
                "请求 {} 与返回 {} 型号不同，已停止统计，若为别名请先核对",
                t.model,
                label(Some(&r.model))
            )
            .into());
        }
        Ok(r)
    };
    let b = base.map(|v| &v["audit"]);
    let a = match mode {
        "swap" => swap::run(seed, order, &mut send)?,
        "kbf" => kbf::run(b, &mut send)?,
        "dfa" => dfa::run(
            b.map(dfa::parse).transpose()?.as_ref(),
            candidate
                .map(|v| dfa::parse(&v["audit"]))
                .transpose()?
                .as_ref(),
            &mut send,
        )?,
        _ => return Err("未知检测".into()),
    };
    eprintln!();
    let state = a["state"].as_str().ok_or("缺少检测状态")?;
    Ok(
        json!({"engine":ENGINE,"mode":mode,"seed":seed,"audit":a,"target":{"model":t.model,"provider":t.kind},
 "candidate":candidate.map(|v|label(v["target"]["model"].as_str())),
 "reference_seed":base.and_then(|v|v["seed"].as_u64()),
 "settings":{"effort":t.effort,"stream":t.stream,"planned":planned},
 "telemetry":{"total_calls":calls,"success_calls":calls},"incomplete":state=="PARTIAL","verdict":state}),
    )
}
pub fn run(mode: &str) -> Outcome<String> {
    if unsafe { super::IsUserAnAdmin() } != 0 {
        return Err("请使用普通权限运行".into());
    }
    let enroll = if mode == "swap" {
        println!("SWAP 将同一目标所选档位与 low 配对。选 chat、responses 或 codex，档位 medium/high/xhigh。");
        false
    } else {
        println!("首次使用先在可信服务建立基线。推理档位留空，复测时使用相同设置。");
        match input("1 建立参考指纹 / 2 对照检测 / 回车退出 > ")?.as_str() {
            "1" => true,
            "2" => false,
            _ => return Ok("已取消".into()),
        }
    };
    println!(
        "仅使用可信服务或客户端。CLI 可能使用账号和工具。每次请求可能付费，遇到传输错误即停止。"
    );
    let t = Target::ask()?;
    plan(mode, &t, None)?;
    let base = if !enroll && mode != "swap" {
        pick(mode, &t, false)?
    } else {
        None
    };
    let candidate = if mode == "dfa" && !enroll {
        pick(mode, &t, true)?
    } else {
        None
    };
    let limit = plan(mode, &t, base.as_ref())?;
    println!(
        "{} · {} · {} · {} · 最多 {limit} 次请求 · 密钥变量 {} · 档位 {}",
        mode.to_uppercase(),
        t.kind,
        t.model,
        t.base,
        if t.key_var.is_empty() {
            "无"
        } else {
            &t.key_var
        },
        if mode == "swap" {
            format!("{} / low", t.effort)
        } else {
            "接口默认".into()
        }
    );
    if input("确认请求数和费用后输入 RUN，其他取消 > ")? != "RUN" {
        return Ok("已取消，未发出请求".into());
    }
    let seed = history::stamp();
    let order = if mode == "swap" {
        use std::hash::{BuildHasher, RandomState};
        RandomState::new().hash_one(seed) as u32
    } else {
        0
    };
    let mut low = t.clone();
    low.effort = "low".into();
    let v = execute(
        mode,
        &t,
        base.as_ref(),
        candidate.as_ref(),
        seed,
        order,
        |q, paid| {
            if mode == "swap" && !paid {
                low.invoke(q)
            } else {
                t.invoke(q)
            }
        },
    )?;
    history::publish(&v)
}
pub fn demo() -> Outcome<String> {
    let mut i = 0;
    let answer = |text: String| {
        let mut r = Reply::default();
        r.text = text;
        Ok(r)
    };
    let b = kbf::run(None, &mut |_, _| {
        let y = 1800 + if i < 80 { i / 2 } else { i - 80 };
        i += 1;
        answer(y.to_string())
    })?;
    let k = kbf::run(Some(&b), &mut |_, _| answer("2001".into()))?;
    let s = swap::run(123, 0x55, &mut |q, h| {
        answer(if h {
            q.expected.clone()
        } else {
            "99999".into()
        })
    })?;
    let mut n = 0;
    let d = dfa::run(
        Some(&[[50, 0, 0]; 5]),
        Some(&[[0, 50, 0]; 5]),
        &mut |_, _| {
            n += 1;
            answer(if n <= 150 { "A".into() } else { "B".into() })
        },
    )?;
    if k["state"] != "DIFFERENT"
        || s["state"] != "ADVANTAGE"
        || s["wins"] != 7
        || d["state"] != "DIFFERENT"
        || d["fit_pct"] != 40
    {
        return Err("统计自检未通过".into());
    }
    Ok("统计模拟 3/3 通过 · KBF 检出差异 · SWAP 7 对提前停止 · DFA 已知混合 40%，拟合 40%".into())
}
pub fn summary(v: &Value) -> Outcome<super::report::Report> {
    let a = &v["audit"];
    let mode = match v["mode"].as_str() {
        Some("kbf") => "KBF",
        Some("swap") => "SWAP",
        Some("dfa") => "DFA",
        _ => return Err("统计报告类型无效".into()),
    };
    let model = label(v["target"]["model"].as_str());
    let reason = match a["state"].as_str() {
        Some("REFERENCE") => "已建立参考指纹",
        Some("PARTIAL") => "有效样本不足或参考波动过大，不能判定",
        Some("DIFFERENT") => "与参考行为有显著差异",
        Some("NO_SIGNAL") => "未检出显著差异，不等于确认身份",
        Some("ADVANTAGE") => "高档在本题组有显著优势",
        Some("INCONCLUSIVE") => "档位优势证据不足，不能推断降档",
        _ => return Err("无效统计状态".into()),
    };
    let n = |k: &str| a[k].as_u64().unwrap_or_default();
    let f = |k: &str| a[k].as_f64().unwrap_or_default();
    let mut s = format!(
        "{mode} · {model} · {reason} · 完成 {} 次请求",
        v["telemetry"]["success_calls"].as_u64().unwrap_or_default()
    );
    match mode{
 "SWAP"=>s+=&format!("\n  {} 对 low · 胜 {} 负 {} 平 {} 无效 {} · e={:.3}，停止界限 20。不能据此认证具体预算。",label(v["settings"]["effort"].as_str()),n("wins"),n("losses"),n("ties"),n("invalid"),f("e")),
 "KBF"=>{
 s+=&format!("\n  稳定题 {} · 自测差异 {} · 99% 误差上界 {:.2}%",n("stable"),n("self_errors"),100.*f("p0"));
 if a["valid"].is_number(){s+=&format!(" · 有效 {} · 差异 {}",n("valid"),n("differences"))}
 },
 _=>{
 s+=&format!("\n  5 题各 50 次 · 异常格式 {} · 精确检验 + Cauchy 合并，另需单题 p ≤ 0.01",n("invalid"));
 if let Some(p)=a["fit_pct"].as_u64(){s+=&format!("\n  假设只有两种型号、固定比例独立路由，候选 {} 的最佳拟合占比 {p}%（非实测流量）",label(v["candidate"].as_str()))}
 }}
    if matches!(a["state"].as_str(), Some("DIFFERENT" | "NO_SIGNAL")) {
        s += &format!(
            "\n  p={:.4e} · 单次阈值 0.05。版本、缓存、参数或路由均可能影响结果，不证明换模。",
            f("p")
        )
    }
    let notification =
        (a["state"] == "DIFFERENT" && v["target"]["provider"] != "mock").then(|| {
            crate::event::Event::new(
                "模型检测",
                crate::event::Kind::Model {
                    reason: format!("{mode} {reason}"),
                    model,
                },
            )
        });
    Ok(super::report::Report {
        summary: s,
        notification,
    })
}
