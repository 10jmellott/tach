use crate::models::{
    ComfyMissingModel, ComfyUiSample, ComfyWorkflowCheckInput, ComfyWorkflowValidation,
    EndpointHealth,
};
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

fn normalize_model_path(path: &str) -> String {
    path.trim().replace('\\', "/").to_ascii_lowercase()
}

fn find_input_combo_options<'a>(
    node_schema: &'a serde_json::Value,
    input_name: &str,
) -> Option<&'a [serde_json::Value]> {
    for section in ["required", "optional"] {
        if let Some(arr) = node_schema
            .pointer(&format!("/input/{section}/{input_name}"))
            .and_then(|v| v.as_array())
        {
            if let Some(first) = arr.first().and_then(|v| v.as_array()) {
                if !first.is_empty() && first.iter().all(|v| v.is_string()) {
                    return Some(first);
                }
            }
        }
    }
    None
}

fn is_likely_model_input(input_name: &str) -> bool {
    let lower = input_name.to_ascii_lowercase();
    lower.contains("ckpt")
        || lower.contains("unet")
        || lower.contains("vae")
        || lower.contains("lora")
        || lower.contains("clip")
        || lower.contains("model")
        || lower.contains("control_net")
        || lower.contains("controlnet")
        || lower.contains("embeddings")
        || lower.contains("hypernetwork")
        || lower.contains("upscale")
        || lower.contains("style_model")
}

/// Validates a single ComfyUI API-format workflow JSON against the server's /object_info map.
pub fn validate_workflow_against_object_info(
    id: &str,
    workflow_json: &str,
    object_info: &serde_json::Value,
) -> ComfyWorkflowValidation {
    let trimmed = workflow_json.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return ComfyWorkflowValidation {
            id: id.to_string(),
            status: "no_workflow".to_string(),
            missing_models: Vec::new(),
            missing_nodes: Vec::new(),
            details: "No ComfyUI workflow JSON attached yet.".to_string(),
        };
    }

    let doc: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return ComfyWorkflowValidation {
                id: id.to_string(),
                status: "invalid_json".to_string(),
                missing_models: Vec::new(),
                missing_nodes: Vec::new(),
                details: format!("Invalid workflow JSON: {e}"),
            };
        }
    };

    let Some(nodes) = doc.as_object() else {
        return ComfyWorkflowValidation {
            id: id.to_string(),
            status: "invalid_json".to_string(),
            missing_models: Vec::new(),
            missing_nodes: Vec::new(),
            details: "Workflow JSON must be an object keyed by node ID.".to_string(),
        };
    };

    if nodes.is_empty() {
        return ComfyWorkflowValidation {
            id: id.to_string(),
            status: "no_workflow".to_string(),
            missing_models: Vec::new(),
            missing_nodes: Vec::new(),
            details: "No ComfyUI workflow nodes defined.".to_string(),
        };
    }

    let mut missing_nodes: Vec<String> = Vec::new();
    let mut missing_models: Vec<ComfyMissingModel> = Vec::new();

    for (node_id, node_val) in nodes {
        let Some(class_type) = node_val.get("class_type").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(schema) = object_info.get(class_type) else {
            if !missing_nodes.contains(&class_type.to_string()) {
                missing_nodes.push(class_type.to_string());
            }
            continue;
        };

        let Some(inputs) = node_val.get("inputs").and_then(|v| v.as_object()) else {
            continue;
        };

        for (input_name, input_val) in inputs {
            // Skip links to other nodes (represented as [node_id, output_index] arrays).
            let Some(val_str) = input_val.as_str() else {
                continue;
            };
            if !is_likely_model_input(input_name) {
                continue;
            }
            if let Some(options) = find_input_combo_options(schema, input_name) {
                let target = normalize_model_path(val_str);
                let found = options
                    .iter()
                    .filter_map(|o| o.as_str())
                    .any(|o| normalize_model_path(o) == target);
                if !found {
                    missing_models.push(ComfyMissingModel {
                        node_id: node_id.clone(),
                        class_type: class_type.to_string(),
                        input_name: input_name.clone(),
                        model_name: val_str.to_string(),
                    });
                }
            }
        }
    }

    missing_nodes.sort();

    if !missing_models.is_empty() {
        let names = missing_models
            .iter()
            .map(|m| m.model_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        ComfyWorkflowValidation {
            id: id.to_string(),
            status: "missing_models".to_string(),
            missing_models,
            missing_nodes,
            details: format!("Missing model(s): {names}"),
        }
    } else if !missing_nodes.is_empty() {
        ComfyWorkflowValidation {
            id: id.to_string(),
            status: "missing_nodes".to_string(),
            missing_models,
            details: format!("Missing ComfyUI node(s): {}", missing_nodes.join(", ")),
            missing_nodes,
        }
    } else {
        ComfyWorkflowValidation {
            id: id.to_string(),
            status: "valid".to_string(),
            missing_models,
            missing_nodes,
            details: "All workflow nodes and models are available.".to_string(),
        }
    }
}

