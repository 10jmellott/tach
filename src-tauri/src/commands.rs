use crate::comfyui::{check_comfyui_endpoint, upload_comfyui_image, validate_comfyui_workflows};
use crate::db::Database;
use crate::elevation::{
    check_elevation, relaunch_and_exit_with, relaunch_as_admin, relaunch_guard,
};
use crate::exporter::export_comparison;
use crate::gaming::{import_gaming_capture, ImportGamingRequest};
use crate::llm::{check_llm_endpoint, pull_ollama_model as pull_ollama_model_impl};
use crate::models::{
    AppSettings, ComfyWorkflowCheckInput, ComfyWorkflowValidation, ComparisonReport,
    CreateProfileInput, DbDiagnostics, DetectedDisplay, DetectedSystemInfo, ElevationStatus,
    EndpointHealth, ExportFormat, GamingCapture, HardwareCatalog, HardwareProfile, ModuleType,
    OrchestratorState, PreswapStep, RelaunchResult, RunDetail, RunListItem, SuitePreset,
    TelemetrySample,
};
use crate::network::validate_local_endpoint;
use crate::orchestrator::{start_benchmark_run, Orchestrator};
use crate::sysdetect;
use crate::telemetry::TelemetryShared;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

pub struct AppState {
    pub db: Arc<Database>,
    pub telemetry: Arc<TelemetryShared>,
    pub orchestrator: Arc<Orchestrator>,
    pub graphics_probe: std::sync::Mutex<Option<crate::native_bench::NativeBenchProbeReport>>,
}

#[tauri::command]
pub fn get_elevation_status() -> ElevationStatus {
    check_elevation()
}

#[tauri::command]
pub async fn request_admin_relaunch(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RelaunchResult, String> {
    let orchestrator = state.orchestrator.clone();
    let app_for_exit = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        relaunch_and_exit_with(
            relaunch_guard(),
            move || {
                if orchestrator.is_active() {
                    Err("A benchmark run is currently in progress. Wait for it to finish or abort it before relaunching as Administrator.".to_string())
                } else {
                    Ok(())
                }
            },
            relaunch_as_admin,
            move || {
                let handle = app_for_exit.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    handle.exit(0);
                });
            },
        )
    })
    .await
    .map_err(|e| format!("Failed to coordinate Administrator relaunch: {e}"))?
}

#[tauri::command]
pub async fn detect_system_info() -> Result<DetectedSystemInfo, String> {
    tokio::task::spawn_blocking(sysdetect::detect_system_info)
        .await
        .map_err(|e| format!("System detection task failed: {e}"))
}

#[tauri::command]
pub async fn detect_displays() -> Result<Vec<DetectedDisplay>, String> {
    tokio::task::spawn_blocking(sysdetect::detect_displays)
        .await
        .map_err(|e| format!("Display detection task failed: {e}"))
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> Result<Vec<HardwareProfile>, String> {
    state.db.list_profiles()
}

#[tauri::command]
pub fn create_profile(
    state: State<'_, AppState>,
    input: CreateProfileInput,
) -> Result<HardwareProfile, String> {
    state.db.create_profile(input)
}

#[tauri::command]
pub fn update_profile(
    state: State<'_, AppState>,
    id: String,
    input: CreateProfileInput,
) -> Result<HardwareProfile, String> {
    state.db.update_profile(&id, input)
}

#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_profile(&id)
}

#[tauri::command]
pub fn get_hardware_catalog(state: State<'_, AppState>) -> Result<HardwareCatalog, String> {
    state.db.get_hardware_catalog()
}

#[tauri::command]
pub fn list_presets(state: State<'_, AppState>) -> Result<Vec<SuitePreset>, String> {
    state.db.list_presets()
}

#[tauri::command]
pub fn update_preset_config(
    state: State<'_, AppState>,
    preset_id: String,
    config_json: String,
) -> Result<SuitePreset, String> {
    state.db.update_preset_config(&preset_id, &config_json)
}

#[tauri::command]
pub fn create_preset(
    state: State<'_, AppState>,
    module_type: ModuleType,
    preset_name: String,
    config_json: String,
) -> Result<SuitePreset, String> {
    state.db.create_preset(module_type, &preset_name, &config_json)
}

