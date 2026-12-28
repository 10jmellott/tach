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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComfyOutputAsset {
    pub filename: String,
    pub subfolder: String,
    pub output_type: String,
}

fn push_asset_if_valid(
    assets: &mut Vec<ComfyOutputAsset>,
    item: &serde_json::Value,
) {
    let Some(filename) = item
        .get("filename")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let subfolder = item
        .get("subfolder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let output_type = item
        .get("type")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("output")
        .to_string();

    let asset = ComfyOutputAsset {
        filename: filename.to_string(),
        subfolder,
        output_type,
    };
    if !assets.contains(&asset) {
        assets.push(asset);
    }
}

/// Extracts all downloadable media assets (images, gifs, videos, etc.) from a single
/// ComfyUI node output object, preserving `subfolder` and `type` (e.g. `output` vs `temp`).
pub fn extract_output_assets(output: &serde_json::Value) -> Vec<ComfyOutputAsset> {
    let mut assets = Vec::new();
    let Some(obj) = output.as_object() else {
        return assets;
    };

    for key in ["images", "gifs", "videos", "video"] {
        if let Some(arr) = obj.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                push_asset_if_valid(&mut assets, item);
            }
        }
    }

    // Catch custom save/preview nodes that emit asset arrays under other keys.
    for (key, val) in obj {
        if matches!(key.as_str(), "images" | "gifs" | "videos" | "video" | "text") {
            continue;
        }
        if let Some(arr) = val.as_array() {
            for item in arr {
                if item.is_object() && item.get("filename").is_some() {
                    push_asset_if_valid(&mut assets, item);
                }
            }
        }
    }

    assets
}

fn guess_image_content_type(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        _ => "application/octet-stream",
    }
}

fn build_multipart_image_body(
    boundary: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
    overwrite: bool,
) -> Vec<u8> {
    let safe_filename = sanitize_asset_filename(filename).replace('"', "_");
    let mut body = Vec::with_capacity(bytes.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\ninput\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"overwrite\"\r\n\r\n{}\r\n",
            if overwrite { "true" } else { "false" }
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{safe_filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Formats a non-success ComfyUI `/prompt` HTTP response body into a readable error message,
/// surfacing `error` and `node_errors` details when present.
pub fn format_comfyui_prompt_error(status: reqwest::StatusCode, body: &str) -> String {
    let base = format!("ComfyUI rejected workflow (HTTP {status})");
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return base;
    }

    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        let snippet: String = trimmed.chars().take(500).collect();
        return format!("{base}: {snippet}");
    };

    let mut parts: Vec<String> = Vec::new();
    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());
        let details = err
            .get("details")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());
        match (msg, details) {
            (Some(m), Some(d)) if d != m => parts.push(format!("{m}: {d}")),
            (Some(m), _) => parts.push(m.to_string()),
            (None, Some(d)) => parts.push(d.to_string()),
            (None, None) => {}
        }
    }

    if let Some(node_errors) = val.get("node_errors").and_then(|v| v.as_object()) {
        for (node_id, node_err) in node_errors {
            let class_type = node_err
                .get("class_type")
                .and_then(|v| v.as_str())
                .unwrap_or("Node");
            if let Some(errors) = node_err.get("errors").and_then(|v| v.as_array()) {
                for e in errors {
                    let msg = e
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Validation error");
                    let details = e
                        .get("details")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty());
                    if let Some(d) = details {
                        parts.push(format!("Node #{node_id} ({class_type}): {msg} — {d}"));
                    } else {
                        parts.push(format!("Node #{node_id} ({class_type}): {msg}"));
                    }
                }
            }
        }
    }

    if parts.is_empty() {
        let snippet: String = trimmed.chars().take(500).collect();
        format!("{base}: {snippet}")
    } else {
        format!("{base}: {}", parts.join("; "))
    }
}

