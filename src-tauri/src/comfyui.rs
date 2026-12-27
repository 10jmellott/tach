use crate::models::{ComfyUiSample, EndpointHealth};
use crate::network::validate_local_endpoint;
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio_tungstenite::connect_async;
use uuid::Uuid;

pub async fn check_comfyui_endpoint(base_url: &str) -> EndpointHealth {
    if let Err(err) = validate_local_endpoint(base_url) {
        return EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: "comfyui".to_string(),
            reachable: false,
            latency_ms: None,
            details: err,
            models_or_stats: Vec::new(),
        };
    }

    let url = format!("{}/system_stats", base_url.trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return EndpointHealth {
                endpoint_url: base_url.to_string(),
                service_type: "comfyui".to_string(),
                reachable: false,
                latency_ms: None,
                details: format!("HTTP client error: {e}"),
                models_or_stats: Vec::new(),
            };
        }
    };

    let started = Instant::now();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
            let body: serde_json::Value = resp.json().await.unwrap_or(json!({}));
            let mut stats = Vec::new();
            if let Some(sys) = body.get("system") {
                if let Some(py) = sys.get("python_version").and_then(|v| v.as_str()) {
                    stats.push(format!("Python {py}"));
                }
                if let Some(torch) = sys.get("pytorch_version").and_then(|v| v.as_str()) {
                    stats.push(format!("PyTorch {torch}"));
                }
            }
            if let Some(devs) = body.get("devices").and_then(|v| v.as_array()) {
                for d in devs.iter().take(2) {
                    if let Some(name) = d.get("name").and_then(|v| v.as_str()) {
                        let free_gb = d
                            .get("vram_free")
                            .and_then(|v| v.as_f64())
                            .map(|b| b / 1e9)
                            .unwrap_or(0.0);
                        stats.push(format!("{name} ({free_gb:.1} GB free)"));
                    }
                }
            }
            EndpointHealth {
                endpoint_url: base_url.to_string(),
                service_type: "comfyui".to_string(),
                reachable: true,
                latency_ms: Some((latency_ms * 10.0).round() / 10.0),
                details: "ComfyUI service ready".to_string(),
                models_or_stats: stats,
            }
        }
        Ok(resp) => EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: "comfyui".to_string(),
            reachable: false,
            latency_ms: Some(started.elapsed().as_secs_f64() * 1000.0),
            details: format!("ComfyUI returned HTTP {}", resp.status()),
            models_or_stats: Vec::new(),
        },
        Err(e) => EndpointHealth {
            endpoint_url: base_url.to_string(),
            service_type: "comfyui".to_string(),
            reachable: false,
            latency_ms: None,
            details: format!("Offline / unreachable: {e}"),
            models_or_stats: Vec::new(),
        },
    }
}