#[tauri::command]
pub fn rename_preset(
    state: State<'_, AppState>,
    preset_id: String,
    preset_name: String,
) -> Result<SuitePreset, String> {
    state.db.rename_preset(&preset_id, &preset_name)
}

#[tauri::command]
pub fn set_preset_archived(
    state: State<'_, AppState>,
    preset_id: String,
    archived: bool,
) -> Result<SuitePreset, String> {
    state.db.set_preset_archived(&preset_id, archived)
}

#[tauri::command]
pub fn delete_preset(state: State<'_, AppState>, preset_id: String) -> Result<(), String> {
    state.db.delete_preset(&preset_id)
}

#[tauri::command]
pub fn list_runs(state: State<'_, AppState>) -> Result<Vec<RunListItem>, String> {
    state.db.list_runs()
}

#[tauri::command]
pub fn get_run_detail(state: State<'_, AppState>, run_id: String) -> Result<RunDetail, String> {
    state.db.get_run_detail(&run_id)
}

#[tauri::command]
pub fn delete_run(state: State<'_, AppState>, run_id: String) -> Result<(), String> {
    state.db.delete_run(&run_id)
}

#[tauri::command]
pub fn get_telemetry_snapshot(state: State<'_, AppState>) -> Vec<TelemetrySample> {
    state.telemetry.snapshot()
}

#[tauri::command]
pub fn get_orchestrator_state(state: State<'_, AppState>) -> OrchestratorState {
    state.orchestrator.snapshot()
}

#[tauri::command]
pub fn start_run(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    preset_id: String,
    dry_run: bool,
) -> Result<OrchestratorState, String> {
    start_benchmark_run(
        app,
        state.db.clone(),
        state.telemetry.clone(),
        state.orchestrator.clone(),
        profile_id,
        preset_id,
        dry_run,
    )
}

#[tauri::command]
pub fn abort_run(state: State<'_, AppState>) -> OrchestratorState {
    state.orchestrator.request_abort();
    state.orchestrator.snapshot()
}

#[tauri::command]
pub async fn check_endpoints(state: State<'_, AppState>) -> Result<Vec<EndpointHealth>, String> {
    let settings = state.db.get_settings()?;
    let mut results = Vec::new();
    if !settings.ollama_endpoint.trim().is_empty() {
        results.push(check_llm_endpoint(&settings.ollama_endpoint, "ollama").await);
    }
    if !settings.openai_endpoint.trim().is_empty() {
        results.push(check_llm_endpoint(&settings.openai_endpoint, "openai").await);
    }
    if !settings.comfyui_endpoint.trim().is_empty() {
        results.push(check_comfyui_endpoint(&settings.comfyui_endpoint).await);
    }
    Ok(results)
}

#[tauri::command]
pub async fn detect_local_endpoints() -> Vec<EndpointHealth> {
    let ollama = check_llm_endpoint("http://127.0.0.1:11434", "ollama").await;
    let comfy = check_comfyui_endpoint("http://127.0.0.1:8188").await;
    vec![ollama, comfy]
}

#[tauri::command]
pub async fn test_single_endpoint(url: String, service_type: String) -> EndpointHealth {
    if service_type == "comfyui" {
        check_comfyui_endpoint(&url).await
    } else {
        check_llm_endpoint(&url, &service_type).await
    }
}

#[tauri::command]
pub async fn pull_ollama_model(
    app: AppHandle,
    endpoint_url: String,
    model_name: String,
) -> Result<String, String> {
    pull_ollama_model_impl(&endpoint_url, &model_name, move |progress| {
        let _ = app.emit("ollama:pull_progress", progress);
    })
    .await
}

#[tauri::command]
pub async fn validate_comfyui_workflows_cmd(
    endpoint_url: String,
    workflows: Vec<ComfyWorkflowCheckInput>,
) -> Vec<ComfyWorkflowValidation> {
    validate_comfyui_workflows(&endpoint_url, workflows).await
}

