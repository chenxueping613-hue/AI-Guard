//! Real WinHTTP exchanges against loopback only. No live accounts or paid requests.
use super::{engine, metrics, probes::plan, provider::Target, report};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};
fn target(kind: &str, base: &str) -> Target {
    Target {
        kind: kind.into(),
        base: base.into(),
        model: "gpt-fixture".into(),
        effort: String::new(),
        stream: true,
        key_var: String::new(),
    }
}
use super::demo::reply;
fn check(profile: &str, base: Option<&Value>) -> Value {
    let list = plan("deep", 44, true, true);
    engine::run("gpt-fixture", "mock", "deep", 44, &list, base, |q| {
        Ok(reply(q, profile))
    })
    .unwrap()
}
#[test]
fn decision_rules() {
    let a = check("normal", None);
    assert_eq!(a["verdict"], "HEALTHY");
    assert_eq!(a["telemetry"]["output_stops"], 0);
    assert_eq!(a["telemetry"]["success_calls"], 27);
    let b = Some(&a);
    for (name, verdict) in [
        ("normal", "HEALTHY"),
        ("swap", "MODEL_MISMATCH_OR_SWAPPED"),
        ("truncated", "SUSPECTED_TRUNCATION"),
        ("clipped", "SUSPECTED_TRUNCATION"),
        ("drift", "SUSPECTED_DEGRADED"),
        ("flat", "SUSPECTED_DEGRADED"),
        ("older", "SUSPECTED_DEGRADED"),
        ("digits", "SUSPECTED_DEGRADED"),
    ] {
        let v = check(name, b);
        assert_eq!(v["verdict"], verdict, "{name}");
        let r = report::parse(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(r.notification.is_none());
        assert!(r.summary.contains("8/8"));
    }
}
#[test]
fn knowledge_age_and_intentional_ab_are_not_downgrades() {
    let no_base = check("older", None);
    assert_eq!(no_base["verdict"], "KNOWLEDGE_UNCERTAIN");
    let mut other = check("normal", None);
    other["target"]["model"] = json!("other");
    other["telemetry"]["returned_models"] = json!({"other":27});
    let mut mixed = check("drift", Some(&other));
    assert_eq!(mixed["cross_target"], true);
    assert_eq!(mixed["verdict"], "HEALTHY");
    assert_eq!(
        mixed["baseline_diff"]["logprob_comparison"]["drifted"],
        true
    );
    mixed["target"]["provider"] = json!("chat");
    assert!(report::parse(&serde_json::to_vec(&mixed).unwrap())
        .unwrap()
        .notification
        .is_none());
}
#[test]
fn unavailable_data_and_failure() {
    let jobs = plan("quick", 0, true, true);
    let mut attempts = 0;
    assert!(engine::run("sample", "chat", "quick", 0, &jobs, None, |_| {
        attempts += 1;
        Err("offline".into())
    })
    .is_err());
    assert_eq!(attempts, 3);
    let r = engine::run("gpt-fixture", "chat", "quick", 0, &jobs, None, |q| {
        let mut v = reply(q, "normal");
        v.alts = Value::Null;
        v.tokens = None;
        v.tool = q.suite == "cutoff";
        Ok(v)
    })
    .unwrap();
    assert_eq!(r["verdict"], "PARTIAL");
    assert!(r["suite_scores"]["cutoff"].is_null());
    let c = metrics::compare(&r, &r);
    assert_eq!(c["tokenizer_comparison"]["comparable"], false);
    assert_eq!(c["logprob_comparison"]["comparable"], false);
}
fn serve(expected: Vec<(String, String, String)>) -> (String, thread::JoinHandle<()>) {
    let sock = TcpListener::bind("127.0.0.1:0").unwrap();
    sock.set_nonblocking(true).unwrap();
    let url = format!("http://{}/v1", sock.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for (route, prompt, body) in expected {
            let now = Instant::now();
            let mut conn = loop {
                if let Ok((stream, _)) = sock.accept() {
                    break stream;
                }
                assert!(now.elapsed().as_secs() < 12);
                thread::sleep(Duration::from_millis(2));
            };
            // Winsock can inherit nonblocking mode from the listener.
            conn.set_nonblocking(false).unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut rd = BufReader::new(&mut conn);
            let mut header = String::new();
            rd.read_line(&mut header).unwrap();
            assert!(header.starts_with(&format!("POST /v1/{route} ")));
            let mut len = 0;
            loop {
                header.clear();
                assert!(rd.read_line(&mut header).unwrap() > 0);
                if header == "\r\n" {
                    break;
                }
                if let Some(s) = header.to_lowercase().strip_prefix("content-length:") {
                    len = s.trim().parse::<usize>().unwrap()
                }
                assert!(!header.to_lowercase().starts_with("authorization:"));
            }
            assert!((1..65536).contains(&len));
            let mut raw = vec![0; len];
            rd.read_exact(&mut raw).unwrap();
            let obj: Value = serde_json::from_slice(&raw).unwrap();
            assert_eq!(
                obj["messages"][0]["content"]
                    .as_str()
                    .or(obj["input"].as_str())
                    .or(obj["contents"][0]["parts"][0]["text"].as_str()),
                Some(prompt.as_str())
            );
            if body == "redirect" {
                write!(conn,"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            } else {
                let ct = if body.starts_with("data:") {
                    "text/event-stream"
                } else {
                    "application/json"
                };
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        }
    });
    (url, handle)
}
#[test]
fn unsupported_probabilities_preserve_visual_check() {
    let jobs = plan("deep", 173, true, true);
    let v = engine::run("gpt-fixture", "chat", "deep", 173, &jobs, None, |q| {
        if q.suite == "logprob" {
            return Err("HTTP 422".into());
        }
        Ok(reply(q, "normal"))
    })
    .unwrap();
    assert_eq!(v["telemetry"]["skipped_calls"], 7);
    assert_eq!(v["telemetry"]["error_calls"], 1);
    assert_eq!(v["verdict"], "PARTIAL");
    assert!(v["suite_scores"]["visual"].is_number());
}
#[test]
fn deep_loopback() {
    let jobs = plan("deep", 173, true, true);
    let responses=jobs.iter().map(|q|{
 let r=reply(q,"normal");
 let usage=json!({"prompt_tokens":r.tokens,"completion_tokens":r.output});
 let body=if matches!(q.suite,"logprob"|"tokenizer"){
 json!({"model":r.model,"usage":usage,"choices":[{"message":{"content":r.text},"finish_reason":"length","logprobs":{"content":[{"top_logprobs":r.alts}]}}]}).to_string()
 }else{
 let v=json!({"model":r.model,"choices":[{"delta":{"content":r.text}}],"usage":usage});
 format!("data: {v}\n\ndata: [DONE]\n\n")
 };
 ("chat/completions".into(),q.prompt.clone(),body)
 }).collect();
    let (base, server) = serve(responses);
    let t = target("chat", &base);
    let v = engine::run(&t.model, &t.kind, "deep", 173, &jobs, None, |q| t.invoke(q)).unwrap();
    server.join().unwrap();
    assert_eq!(v["verdict"], "HEALTHY");
    assert_eq!(v["telemetry"]["success_calls"], 27);
    assert_eq!(
        v["signals"]["logprob"]["items"].as_array().unwrap().len(),
        8
    );
    assert_eq!(v["suite_scores"]["reasoning"], 100.0);
    assert_eq!(v["signals"]["tokenizer"]["deltas"]["digits_run"], 21);
    assert!(v["telemetry"]["avg_ttft_ms"].is_number());
}
#[test]
fn alternative_routes() {
    let q = plan("quick", 4, true, false).remove(0);
    let cases=[
 ("responses","responses","data: {\"type\":\"response.output_text.delta\",\"delta\":\"OK\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{\"model\":\"test\",\"usage\":{\"input_tokens\":3}}}\n\n"),
 ("anthropic","messages","data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":3}}}\n\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"text\":\"OK\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n"),
 ("gemini","models/gpt-fixture:streamGenerateContent?alt=sse","data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"OK\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":3}}\n\n"),
 ("chat","chat/completions","redirect")
 ];
    let (url, s) = serve(
        cases
            .iter()
            .map(|(_, route, body)| (route.to_string(), q.prompt.clone(), body.to_string()))
            .collect(),
    );
    for (kind, _, _) in cases {
        let r = target(kind, &url).invoke(&q);
        if kind == "chat" {
            assert!(r.err().unwrap().to_string().contains("302"))
        } else {
            let r = r.unwrap();
            assert_eq!(r.text, "OK");
            assert_eq!(r.tokens, Some(3))
        }
    }
    s.join().unwrap();
}