/// Fetches GET /object_info once from ComfyUI and validates all provided workflows without queuing any job.
pub async fn validate_comfyui_workflows(
    base_url: &str,
    workflows: Vec<ComfyWorkflowCheckInput>,
) -> Vec<ComfyWorkflowValidation> {
    if let Err(err) = validate_local_endpoint(base_url) {
        return workflows
            .into_iter()
            .map(|w| ComfyWorkflowValidation {
                id: w.id,
                status: "unreachable".to_string(),
                missing_models: Vec::new(),
                missing_nodes: Vec::new(),
                details: err.clone(),
            })
            .collect();
    }

    let url = format!("{}/object_info", base_url.trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("HTTP client error: {e}");
            return workflows
                .into_iter()
                .map(|w| ComfyWorkflowValidation {
                    id: w.id,
                    status: "unreachable".to_string(),
                    missing_models: Vec::new(),
                    missing_nodes: Vec::new(),
                    details: msg.clone(),
                })
                .collect();
        }
    };

    let object_info: serde_json::Value = match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("Invalid /object_info JSON: {e}");
                return workflows
                    .into_iter()
                    .map(|w| ComfyWorkflowValidation {
                        id: w.id,
                        status: "unreachable".to_string(),
                        missing_models: Vec::new(),
                        missing_nodes: Vec::new(),
                        details: msg.clone(),
                    })
                    .collect();
            }
        },
        Ok(resp) => {
            let msg = format!("ComfyUI /object_info returned HTTP {}", resp.status());
            return workflows
                .into_iter()
                .map(|w| ComfyWorkflowValidation {
                    id: w.id,
                    status: "unreachable".to_string(),
                    missing_models: Vec::new(),
                    missing_nodes: Vec::new(),
                    details: msg.clone(),
                })
                .collect();
        }
        Err(e) => {
            let msg = format!("ComfyUI offline / unreachable: {e}");
            return workflows
                .into_iter()
                .map(|w| ComfyWorkflowValidation {
                    id: w.id,
                    status: "unreachable".to_string(),
                    missing_models: Vec::new(),
                    missing_nodes: Vec::new(),
                    details: msg.clone(),
                })
                .collect();
        }
    };

    workflows
        .into_iter()
        .map(|w| validate_workflow_against_object_info(&w.id, &w.workflow_json, &object_info))
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_object_info() -> serde_json::Value {
        json!({
            "CheckpointLoaderSimple": {
                "input": {
                    "required": {
                        "ckpt_name": [["sd_xl_base_1.0.safetensors", "subdir/flux.safetensors"]]
                    }
                }
            },
            "KSampler": {
                "input": {
                    "required": {
                        "sampler_name": [["euler", "dpmpp_2m"]]
                    }
                }
            }
        })
    }

    #[test]
    fn validates_workflow_with_present_and_missing_models() {
        let info = sample_object_info();
        let ok_wf = json!({
            "1": { "class_type": "CheckpointLoaderSimple", "inputs": { "ckpt_name": "subdir\\flux.safetensors" } }
        })
        .to_string();
        let ok = validate_workflow_against_object_info("p1", &ok_wf, &info);
        assert_eq!(ok.status, "valid");
        assert!(ok.missing_models.is_empty());

        let missing_wf = json!({
            "1": { "class_type": "CheckpointLoaderSimple", "inputs": { "ckpt_name": "missing_model.safetensors" } }
        })
        .to_string();
        let bad = validate_workflow_against_object_info("p2", &missing_wf, &info);
        assert_eq!(bad.status, "missing_models");
        assert_eq!(bad.missing_models.len(), 1);
        assert_eq!(bad.missing_models[0].model_name, "missing_model.safetensors");
    }

    #[test]
    fn flags_missing_node_types_and_empty_workflows() {
        let info = sample_object_info();
        let empty = validate_workflow_against_object_info("p3", "", &info);
        assert_eq!(empty.status, "no_workflow");

        let missing_node_wf = json!({
            "1": { "class_type": "UnknownCustomNode", "inputs": {} }
        })
        .to_string();
        let bad_node = validate_workflow_against_object_info("p4", &missing_node_wf, &info);
        assert_eq!(bad_node.status, "missing_nodes");
        assert_eq!(bad_node.missing_nodes, vec!["UnknownCustomNode"]);
    }
}
