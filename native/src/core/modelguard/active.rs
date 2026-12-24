use super::{engine, history, input, probes, provider::Target, Outcome};
use serde_json::json;
pub fn run(pair: bool) -> Outcome<String> {
    if unsafe { super::IsUserAnAdmin() } != 0 {
        return Err("请使用普通权限的模型检测入口运行主动测试".into());
    }
    let mode = input("cutoff 知识 / quick 快速 / standard 标准 / deep 深度，回车快速 > ")?;
    let mode = if mode.is_empty() { "quick" } else { &mode };
    if !matches!(mode, "cutoff" | "quick" | "standard" | "deep") {
        return Err("模式无效".into());
    }
    println!("请使用你信任的模型服务。CLI 由本机已安装的客户端处理，可能读取其配置并执行工具。");
    let a = Target::ask()?;
    let b = if pair {
        println!("请填写对照目标 B");
        Some(Target::ask()?)
    } else {
        None
    };
    let base = if pair {
        None
    } else {
        history::pick("指定参考基线序号或 JSON，回车不使用 > ")?
            .map(|p| history::load(&p))
            .transpose()?
    };
    if let Some(r) = &base {
        if r["mode"] != mode
            || r["engine"] != "ai-guard-rust-1"
            || r["incomplete"] == true
            || r["target"]["provider"] == "mock"
        {
            return Err("请使用同模式、已完成的 AI Guard Rust 主动检测报告作为基线".into());
        }
    }
    let seed = base
        .as_ref()
        .and_then(|r| r["seed"].as_u64())
        .unwrap_or_else(history::stamp);
    let mut plan = vec![];
    for target in std::iter::once(&a).chain(b.as_ref()) {
        let jobs = probes::plan(mode, seed, target.api(), target.kind == "chat");
        println!(
            "目标 {} · {} · {} · 最多 {} 次调用 · 密钥环境变量 {}",
            target.model,
            target.kind,
            target.base,
            jobs.len(),
            if target.key_var.is_empty() {
                "无"
            } else {
                &target.key_var
            }
        );
        plan.push((target, jobs))
    }
    if input("将向以上目标发送合成题目，可能消耗额度。输入 RUN 开始，其他取消 > ")? != "RUN"
    {
        return Ok("已取消，未发出请求".into());
    }
    let mut reference = base;
    let mut out = String::new();
    for (t, jobs) in plan {
        let mut result = engine::run(
            &t.model,
            &t.kind,
            mode,
            seed,
            &jobs,
            reference.as_ref(),
            |q| t.invoke(q),
        )?;
        result["settings"] = json!({"effort":t.effort,"stream":t.stream,"planned":jobs.len()});
        if let Some(b) = &reference {
            if result["settings"] != b["settings"] {
                out += "\n注意：两份报告的推理或采样参数不同。\n"
            }
        }
        let s = history::publish(&result)?;
        println!("{s}");
        if result["telemetry"]["success_calls"].as_u64() == Some(0) {
            return Err("无有效回复".into());
        }
        if result["incomplete"] != true {
            reference = Some(result)
        } else {
            reference = None;
            out += "\n存在未完成的检查，不能作为后续自动对比基线。"
        }
    }
    Ok(out)
}
pub fn compare(args: &[String]) -> Outcome<String> {
    match args {
        [a, b] => history::compare(a.as_ref(), b.as_ref()),
        _ => Err("用法：--model-check compare 参考.json 待测.json".into()),
    }
}