#[tauri::command]
pub async fn upload_comfyui_image_cmd(
    state: State<'_, AppState>,
    endpoint_url: String,
    filename: String,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let safe_name = std::path::Path::new(&filename)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Invalid image filename.".to_string())?
        .to_string();

    // Persist a local copy so Tach can re-upload automatically before future runs.
    let inputs_dir = state.db.artifacts_dir.join("comfyui_inputs");
    if std::fs::create_dir_all(&inputs_dir).is_ok() {
        let _ = std::fs::write(inputs_dir.join(&safe_name), &bytes);
    }

    upload_comfyui_image(&endpoint_url, &safe_name, &bytes).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn import_presentmon_csv(
    state: State<'_, AppState>,
    profile_id: String,
    preset_id: String,
    game_title: String,
    api: String,
    resolution: String,
    preset_label: String,
    upscaler_mode: String,
    rt_enabled: bool,
    avg_power_w: f64,
    csv_content: String,
) -> Result<GamingCapture, String> {
    import_gaming_capture(
        &state.db,
        &state.db.artifacts_dir,
        ImportGamingRequest {
            profile_id,
            preset_id,
            game_title,
            api,
            resolution,
            preset_label,
            upscaler_mode,
            rt_enabled,
            avg_power_w,
            csv_content,
        },
    )
}

#[tauri::command]
pub async fn probe_native_graphics_backends(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<crate::native_bench::NativeBenchProbeReport, String> {
    if !force_refresh.unwrap_or(false) {
        if let Ok(guard) = state.graphics_probe.lock() {
            if let Some(cached) = guard.clone() {
                return Ok(cached);
            }
        }
    }
    let report = crate::native_bench::runner::probe_backends_via_subprocess().await?;
    if let Ok(mut guard) = state.graphics_probe.lock() {
        *guard = Some(report.clone());
    }
    Ok(report)
}

#[tauri::command]
pub fn get_comparison_report(
    state: State<'_, AppState>,
    baseline_id: String,
    challenger_id: String,
) -> Result<ComparisonReport, String> {
    state.db.build_comparison_report(&baseline_id, &challenger_id)
}

#[tauri::command]
pub fn export_report(
    state: State<'_, AppState>,
    baseline_id: String,
    challenger_id: String,
    format: ExportFormat,
) -> Result<String, String> {
    let report = state.db.build_comparison_report(&baseline_id, &challenger_id)?;
    export_comparison(&report, &format)
}

#[tauri::command]
pub fn seed_demo_data(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.seed_demo_ab_dataset()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.db.get_settings()
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    if !settings.ollama_endpoint.trim().is_empty() {
        validate_local_endpoint(&settings.ollama_endpoint)?;
    }
    if !settings.openai_endpoint.trim().is_empty() {
        validate_local_endpoint(&settings.openai_endpoint)?;
    }
    if !settings.comfyui_endpoint.trim().is_empty() {
        validate_local_endpoint(&settings.comfyui_endpoint)?;
    }
    state.db.save_settings(&settings)
}

#[tauri::command]
pub fn list_preswap_steps(state: State<'_, AppState>) -> Result<Vec<PreswapStep>, String> {
    state.db.list_preswap_steps()
}

#[tauri::command]
pub fn toggle_preswap_step(
    state: State<'_, AppState>,
    id: i64,
    completed: bool,
) -> Result<Vec<PreswapStep>, String> {
    state.db.toggle_preswap_step(id, completed)
}

#[tauri::command]
pub fn get_db_diagnostics(state: State<'_, AppState>) -> Result<DbDiagnostics, String> {
    state.db.diagnostics()
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let parsed = url::Url::parse(url.trim()).map_err(|e| format!("Invalid URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// URLs are allowed.".to_string());
    }
    let target = parsed.as_str();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", target])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }

    Ok(())
}

fn validate_github_download_url(raw: &str) -> Result<url::Url, String> {
    let parsed = url::Url::parse(raw.trim()).map_err(|e| format!("Invalid download URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Refusing non-HTTPS download URL.".to_string());
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host != "github.com" && !host.ends_with(".githubusercontent.com") {
        return Err(format!("Refusing download from unexpected host: {host}"));
    }
    Ok(parsed)
}

fn tools_dir_for_db(db_path: &std::path::Path) -> std::path::PathBuf {
    db_path
        .parent()
        .map(|p| p.join("tools"))
        .unwrap_or_else(|| std::path::PathBuf::from("tools"))
}

#[derive(serde::Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(serde::Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[tauri::command]
pub async fn download_latest_tool(
    state: State<'_, AppState>,
    tool: String,
) -> Result<crate::models::ToolDownloadResult, String> {
    let tool_key = tool.trim().to_ascii_lowercase();
    let api_url = match tool_key.as_str() {
        "presentmon" => "https://api.github.com/repos/GameTechDev/PresentMon/releases/latest",
        "lhm" => "https://api.github.com/repos/LibreHardwareMonitor/LibreHardwareMonitor/releases/latest",
        _ => return Err(format!("Unsupported tool: {tool}")),
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent("Tach-Benchmark-Studio")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp = client
        .get(api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to query GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}.", resp.status()));
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub release metadata: {e}"))?;

    let asset = match tool_key.as_str() {
        "presentmon" => release
            .assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".exe") && n.contains("presentmon") && n.contains("x64")
            })
            .or_else(|| {
                release.assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("presentmon")
                })
            }),
        "lhm" => release
            .assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".zip") && n.contains("librehardwaremonitor") && n.contains("net4")
            })
            .or_else(|| {
                release.assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".zip") && n.contains("librehardwaremonitor")
                })
            }),
        _ => None,
    }
    .ok_or_else(|| {
        format!(
            "No compatible release asset found in {} ({}).",
            tool_key, release.tag_name
        )
    })?;

    let dl_url = validate_github_download_url(&asset.browser_download_url)?;
    let dl_resp = client
        .get(dl_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !dl_resp.status().is_success() {
        return Err(format!("Download returned HTTP {}.", dl_resp.status()));
    }

    let bytes = dl_resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading downloaded file: {e}"))?;

    let tools_dir = tools_dir_for_db(&state.db.db_path);
    std::fs::create_dir_all(&tools_dir)
        .map_err(|e| format!("Failed to create tools directory: {e}"))?;

    if tool_key == "presentmon" {
        let exe_path = tools_dir.join("PresentMon.exe");
        std::fs::write(&exe_path, &bytes)
            .map_err(|e| format!("Failed to save PresentMon.exe: {e}"))?;
        let exe_str = exe_path.to_string_lossy().to_string();

        let mut settings = state.db.get_settings()?;
        settings.presentmon_path = exe_str.clone();
        state.db.save_settings(&settings)?;

        return Ok(crate::models::ToolDownloadResult {
            tool: tool_key,
            version: release.tag_name.clone(),
            exe_path: exe_str,
            message: format!("Downloaded PresentMon {} and saved path.", release.tag_name),
        });
    }

    // LibreHardwareMonitor (.zip archive)
    let zip_path = tools_dir.join("LibreHardwareMonitor.zip");
    std::fs::write(&zip_path, &bytes)
        .map_err(|e| format!("Failed to save LibreHardwareMonitor archive: {e}"))?;

    let extract_dir = tools_dir.join("LibreHardwareMonitor");
    let _ = std::fs::remove_dir_all(&extract_dir);
    std::fs::create_dir_all(&extract_dir)
        .map_err(|e| format!("Failed to create extraction directory: {e}"))?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let zip_esc = zip_path.to_string_lossy().replace('\'', "''");
        let dst_esc = extract_dir.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Expand-Archive -LiteralPath '{zip_esc}' -DestinationPath '{dst_esc}' -Force"
        );
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to extract archive: {e}"))?;
        let _ = std::fs::remove_file(&zip_path);
        if !output.status.success() {
            return Err("Failed to extract LibreHardwareMonitor archive.".to_string());
        }
        let exe_path = extract_dir.join("LibreHardwareMonitor.exe");
        let exe_str = exe_path.to_string_lossy().to_string();
        if !exe_path.exists() {
            return Err("Extracted archive did not contain LibreHardwareMonitor.exe.".to_string());
        }

        return Ok(crate::models::ToolDownloadResult {
            tool: tool_key,
            version: release.tag_name.clone(),
            exe_path: exe_str,
            message: format!(
                "Downloaded LibreHardwareMonitor {}. Launch it as Administrator to report GPU sensors.",
                release.tag_name
            ),
        });
    }

    #[cfg(not(windows))]
    {
        let _ = std::fs::remove_file(&zip_path);
        Err("LibreHardwareMonitor is a Windows-only tool.".to_string())
    }
}

