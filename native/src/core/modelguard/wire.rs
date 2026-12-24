//! Provider-neutral bounded response collector. No request keys or raw transcripts in reports.
use super::{label, metrics, Outcome};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Reply {
    pub text: String,
    pub model: String,
    pub tokens: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
    pub tool: bool,
    pub capped: bool,
    pub thinking: bool,
    pub encrypted: bool,
    pub tier: String,
    pub fingerprint: String,
    pub alts: Value,
    pub first: Option<f64>,
    pub gaps: Vec<f64>,
    pub ms: f64,
    last: Option<f64>,
    buffer: Vec<u8>,
    sse: bool,
    finished: bool,
}
fn token_hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))[..24].to_string()
}
impl Reply {
    pub fn probability(&self, id: &str) -> Option<Value> {
        let mut alts: Vec<_> = self
            .alts
            .as_array()?
            .iter()
            .filter_map(|v| {
                let p = v["logprob"].as_f64()?;
                if !(-1000.0..=0.).contains(&p) {
                    return None;
                }
                Some((token_hash(v["token"].as_str()?), p))
            })
            .take(5)
            .collect();
        alts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (tok, lp) = alts.first()?;
        Some(json!({"prompt_id":id,"top1_token":tok,"top1_logprob":lp,
 "top_alternatives":alts.iter().map(|(t,p)|json!({"token":t,"logprob":p})).collect::<Vec<_>>() }))
    }
    fn append(&mut self, s: &str, ms: f64) {
        if s.is_empty() {
            return;
        }
        self.first.get_or_insert(ms);
        if let Some(prev) = self.last.replace(ms) {
            if self.gaps.len() < 8192 {
                self.gaps.push(ms - prev)
            }
        }
        self.text += s
    }
    fn usage(&mut self, u: &Value) {
        let count = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| u.pointer(k)?.as_u64())
                .filter(|x| *x <= 1_000_000_000)
        };
        self.tokens =
            count(&["/input_tokens", "/prompt_tokens", "/promptTokenCount"]).or(self.tokens);
        self.output = count(&[
            "/output_tokens",
            "/completion_tokens",
            "/candidatesTokenCount",
        ])
        .or(self.output);
        self.reasoning = count(&[
            "/output_tokens_details/reasoning_tokens",
            "/completion_tokens_details/reasoning_tokens",
            "/reasoning_output_tokens",
            "/reasoning_tokens",
            "/thoughtsTokenCount",
        ])
        .or(self.reasoning);
    }
    pub fn absorb(&mut self, v: &Value, ms: f64) -> Outcome<()> {
        if v["is_error"] == true
            || !v["error"].is_null()
            || matches!(
                v["type"].as_str(),
                Some("error" | "response.failed" | "turn.failed")
            )
        {
            return Err("模型返回错误".into());
        }
        for item in [v, &v["message"], &v["response"]] {
            if let Some(m) = item["model"].as_str().or(item["modelVersion"].as_str()) {
                self.model = label(Some(m))
            }
            if let Some(t) = item["service_tier"].as_str() {
                self.tier = label(Some(t))
            }
            if let Some(f) = item["system_fingerprint"].as_str() {
                self.fingerprint = token_hash(f)
            }
            self.usage(&item["usage"]);
            self.usage(&item["usageMetadata"]);
            if item["incomplete_details"]["reason"] == "max_output_tokens"
                || item["stop_reason"] == "max_tokens"
            {
                self.capped = true
            }
        }
        let c = &v["choices"][0];
        let gem = &v["candidates"][0];
        for end in [
            &c["finish_reason"],
            &v["delta"]["stop_reason"],
            &gem["finishReason"],
        ] {
            self.capped |= matches!(end.as_str(), Some("length" | "MAX_TOKENS" | "max_tokens"));
            self.tool |= matches!(
                end.as_str(),
                Some("tool_calls" | "function_call" | "tool_use")
            );
            self.finished |= end.is_string();
        }
        if !c["logprobs"]["content"][0]["top_logprobs"].is_null() {
            self.alts = c["logprobs"]["content"][0]["top_logprobs"].clone()
        }
        for obj in [
            &c["message"],
            &c["delta"],
            &v["delta"],
            &v["content_block"],
            &v["item"],
        ] {
            self.thinking |= matches!(
                obj["type"].as_str(),
                Some("thinking" | "thinking_delta" | "reasoning")
            ) || obj["reasoning_content"].is_string();
            self.encrypted |=
                obj["encrypted_content"].is_string() || obj["type"] == "redacted_thinking";
            self.tool |= obj["tool_calls"].as_array().is_some_and(|v| !v.is_empty())
                || !obj["function_call"].is_null()
                || matches!(
                    obj["type"].as_str(),
                    Some(
                        "tool_use"
                            | "web_search_call"
                            | "function_call"
                            | "command_execution"
                            | "mcp_tool_call"
                    )
                );
        }
        let kind = v["type"].as_str().unwrap_or("");
        self.finished |= matches!(
            kind,
            "message_stop" | "response.completed" | "response.incomplete"
        );
        for s in [
            &c["message"]["content"],
            &c["delta"]["content"],
            &v["delta"]["text"],
            &v["output_text"],
            &v["result"],
            &v["response"],
        ] {
            if let Some(txt) = s.as_str() {
                self.append(txt, ms)
            }
        }
        if kind == "response.output_text.delta" {
            self.append(v["delta"].as_str().unwrap_or(""), ms)
        }
        if kind == "item.completed" && v["item"]["type"] == "agent_message" {
            self.append(v["item"]["text"].as_str().unwrap_or(""), ms)
        }
        for block in v["content"].as_array().into_iter().flatten() {
            self.thinking |= block["type"] == "thinking";
            self.encrypted |= block["type"] == "redacted_thinking";
            self.tool |= matches!(block["type"].as_str(), Some("tool_use" | "server_tool_use"));
            if block["type"] == "text" {
                self.append(block["text"].as_str().unwrap_or(""), ms)
            }
        }
        for part in gem["content"]["parts"].as_array().into_iter().flatten() {
            self.tool |=
                part.get("functionCall").is_some() || gem.get("groundingMetadata").is_some();
            if part["thought"] != true {
                self.append(part["text"].as_str().unwrap_or(""), ms)
            }
        }
        let output = if v["response"].is_object() {
            &v["response"]["output"]
        } else {
            &v["output"]
        };
        let need_text = self.text.is_empty();
        for item in output.as_array().into_iter().flatten() {
            self.thinking |= item["type"] == "reasoning";
            self.encrypted |= item["encrypted_content"].is_string();
            self.tool |= matches!(
                item["type"].as_str(),
                Some(
                    "web_search_call"
                        | "function_call"
                        | "computer_call"
                        | "file_search_call"
                        | "code_interpreter_call"
                )
            );
            if need_text {
                for block in item["content"].as_array().into_iter().flatten() {
                    if block["type"] == "output_text" {
                        self.append(block["text"].as_str().unwrap_or(""), ms)
                    }
                }
            }
        }
        Ok(())
    }
    pub fn feed(&mut self, data: &[u8], ms: f64) -> Outcome<()> {
        self.buffer.extend_from_slice(data);
        if !self.sse {
            let i = self
                .buffer
                .iter()
                .position(|x| !x.is_ascii_whitespace())
                .unwrap_or(self.buffer.len());
            self.sse = matches!(self.buffer.get(i), Some(b'd' | b'e' | b':'));
        }
        if self.sse {
            let mut offset = 0;
            while let Some(len) = self.buffer[offset..].iter().position(|&b| b == b'\n') {
                let line = std::str::from_utf8(&self.buffer[offset..offset + len])?.trim();
                offset += len + 1;
                if let Some(body) = line.strip_prefix("data:").map(str::trim) {
                    if body == "[DONE]" {
                        self.finished = true;
                        continue;
                    }
                    if body.is_empty() {
                        continue;
                    }
                    let v = serde_json::from_str(body).map_err(|_| "无法解析流式事件")?;
                    self.absorb(&v, ms)?;
                }
            }
            self.buffer.drain(..offset);
        }
        Ok(())
    }
    pub fn finish(mut self, ms: f64) -> Outcome<Self> {
        if self.sse {
            self.feed(b"\n", ms)?;
            if !self.finished {
                return Err("流式应答意外结束".into());
            }
        } else {
            let v: Value =
                serde_json::from_slice(&self.buffer).map_err(|_| "响应不是 JSON 或 SSE")?;
            self.absorb(&v, ms)?;
            self.first = None;
        }
        self.ms = ms;
        self.buffer = vec![];
        if self.text.trim().is_empty() && self.tokens.is_none() && !self.tool {
            return Err("模型未返回可用数据".into());
        }
        Ok(self)
    }
}
#[derive(Default)]
pub struct Stats {
    pub success: usize,
    pub tools: usize,
    pub stops: usize,
    pub models: BTreeMap<String, usize>,
    fps: BTreeMap<String, usize>,
    tiers: BTreeMap<String, usize>,
    rs: Vec<u64>,
    first: Vec<f64>,
    speed: Vec<f64>,
    gaps: Vec<f64>,
    input: u64,
    output: u64,
    input_seen: usize,
    output_seen: usize,
    thinking: usize,
    encrypted: usize,
}
impl Stats {
    pub fn add(&mut self, r: &Reply) {
        self.success += 1;
        self.input_seen += usize::from(r.tokens.is_some());
        self.output_seen += usize::from(r.output.is_some());
        self.thinking += usize::from(r.thinking);
        self.encrypted += usize::from(r.encrypted);
        self.tools += usize::from(r.tool);
        self.stops += usize::from(r.capped);
        for (x, map) in [
            (&r.model, &mut self.models),
            (&r.fingerprint, &mut self.fps),
            (&r.tier, &mut self.tiers),
        ] {
            if !x.is_empty() && x != "未标明" {
                *map.entry(x.clone()).or_default() += 1
            }
        }
        self.input += r.tokens.unwrap_or(0);
        self.output += r.output.unwrap_or(0);
        if let Some(n) = r.reasoning {
            self.rs.push(n)
        }
        if let Some(t) = r.first {
            self.first.push(t)
        }
        let dt = r.ms - r.first.unwrap_or(0.);
        if let Some(n) = r.output.filter(|_| dt > 0.) {
            self.speed.push(n as f64 * 1000. / dt)
        }
        self.gaps
            .extend(r.gaps.iter().copied().filter(|x| *x > 0.).take(1024));
    }
    pub fn value(&self, total: usize) -> Value {
        let avg = |s: &[f64]| (!s.is_empty()).then(|| metrics::mean(s));
        let rs: Vec<_> = self.rs.iter().map(|n| *n as f64).collect();
        json!({"total_calls":total,"success_calls":self.success,"error_calls":total-self.success,
 "returned_models":self.models,"system_fingerprints":self.fps,"service_tiers":self.tiers,
 "tool_calls":self.tools,"output_stops":self.stops,"input_tokens":(self.input_seen>0).then_some(self.input),"output_tokens":(self.output_seen>0).then_some(self.output),
 "input_samples":self.input_seen,"output_samples":self.output_seen,"thinking_block_hits":self.thinking,"encrypted_reasoning_hits":self.encrypted,
 "reasoning_samples":self.rs,"avg_reasoning_tokens":avg(&rs),"truncation_cluster_hits":self.rs.iter().filter(|n|matches!(n,516|1034|1552|2070)).count(),
 "avg_ttft_ms":avg(&self.first),"avg_tps":avg(&self.speed),"itt_samples":self.gaps.len(),
 "avg_itt_p50_ms":(!self.gaps.is_empty()).then(||metrics::median(&self.gaps)),
 "avg_itt_jitter_cv":(self.gaps.len()>1).then(||metrics::cv(&self.gaps))})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_split() {
        let data="data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\ndata: [DONE]\n";
        let mut r = Reply::default();
        for (i, b) in data.bytes().enumerate() {
            r.feed(&[b], i as f64).unwrap()
        }
        let r = r.finish(200.).unwrap();
        assert_eq!(r.text, "你好");
        assert_eq!(r.gaps.len(), 1);
        let mut s = Stats::default();
        s.add(&r);
        assert_eq!(s.value(1)["itt_samples"], 1)
    }
    #[test]
    fn reject_broken_stream() {
        let mut r = Reply::default();
        r.feed(b"data: {}\n", 0.).unwrap();
        assert!(r.finish(1.).is_err());
        assert!(Reply::default()
            .absorb(&json!({"error":{"message":"sensitive"}}), 0.)
            .is_err());
    }
    #[test]
    fn provider_shapes() {
        for item in [
            json!({"content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":4}}),
            json!({"candidates":[{"content":{"parts":[{"text":"ok"}]}}],"usageMetadata":{"promptTokenCount":4}}),
            json!({"output":[{"content":[{"type":"output_text","text":"ok"}]}],"usage":{"input_tokens":4}}),
            json!({"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":4}}),
        ] {
            let mut r = Reply::default();
            r.absorb(&item, 1.).unwrap();
            assert_eq!(r.text, "ok");
            assert_eq!(r.tokens, Some(4))
        }
    }
}