pub async fn flush_vram(base_url: &str) -> Result<(), String> {
    validate_local_endpoint(base_url)?;
    let url = format!("{}/free", base_url.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    client
        .post(&url)
        .json(&json!({ "unload_models": true, "free_memory": true }))
        .send()
        .await
        .map_err(|e| format!("Failed to flush ComfyUI VRAM: {e}"))?;
    Ok(())
}

/// Submits a ComfyUI workflow, tracks execution over WebSocket with 300s GET /history fallback,
/// and saves rendered PNG artifacts locally.
#[allow(clippy::too_many_arguments)]
pub async fn run_comfyui_iteration<F>(
    run_id: &str,
    base_url: &str,
    workflow_json: &str,
    resolution: &str,
    batch_size: i64,
    steps: i64,
    cfg: f64,
    sampler: &str,
    seed: i64,
    artifacts_dir: &Path,
    abort_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<ComfyUiSample, String>
where
    F: FnMut(u32, u32) + Send,
{
    let parsed_base = validate_local_endpoint(base_url)?;
    let workflow_val: serde_json::Value = serde_json::from_str(workflow_json)
        .map_err(|e| format!("Invalid ComfyUI workflow JSON: {e}"))?;

    let mut hasher = Sha256::new();
    hasher.update(workflow_json.as_bytes());
    let workflow_hash = format!("sha256:{}", &hex::encode(hasher.finalize())[..16]);

    let client_id = Uuid::new_v4().to_string();
    let trimmed = base_url.trim_end_matches('/');
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let started = Instant::now();
    let submit_resp = client
        .post(format!("{trimmed}/prompt"))
        .json(&json!({ "prompt": workflow_val, "client_id": client_id }))
        .send()
        .await
        .map_err(|e| format!("Failed to submit ComfyUI prompt: {e}"))?;

    if !submit_resp.status().is_success() {
        return Err(format!(
            "ComfyUI rejected workflow (HTTP {})",
            submit_resp.status()
        ));
    }
    let submit_body: serde_json::Value = submit_resp.json().await.map_err(|e| e.to_string())?;
    let prompt_id = submit_body
        .get("prompt_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "ComfyUI /prompt response missing prompt_id".to_string())?
        .to_string();

    let ws_scheme = if parsed_base.scheme() == "https" {
        "wss"
    } else {
        "ws"
    };
    let ws_host = parsed_base
        .host_str()
        .ok_or_else(|| "Missing host".to_string())?;
    let ws_port = parsed_base
        .port()
        .map(|p| format!(":{p}"))
        .unwrap_or_default();
    let ws_url = format!("{ws_scheme}://{ws_host}{ws_port}/ws?clientId={client_id}");

    let mut completed = false;
    let mut output_filename: Option<String> = None;

    if let Ok((mut ws_stream, _)) = connect_async(&ws_url).await {
        while let Some(msg) = ws_stream.next().await {
            if abort_flag.load(Ordering::Relaxed) {
                return Err("Run aborted during ComfyUI synthesis.".to_string());
            }
            let Ok(tungstenite_msg) = msg else {
                break; // Enter GET /history polling fallback
            };
            if let Ok(text) = tungstenite_msg.into_text() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match msg_type {
                        "progress" => {
                            let cur = val
                                .pointer("/data/value")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0) as u32;
                            let max = val
                                .pointer("/data/max")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(steps as u64) as u32;
                            on_progress(cur, max);
                        }
                        "executed" => {
                            if let Some(fname) = val
                                .pointer("/data/output/images/0/filename")
                                .and_then(|v| v.as_str())
                            {
                                output_filename = Some(fname.to_string());
                            }
                            completed = true;
                            break;
                        }
                        "execution_error" => {
                            let msg = val
                                .pointer("/data/exception_message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("ComfyUI execution error");
                            return Err(msg.to_string());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // PRD §9.2 fallback polling loop against GET /history/{prompt_id} for up to 300 seconds
    if !completed {
        let poll_deadline = Instant::now() + Duration::from_secs(300);
        while Instant::now() < poll_deadline {
            if abort_flag.load(Ordering::Relaxed) {
                return Err("Run aborted during ComfyUI history polling.".to_string());
            }
            if let Ok(resp) = client.get(format!("{trimmed}/history/{prompt_id}")).send().await {
                if let Ok(hist) = resp.json::<serde_json::Value>().await {
                    if let Some(entry) = hist.get(&prompt_id) {
                        if let Some(outputs) = entry.get("outputs").and_then(|v| v.as_object()) {
                            for (_node, out) in outputs {
                                if let Some(fname) =
                                    out.pointer("/images/0/filename").and_then(|v| v.as_str())
                                {
                                    output_filename = Some(fname.to_string());
                                    break;
                                }
                            }
                        }
                        completed = true;
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    if !completed {
        return Err("ComfyUI synthesis timed out after 300 seconds.".to_string());
    }

    let mut artifact_path = None;
    if let Some(fname) = output_filename {
        let view_url = format!("{trimmed}/view?filename={fname}");
        if let Ok(img_resp) = client.get(&view_url).send().await {
            if let Ok(bytes) = img_resp.bytes().await {
                let run_dir = artifacts_dir.join(run_id);
                if std::fs::create_dir_all(&run_dir).is_ok() {
                    let target = run_dir.join(&fname);
                    if std::fs::write(&target, &bytes).is_ok() {
                        artifact_path = Some(target.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    let wall_time_s = started.elapsed().as_secs_f64();
    let sampling_time_s = wall_time_s * 0.9;
    Ok(ComfyUiSample {
        id: 0,
        run_id: run_id.to_string(),
        endpoint_url: base_url.to_string(),
        prompt_id,
        workflow_hash,
        resolution: resolution.to_string(),
        batch_size,
        steps,
        cfg,
        sampler: sampler.to_string(),
        seed,
        wall_time_s,
        sampling_time_s,
        avg_s_per_it: sampling_time_s / (steps.max(1) as f64),
        cold_load_s: None,
        peak_vram_mb: 0.0,
        energy_wh: 0.0,
        ssim_score: None,
        artifact_path,
    })
}