#[tauri::command]
pub fn get_tool_paths(state: State<'_, AppState>) -> crate::models::ToolPaths {
    let tools_dir = tools_dir_for_db(&state.db.db_path);
    let lhm = tools_dir
        .join("LibreHardwareMonitor")
        .join("LibreHardwareMonitor.exe");
    let presentmon = tools_dir.join("PresentMon.exe");
    crate::models::ToolPaths {
        lhm_exe_path: lhm.exists().then(|| lhm.to_string_lossy().to_string()),
        presentmon_exe_path: presentmon
            .exists()
            .then(|| presentmon.to_string_lossy().to_string()),
    }
}

#[tauri::command]
pub async fn poll_telemetry_now(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<TelemetrySample>, String> {
    let settings = state.db.get_settings()?;
    Ok(state.telemetry.poll_now(&app, &state.db, &settings).await)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPreviewPayload {
    pub kind: String,
    pub mime_type: String,
    pub filename: String,
    pub data_url: Option<String>,
    pub text_content: Option<String>,
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[tauri::command]
pub fn read_artifact_preview(
    state: State<'_, AppState>,
    path: String,
) -> Result<ArtifactPreviewPayload, String> {
    let requested = std::path::PathBuf::from(path.trim());
    let candidate = if requested.is_absolute() {
        requested
    } else {
        let cleaned = path.trim().trim_start_matches("artifacts/").trim_start_matches("artifacts\\");
        state.db.artifacts_dir.join(cleaned)
    };

    let base_canon = std::fs::canonicalize(&state.db.artifacts_dir)
        .map_err(|e| format!("Artifacts directory unavailable: {e}"))?;
    let target_canon = std::fs::canonicalize(&candidate)
        .map_err(|e| format!("Artifact file not found: {e}"))?;

    if !target_canon.starts_with(&base_canon) {
        return Err("Access denied: artifact path is outside the Tach artifacts directory.".to_string());
    }

    let filename = target_canon
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("artifact")
        .to_string();
    let ext = target_canon
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let (kind, mime_type) = match ext.as_str() {
        "png" => ("image", "image/png"),
        "jpg" | "jpeg" => ("image", "image/jpeg"),
        "webp" => ("image", "image/webp"),
        "gif" => ("image", "image/gif"),
        "bmp" => ("image", "image/bmp"),
        "mp4" => ("video", "video/mp4"),
        "webm" => ("video", "video/webm"),
        "csv" => ("text", "text/csv"),
        "json" => ("text", "application/json"),
        "txt" | "log" | "md" => ("text", "text/plain"),
        _ => ("binary", "application/octet-stream"),
    };

    if kind == "text" {
        let content = std::fs::read_to_string(&target_canon)
            .map_err(|e| format!("Failed to read artifact text: {e}"))?;
        let truncated = if content.len() > 200_000 {
            format!("{}\n… (truncated)", &content[..200_000])
        } else {
            content
        };
        return Ok(ArtifactPreviewPayload {
            kind: kind.to_string(),
            mime_type: mime_type.to_string(),
            filename,
            data_url: None,
            text_content: Some(truncated),
        });
    }

    let bytes = std::fs::read(&target_canon)
        .map_err(|e| format!("Failed to read artifact file: {e}"))?;
    let b64 = base64_encode(&bytes);
    Ok(ArtifactPreviewPayload {
        kind: kind.to_string(),
        mime_type: mime_type.to_string(),
        filename,
        data_url: Some(format!("data:{mime_type};base64,{b64}")),
        text_content: None,
    })
}

fn upsert_lhm_config_key(xml: &str, key: &str, value: &str) -> String {
    let needle = format!("key=\"{key}\"");
    if let Some(pos) = xml.find(&needle) {
        let after = &xml[pos..];
        if let Some(val_rel) = after.find("value=\"") {
            let val_start = pos + val_rel + "value=\"".len();
            if let Some(val_end_rel) = xml[val_start..].find('"') {
                let val_end = val_start + val_end_rel;
                let mut updated = String::with_capacity(xml.len() + value.len());
                updated.push_str(&xml[..val_start]);
                updated.push_str(value);
                updated.push_str(&xml[val_end..]);
                return updated;
            }
        }
    }

    let entry = format!("    <add key=\"{key}\" value=\"{value}\" />\n");
    if let Some(close_pos) = xml.find("</appSettings>") {
        let mut updated = String::with_capacity(xml.len() + entry.len());
        updated.push_str(&xml[..close_pos]);
        updated.push_str(&entry);
        updated.push_str(&xml[close_pos..]);
        return updated;
    }

    xml.to_string()
}

fn ensure_lhm_config(exe_dir: &std::path::Path) -> Result<(), String> {
    let config_path = exe_dir.join("LibreHardwareMonitor.config");
    let mut xml = std::fs::read_to_string(&config_path).unwrap_or_else(|_| {
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration>\n  <appSettings>\n  </appSettings>\n</configuration>\n"
            .to_string()
    });

    if !xml.contains("<appSettings>") && !xml.contains("</appSettings>") {
        xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<configuration>\n  <appSettings>\n  </appSettings>\n</configuration>\n"
            .to_string();
    }

    xml = upsert_lhm_config_key(&xml, "runWebServerMenuItem", "true");
    xml = upsert_lhm_config_key(&xml, "startMinMenuItem", "true");
    xml = upsert_lhm_config_key(&xml, "minTrayMenuItem", "true");
    xml = upsert_lhm_config_key(&xml, "listenerPort", "8085");

    std::fs::write(&config_path, xml)
        .map_err(|e| format!("Failed to update LibreHardwareMonitor.config: {e}"))
}

#[tauri::command]
pub fn launch_lhm(state: State<'_, AppState>) -> Result<String, String> {
    state.telemetry.reset_provider_backoffs();
    let exe_path = tools_dir_for_db(&state.db.db_path)
        .join("LibreHardwareMonitor")
        .join("LibreHardwareMonitor.exe");

    if !exe_path.exists() {
        return Err(
            "LibreHardwareMonitor is not downloaded yet. Click Download Latest first.".to_string(),
        );
    }

    if let Some(parent) = exe_path.parent() {
        let _ = ensure_lhm_config(parent);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let exe_esc = exe_path.to_string_lossy().replace('\'', "''");
        let work_esc = exe_path
            .parent()
            .map(|p| p.to_string_lossy().replace('\'', "''"))
            .unwrap_or_default();
        let script = format!(
            "Start-Process -FilePath '{exe_esc}' -WorkingDirectory '{work_esc}' -WindowStyle Minimized -Verb RunAs"
        );
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to launch LibreHardwareMonitor: {e}"))?;
        return Ok(
            "Requested Windows UAC launch for LibreHardwareMonitor (minimized with web server on port 8085)."
                .to_string(),
        );
    }

    #[cfg(not(windows))]
    {
        Err("LibreHardwareMonitor is Windows-only.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_and_inserts_lhm_config_keys() {
        let base = "<?xml version=\"1.0\"?>\n<configuration>\n  <appSettings>\n    <add key=\"listenerPort\" value=\"8080\" />\n  </appSettings>\n</configuration>\n";
        let updated = upsert_lhm_config_key(base, "listenerPort", "8085");
        let updated = upsert_lhm_config_key(&updated, "runWebServerMenuItem", "true");
        assert!(updated.contains("key=\"listenerPort\" value=\"8085\""));
        assert!(!updated.contains("value=\"8080\""));
        assert!(updated.contains("key=\"runWebServerMenuItem\" value=\"true\""));
    }
}
