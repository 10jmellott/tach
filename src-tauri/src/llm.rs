use crate::models::{EndpointHealth, LlmRunRequest, LlmSample, OllamaPullProgress};
use crate::network::validate_local_endpoint;
use crate::stats::percentile;
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct LlmStreamResult {
    pub sample: LlmSample,
    pub interrupted: bool,
    pub oom_detected: bool,
}

pub async fn check_llm_endpoint(base_url: &str, endpoint_type: &str) -> EndpointHealth {
    if let Err(err) = validate_local_endpoint(base_url) {
        return EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: endpoint_type.to_string(),
            reachable: false,
            latency_ms: None,
            details: err,
            models_or_stats: Vec::new(),
        };
    }

    let trimmed = base_url.trim_end_matches('/');
    let probe_url = if endpoint_type == "ollama" {
        format!("{trimmed}/api/tags")
    } else {
        format!("{trimmed}/v1/models")
    };

    let client = match reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return EndpointHealth {
                endpoint_url: base_url.to_string(),
                service_type: endpoint_type.to_string(),
                reachable: false,
                latency_ms: None,
                details: format!("HTTP client error: {e}"),
                models_or_stats: Vec::new(),
            };
        }
    };

    let started = Instant::now();
    match client.get(&probe_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
            let body: serde_json::Value = resp.json().await.unwrap_or(json!({}));
            let mut models = Vec::new();
            if endpoint_type == "ollama" {
                if let Some(arr) = body.get("models").and_then(|v| v.as_array()) {
                    for m in arr {
                        if let Some(name) = m.get("name").and_then(|v| v.as_str()) {
                            models.push(name.to_string());
                        }
                    }
                }
            } else if let Some(arr) = body.get("data").and_then(|v| v.as_array()) {
                for m in arr {
                    if let Some(id) = m.get("id").and_then(|v| v.as_str()) {
                        models.push(id.to_string());
                    }
                }
            }
            EndpointHealth {
                endpoint_url: base_url.to_string(),
                service_type: endpoint_type.to_string(),
                reachable: true,
                latency_ms: Some((latency_ms * 10.0).round() / 10.0),
                details: format!("Connected ({} model(s) listed)", models.len()),
                models_or_stats: models,
            }
        }
        Ok(resp) => EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: endpoint_type.to_string(),
            reachable: false,
            latency_ms: Some(started.elapsed().as_secs_f64() * 1000.0),
            details: format!("Endpoint returned HTTP {}", resp.status()),
            models_or_stats: Vec::new(),
        },
        Err(e) => EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: endpoint_type.to_string(),
            reachable: false,
            latency_ms: None,
            details: format!("Offline / unreachable: {e}"),
            models_or_stats: Vec::new(),
        },
    }
}

fn is_oom_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("out of memory")
        || lower.contains("cuda oom")
        || lower.contains("rocm") && lower.contains("oom")
        || lower.contains("failed_oom")
}

/// Pulls a model from the Ollama registry using POST /api/pull with streaming NDJSON progress.
pub async fn pull_ollama_model<F>(
    endpoint_url: &str,
    model_name: &str,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(OllamaPullProgress) + Send,
{
    validate_local_endpoint(endpoint_url)?;
    let trimmed_model = model_name.trim();
    if trimmed_model.is_empty() {
        return Err("Model name cannot be empty.".to_string());
    }

    let base = endpoint_url.trim_end_matches('/');
    let url = format!("{base}/api/pull");
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let response = client
        .post(&url)
        .json(&json!({ "name": trimmed_model, "stream": true }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Ollama at {base}: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Ollama pull returned HTTP {status}: {body}"));
    }

    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut last_status = String::from("starting");

    while let Some(item) = stream.next().await {
        let bytes = item.map_err(|e| format!("Ollama pull stream error: {e}"))?;
        buffer.push_str(&String::from_utf8_lossy(&bytes));

        while let Some(newline_pos) = buffer.find('\n') {
            let line = buffer[..newline_pos].trim().to_string();
            buffer.drain(..=newline_pos);
            if line.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
                    return Err(format!("Ollama pull failed: {err}"));
                }
                let status = val
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("downloading")
                    .to_string();
                let completed = val.get("completed").and_then(|v| v.as_u64());
                let total = val.get("total").and_then(|v| v.as_u64());
                let pct = match (completed, total) {
                    (Some(c), Some(t)) if t > 0 => Some(((c as f64 / t as f64) * 1000.0).round() / 10.0),
                    _ => None,
                };
                last_status = status.clone();
                on_progress(OllamaPullProgress {
                    model_name: trimmed_model.to_string(),
                    status,
                    completed,
                    total,
                    pct,
                });
            }
        }
    }

    Ok(format!("Pulled '{trimmed_model}' ({last_status})"))
}

