use super::*;
fn target() -> Target {
    Target {
        kind: "chat".into(),
        model: "fixture".into(),
        stream: false,
        effort: String::new(),
        key_var: String::new(),
        base: "http://127.0.0.1:1/v1".into(),
    }
}
fn reply(text: impl ToString) -> Outcome<Reply> {
    let mut r = Reply::default();
    r.text = text.to_string();
    Ok(r)
}
fn enroll() -> Value {
    let mut idx = 0;
    execute("kbf", &target(), None, None, 10, 0, |_, _| {
        let i = idx;
        idx += 1;
        reply(1800 + if i < 80 { i / 2 } else { i - 80 })
    })
    .unwrap()
}
#[test]
fn knowledge_validity_and_notifications() {
    let a = enroll();
    assert_eq!(a["audit"]["stable"], 40);
    assert_eq!(a["telemetry"]["total_calls"], 120);
    reference("kbf", &target(), &a, false).unwrap();
    for (offset, status) in [(0, "NO_SIGNAL"), (1, "DIFFERENT")] {
        let mut n = 0;
        let b = execute("kbf", &target(), Some(&a), None, 11, 0, |_, _| {
            n += 1;
            reply(1799 + n + offset)
        })
        .unwrap();
        assert_eq!(b["verdict"], status);
        let report = super::super::report::parse(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(report.notification.is_some(), offset == 1);
        assert!(report.summary.contains("KBF"));
    }
    let v = execute("kbf", &target(), Some(&a), None, 12, 0, |_, _| reply("N/A")).unwrap();
    assert_eq!(v["verdict"], "PARTIAL");
    assert!(summary(&v).unwrap().notification.is_none());
}
#[test]
fn reject_invalid_reference() {
    let mut a = enroll();
    assert!(reference("dfa", &target(), &a, false).is_err());
    let mut other = target();
    other.model = "other".into();
    assert!(reference("kbf", &other, &a, false).is_err());
    a["audit"]["self_errors"] = json!(85);
    assert!(reference("kbf", &target(), &a, false).is_err());
    let v = execute("kbf", &target(), None, None, 0, 0, |_, _| reply(2000)).unwrap();
    assert_eq!(v["verdict"], "PARTIAL");
}
#[test]
fn effort_pairs_and_stop() {
    let mut t = target();
    assert!(plan("swap", &t, None).is_err());
    t.effort = "high".into();
    let mut seen = vec![];
    let v = execute("swap", &t, None, None, 131, 0x55, |q, h| {
        seen.push((h, q.prompt.clone()));
        reply(if h {
            q.expected.clone()
        } else {
            "999999".into()
        })
    })
    .unwrap();
    assert_eq!(v["verdict"], "ADVANTAGE");
    assert_eq!(seen.len(), 14);
    for (i, p) in seen.chunks_exact(2).enumerate() {
        assert_eq!(p[0].1, p[1].1);
        assert_eq!(p[0].0, i % 2 == 0);
        assert_ne!(p[0].0, p[1].0);
    }
    for (ans, state, n) in [("0", "INCONCLUSIVE", 48), ("missing", "PARTIAL", 8)] {
        let v = execute("swap", &t, None, None, 130, 321, |_, _| reply(ans)).unwrap();
        assert_eq!(v["verdict"], state);
        assert_eq!(v["telemetry"]["total_calls"], n);
    }
}
#[test]
fn distribution_and_mixture() {
    let run = |x: usize, b: Option<&Value>, c: Option<&Value>| {
        let mut n = 0;
        execute("dfa", &target(), b, c, 1, 0, |_, _| {
            n += 1;
            reply(if n <= 5 * x { "A" } else { "B" })
        })
        .unwrap()
    };
    let a = run(50, None, None);
    let b = run(0, None, None);
    assert_eq!(run(50, Some(&a), Some(&b))["verdict"], "NO_SIGNAL");
    let y = run(30, Some(&a), Some(&b));
    assert_eq!(y["verdict"], "DIFFERENT");
    assert_eq!(y["audit"]["fit_pct"], 40);
    assert!(run(30, Some(&a), None)["audit"]["fit_pct"].is_null());
    assert_eq!(
        execute("dfa", &target(), None, None, 1, 0, |_, _| reply("bad")).unwrap()["verdict"],
        "PARTIAL"
    );
}
#[test]
fn no_retry_on_transport_error() {
    for mode in ["kbf", "dfa", "swap"] {
        let mut t = target();
        if mode == "swap" {
            t.effort = "high".into()
        }
        let mut n = 0;
        assert!(execute(mode, &t, None, None, 1, 1, |_, _| {
            n += 1;
            Err("transport".into())
        })
        .is_err());
        assert_eq!(n, 1);
    }
}
#[test]
fn reject_returned_model_change() {
    let mut calls = 0;
    let v = execute("dfa", &target(), None, None, 1, 0, |_, _| {
        calls += 1;
        let mut r = Reply::default();
        r.model = "fixture-mini".into();
        Ok(r)
    });
    assert!(v.is_err());
    assert_eq!(calls, 1);
    assert!(demo().unwrap().contains("3/3"));
}