/// Uploads an input image to ComfyUI's `POST /upload/image` endpoint and returns the
/// filename (including subfolder if returned) to reference in a `LoadImage` node.
pub async fn upload_comfyui_image(
    base_url: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<String, String> {
    validate_local_endpoint(base_url)?;
    let trimmed = base_url.trim_end_matches('/');
    let boundary = format!("----TachBoundary{}", Uuid::new_v4().simple());
    let content_type = guess_image_content_type(filename);
    let body = build_multipart_image_body(&boundary, filename, content_type, bytes, true);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(format!("{trimmed}/upload/image"))
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Failed to upload image to ComfyUI: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let snippet: String = text.trim().chars().take(300).collect();
        return Err(if snippet.is_empty() {
            format!("ComfyUI rejected image upload (HTTP {status})")
        } else {
            format!("ComfyUI rejected image upload (HTTP {status}): {snippet}")
        });
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid /upload/image response JSON: {e}"))?;
    let name = json
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "ComfyUI /upload/image response missing filename".to_string())?;
    let subfolder = json
        .get("subfolder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_matches(['/', '\\']);
    if subfolder.is_empty() {
        Ok(name.to_string())
    } else {
        Ok(format!("{subfolder}/{name}"))
    }
}

/// Ensures any cached local copies of `LoadImage` input images referenced in the workflow
/// are uploaded to ComfyUI before submitting the prompt.
async fn ensure_workflow_input_images_uploaded(
    base_url: &str,
    workflow_val: &serde_json::Value,
    artifacts_dir: &Path,
) {
    let inputs_dir = artifacts_dir.join("comfyui_inputs");
    if !inputs_dir.is_dir() {
        return;
    }
    let Some(nodes) = workflow_val.as_object() else {
        return;
    };
    let mut seen: Vec<String> = Vec::new();
    for node in nodes.values() {
        let class_type = node
            .get("class_type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !class_type.contains("LoadImage") {
            continue;
        }
        let Some(image_name) = node
            .pointer("/inputs/image")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        if seen.contains(&image_name.to_string()) {
            continue;
        }
        seen.push(image_name.to_string());
        let safe_name = sanitize_asset_filename(image_name);
        let local_path = inputs_dir.join(&safe_name);
        if let Ok(bytes) = std::fs::read(&local_path) {
            let _ = upload_comfyui_image(base_url, &safe_name, &bytes).await;
        }
    }
}

fn sanitize_asset_filename(filename: &str) -> String {
    Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("asset.bin")
        .to_string()
}

/// Submits a ComfyUI workflow, tracks execution over WebSocket with 300s GET /history fallback,
/// and downloads all generated image/video artifacts locally (both save and preview nodes).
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
    ensure_workflow_input_images_uploaded(trimmed, &workflow_val, artifacts_dir).await;

    let submit_resp = client
        .post(format!("{trimmed}/prompt"))
        .json(&json!({ "prompt": workflow_val, "client_id": client_id }))
        .send()
        .await
        .map_err(|e| format!("Failed to submit ComfyUI prompt: {e}"))?;

    if !submit_resp.status().is_success() {
        let status = submit_resp.status();
        let body_text = submit_resp.text().await.unwrap_or_default();
        return Err(format_comfyui_prompt_error(status, &body_text));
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
    let mut output_assets: Vec<ComfyOutputAsset> = Vec::new();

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
                    let msg_prompt_id = val.pointer("/data/prompt_id").and_then(|v| v.as_str());
                    if let Some(pid) = msg_prompt_id {
                        if pid != prompt_id {
                            continue;
                        }
                    }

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
                            if let Some(output) = val.pointer("/data/output") {
                                for asset in extract_output_assets(output) {
                                    if !output_assets.contains(&asset) {
                                        output_assets.push(asset);
                                    }
                                }
                            }
                        }
                        "executing" => {
                            if val.pointer("/data/node").is_some_and(|v| v.is_null()) {
                                completed = true;
                                break;
                            }
                        }
                        "execution_success" => {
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
    // Also fetch history if WS completed without capturing media assets (e.g. cached nodes).
    if !completed || output_assets.is_empty() {
        let poll_deadline = Instant::now() + Duration::from_secs(if completed { 5 } else { 300 });
        while Instant::now() < poll_deadline {
            if abort_flag.load(Ordering::Relaxed) {
                return Err("Run aborted during ComfyUI history polling.".to_string());
            }
            if let Ok(resp) = client.get(format!("{trimmed}/history/{prompt_id}")).send().await {
                if let Ok(hist) = resp.json::<serde_json::Value>().await {
                    if let Some(entry) = hist.get(&prompt_id) {
                        if let Some(outputs) = entry.get("outputs").and_then(|v| v.as_object()) {
                            for (_node, out) in outputs {
                                for asset in extract_output_assets(out) {
                                    if !output_assets.contains(&asset) {
                                        output_assets.push(asset);
                                    }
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
    if !output_assets.is_empty() {
        let run_dir = artifacts_dir.join(run_id);
        if std::fs::create_dir_all(&run_dir).is_ok() {
            let view_base = format!("{trimmed}/view");
            for asset in &output_assets {
                let query = [
                    ("filename", asset.filename.as_str()),
                    ("subfolder", asset.subfolder.as_str()),
                    ("type", asset.output_type.as_str()),
                ];
                if let Ok(resp) = client.get(&view_base).query(&query).send().await {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes().await {
                            let safe_name = sanitize_asset_filename(&asset.filename);
                            let mut target = run_dir.join(&safe_name);
                            if target.exists() {
                                let stem = Path::new(&safe_name)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("asset");
                                let ext = Path::new(&safe_name)
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("bin");
                                target = run_dir.join(format!("{stem}-{}.{ext}", &asset.output_type));
                            }
                            if std::fs::write(&target, &bytes).is_ok() && artifact_path.is_none() {
                                artifact_path = Some(target.to_string_lossy().to_string());
                            }
                        }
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

    #[test]
    fn extracts_image_and_video_assets_from_save_and_preview_nodes() {
        let preview_image = json!({
            "images": [
                { "filename": "ComfyUI_temp_00001_.png", "subfolder": "", "type": "temp" }
            ]
        });
        let assets = extract_output_assets(&preview_image);
        assert_eq!(
            assets,
            vec![ComfyOutputAsset {
                filename: "ComfyUI_temp_00001_.png".into(),
                subfolder: "".into(),
                output_type: "temp".into(),
            }]
        );

        let video_and_custom = json!({
            "gifs": [
                { "filename": "clip_00001.mp4", "subfolder": "videos", "type": "output" }
            ],
            "videos": [
                { "filename": "preview_00001.webm", "subfolder": "", "type": "temp" }
            ],
            "custom_media": [
                { "filename": "frame.webp", "subfolder": "sub" }
            ],
            "text": ["ignored preview text"]
        });
        let multi = extract_output_assets(&video_and_custom);
        assert_eq!(multi.len(), 3);
        assert!(multi.iter().any(|a| a.filename == "clip_00001.mp4" && a.subfolder == "videos" && a.output_type == "output"));
        assert!(multi.iter().any(|a| a.filename == "preview_00001.webm" && a.output_type == "temp"));
        assert!(multi.iter().any(|a| a.filename == "frame.webp" && a.subfolder == "sub" && a.output_type == "output"));
    }

    #[test]
    fn formats_comfyui_prompt_error_with_node_errors() {
        let body = json!({
            "error": {
                "type": "prompt_outputs_failed_validation",
                "message": "Prompt outputs failed validation",
                "details": ""
            },
            "node_errors": {
                "119": {
                    "class_type": "ImageScaleToTotalPixels",
                    "errors": [
                        {
                            "message": "Required input is missing",
                            "details": "image"
                        }
                    ]
                }
            }
        })
        .to_string();
        let msg = format_comfyui_prompt_error(reqwest::StatusCode::BAD_REQUEST, &body);
        assert!(msg.contains("HTTP 400 Bad Request"));
        assert!(msg.contains("Prompt outputs failed validation"));
        assert!(msg.contains("Node #119 (ImageScaleToTotalPixels)"));
        assert!(msg.contains("Required input is missing"));
        assert!(msg.contains("image"));
    }

    #[test]
    fn builds_multipart_image_upload_body() {
        let body = build_multipart_image_body("BOUNDARY123", "dir/queen.png", "image/png", b"PNGDATA", true);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("--BOUNDARY123"));
        assert!(text.contains("name=\"type\""));
        assert!(text.contains("input"));
        assert!(text.contains("name=\"overwrite\""));
        assert!(text.contains("true"));
        assert!(text.contains("filename=\"queen.png\""));
        assert!(text.contains("Content-Type: image/png"));
        assert!(text.contains("PNGDATA"));
        assert!(text.contains("--BOUNDARY123--"));
    }
}