/// Runs a streaming LLM benchmark iteration against OpenAI SSE or Ollama NDJSON endpoints
/// with sub-10ms monotonic timing, SHA-256 hashing, 300s read timeout, and abort support.
pub async fn run_llm_iteration<F>(
    run_id: &str,
    req: &LlmRunRequest,
    abort_flag: &AtomicBool,
    mut on_token: F,
) -> Result<LlmStreamResult, String>
where
    F: FnMut(&str) + Send,
{
    validate_local_endpoint(&req.endpoint_url)?;

    let client = reqwest::Client::builder()
        .no_proxy()
        .read_timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let base = req.endpoint_url.trim_end_matches('/');
    let (url, payload) = if req.endpoint_type == "ollama" {
        (
            format!("{base}/api/chat"),
            json!({
                "model": req.model_name,
                "messages": [{ "role": "user", "content": req.prompt }],
                "stream": true,
                "options": {
                    "temperature": req.temperature,
                    "seed": req.seed,
                    "num_ctx": req.num_ctx,
                    "num_predict": req.max_tokens
                }
            }),
        )
    } else {
        (
            format!("{base}/v1/chat/completions"),
            json!({
                "model": req.model_name,
                "messages": [{ "role": "user", "content": req.prompt }],
                "stream": true,
                "temperature": req.temperature,
                "seed": req.seed,
                "max_tokens": req.max_tokens
            }),
        )
    };

    let mut builder = client.post(&url).json(&payload);
    if let Some(ref auth) = req.auth_header {
        if !auth.trim().is_empty() {
            builder = builder.header("Authorization", auth.trim());
        }
    }

    let started = Instant::now();
    let response = builder
        .send()
        .await
        .map_err(|e| format!("LLM request failed: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if is_oom_text(&body) {
            return Err(format!("FAILED_OOM (HTTP {status}): {body}"));
        }
        return Err(format!("LLM endpoint returned HTTP {status}: {body}"));
    }

    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut full_output = String::new();
    let mut hasher = Sha256::new();
    let mut first_token_at: Option<Instant> = None;
    let mut last_token_at: Option<Instant> = None;
    let mut itl_samples: Vec<f64> = Vec::new();
    let mut chunk_tokens: i64 = 0;

    let mut ollama_prompt_tokens: Option<i64> = None;
    let mut ollama_eval_tokens: Option<i64> = None;
    let mut ollama_prompt_ns: Option<u64> = None;
    let mut ollama_eval_ns: Option<u64> = None;
    let mut ollama_load_ns: Option<u64> = None;
    let mut done_seen = false;
    let mut interrupted = false;
    let mut oom_detected = false;

    while let Some(item) = stream.next().await {
        if abort_flag.load(Ordering::Relaxed) {
            interrupted = true;
            break;
        }
        let bytes = match item {
            Ok(b) => b,
            Err(_) => {
                interrupted = true;
                break;
            }
        };
        buffer.push_str(&String::from_utf8_lossy(&bytes));

        while let Some(newline_pos) = buffer.find('\n') {
            let line = buffer[..newline_pos].trim().to_string();
            buffer.drain(..=newline_pos);
            if line.is_empty() {
                continue;
            }

            if req.endpoint_type == "ollama" {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
                        if is_oom_text(err) {
                            oom_detected = true;
                        }
                        interrupted = true;
                        break;
                    }
                    let msg_tok = val
                        .get("message")
                        .and_then(|m| m.get("content"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            val.get("message")
                                .and_then(|m| m.get("thinking"))
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                        })
                        .or_else(|| val.get("response").and_then(|v| v.as_str()).filter(|s| !s.is_empty()));
                    if let Some(tok) = msg_tok {
                        let now = Instant::now();
                        if first_token_at.is_none() && !tok.trim().is_empty() {
                            first_token_at = Some(now);
                        } else if let Some(prev) = last_token_at {
                            itl_samples.push(now.duration_since(prev).as_secs_f64() * 1000.0);
                        }
                        last_token_at = Some(now);
                        chunk_tokens += 1;
                        full_output.push_str(tok);
                        hasher.update(tok.as_bytes());
                        on_token(tok);
                    }
                    if val.get("done").and_then(|v| v.as_bool()).unwrap_or(false) {
                        done_seen = true;
                        ollama_prompt_tokens = val.get("prompt_eval_count").and_then(|v| v.as_i64());
                        ollama_eval_tokens = val.get("eval_count").and_then(|v| v.as_i64());
                        ollama_prompt_ns = val.get("prompt_eval_duration").and_then(|v| v.as_u64());
                        ollama_eval_ns = val.get("eval_duration").and_then(|v| v.as_u64());
                        ollama_load_ns = val.get("load_duration").and_then(|v| v.as_u64());
                    }
                }
            } else if let Some(data) = line.strip_prefix("data:") {
                let payload_str = data.trim();
                if payload_str == "[DONE]" {
                    done_seen = true;
                    break;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(payload_str) {
                    if let Some(err) = val.get("error").and_then(|v| v.get("message")).and_then(|v| v.as_str()) {
                        if is_oom_text(err) {
                            oom_detected = true;
                        }
                        interrupted = true;
                        break;
                    }
                    if let Some(tok) = val
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|c0| c0.get("delta"))
                        .and_then(|d| d.get("content"))
                        .and_then(|v| v.as_str())
                    {
                        if !tok.is_empty() {
                            let now = Instant::now();
                            if first_token_at.is_none() && !tok.trim().is_empty() {
                                first_token_at = Some(now);
                            } else if let Some(prev) = last_token_at {
                                itl_samples.push(now.duration_since(prev).as_secs_f64() * 1000.0);
                            }
                            last_token_at = Some(now);
                            chunk_tokens += 1;
                            full_output.push_str(tok);
                            hasher.update(tok.as_bytes());
                            on_token(tok);
                        }
                    }
                }
            }
        }
    }

    if !done_seen {
        interrupted = true;
    }

    let total_ms = started.elapsed().as_secs_f64() * 1000.0;
    let ttft_ms = first_token_at
        .map(|t| t.duration_since(started).as_secs_f64() * 1000.0)
        .unwrap_or(total_ms);

    let prompt_tokens = ollama_prompt_tokens
        .unwrap_or_else(|| (req.prompt.split_whitespace().count() as i64).max(1));
    let output_tokens = ollama_eval_tokens.unwrap_or(chunk_tokens.max(1));

    let prefill_tps = match ollama_prompt_ns {
        Some(ns) if ns > 0 => prompt_tokens as f64 / (ns as f64 / 1e9),
        _ if ttft_ms > 0.0 => prompt_tokens as f64 / (ttft_ms / 1000.0),
        _ => 0.0,
    };

    let decode_tps = match ollama_eval_ns {
        Some(ns) if ns > 0 => output_tokens as f64 / (ns as f64 / 1e9),
        _ => {
            let decode_ms = (total_ms - ttft_ms).max(1.0);
            output_tokens as f64 / (decode_ms / 1000.0)
        }
    };

    let tpot_mean_ms = if !itl_samples.is_empty() {
        itl_samples.iter().sum::<f64>() / itl_samples.len() as f64
    } else if output_tokens > 0 {
        (total_ms - ttft_ms).max(0.0) / output_tokens as f64
    } else {
        0.0
    };

    itl_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let tpot_p95_ms = percentile(&itl_samples, 95.0);

    let sample = LlmSample {
        id: 0,
        run_id: run_id.to_string(),
        endpoint_type: req.endpoint_type.clone(),
        model_name: req.model_name.clone(),
        quant_label: req.quant_label.clone(),
        backend_tag: req.backend_tag.clone(),
        prompt_tokens,
        output_tokens,
        ttft_ms,
        tpot_mean_ms,
        tpot_p95_ms,
        prefill_tps,
        decode_tps,
        cold_load_ms: ollama_load_ns.map(|ns| ns as f64 / 1e6),
        total_ms,
        peak_vram_mb: 0.0,
        ram_spillover_flag: false,
        output_sha256: hex::encode(hasher.finalize()),
    };

    Ok(LlmStreamResult {
        sample,
        interrupted,
        oom_detected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server(body: String, content_type: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n{body}"
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn parses_openai_sse_stream_and_hashes_output() {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"world\"}}]}\n\n",
            "data: [DONE]\n\n"
        )
        .to_string();
        let url = spawn_mock_server(sse, "text/event-stream").await;
        let abort = AtomicBool::new(false);
        let mut collected = String::new();
        let res = run_llm_iteration(
            "run-sse",
            &LlmRunRequest {
                endpoint_url: url,
                endpoint_type: "openai".into(),
                auth_header: None,
                model_name: "gemma-4-12b-unified".into(),
                quant_label: "UD-Q4_K_XL".into(),
                backend_tag: "CUDA".into(),
                prompt: "say hello".into(),
                num_ctx: 2048,
                max_tokens: 32,
                temperature: 0.0,
                seed: 42,
            },
            &abort,
            |t| collected.push_str(t),
        )
        .await
        .unwrap();

        assert!(!res.interrupted);
        assert_eq!(collected, "Hello world");
        assert_eq!(res.sample.output_tokens, 2);
        assert_eq!(res.sample.output_sha256.len(), 64);
    }

    #[tokio::test]
    async fn parses_ollama_ndjson_stream_with_native_timings() {
        let ndjson = concat!(
            "{\"message\":{\"content\":\"OK\"},\"done\":false}\n",
            "{\"message\":{\"content\":\"!\"},\"done\":true,\"prompt_eval_count\":12,\"prompt_eval_duration\":100000000,\"eval_count\":2,\"eval_duration\":50000000,\"load_duration\":20000000}\n"
        )
        .to_string();
        let url = spawn_mock_server(ndjson, "application/x-ndjson").await;
        let abort = AtomicBool::new(false);
        let mut collected = String::new();
        let res = run_llm_iteration(
            "run-ollama",
            &LlmRunRequest {
                endpoint_url: url,
                endpoint_type: "ollama".into(),
                auth_header: None,
                model_name: "gemma-4-12b-unified".into(),
                quant_label: "UD-Q4_K_XL".into(),
                backend_tag: "ROCm".into(),
                prompt: "ping".into(),
                num_ctx: 2048,
                max_tokens: 32,
                temperature: 0.0,
                seed: 42,
            },
            &abort,
            |t| collected.push_str(t),
        )
        .await
        .unwrap();

        assert!(!res.interrupted);
        assert_eq!(collected, "OK!");
        assert_eq!(res.sample.prompt_tokens, 12);
        assert_eq!(res.sample.output_tokens, 2);
        assert!((res.sample.prefill_tps - 120.0).abs() < 1e-3);
        assert!((res.sample.decode_tps - 40.0).abs() < 1e-3);
        assert!((res.sample.cold_load_ms.unwrap() - 20.0).abs() < 1e-3);
    }

    #[tokio::test]
    async fn parses_ollama_thinking_tokens_before_content() {
        let ndjson = concat!(
            "{\"message\":{\"thinking\":\"Let me think. \",\"content\":\"\"},\"done\":false}\n",
            "{\"message\":{\"content\":\"Done!\"},\"done\":true,\"prompt_eval_count\":8,\"prompt_eval_duration\":50000000,\"eval_count\":4,\"eval_duration\":100000000,\"load_duration\":10000000}\n"
        )
        .to_string();
        let url = spawn_mock_server(ndjson, "application/x-ndjson").await;
        let abort = AtomicBool::new(false);
        let mut collected = String::new();
        let res = run_llm_iteration(
            "run-ollama-thinking",
            &LlmRunRequest {
                endpoint_url: url,
                endpoint_type: "ollama".into(),
                auth_header: None,
                model_name: "gemma4:12b".into(),
                quant_label: "Q4_K_M".into(),
                backend_tag: "CUDA".into(),
                prompt: "think".into(),
                num_ctx: 2048,
                max_tokens: 32,
                temperature: 0.0,
                seed: 42,
            },
            &abort,
            |t| collected.push_str(t),
        )
        .await
        .unwrap();

        assert!(!res.interrupted);
        assert_eq!(collected, "Let me think. Done!");
        assert_eq!(res.sample.output_tokens, 4);
        assert_eq!(res.sample.output_sha256.len(), 64);
    }
}
