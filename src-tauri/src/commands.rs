use crate::comfyui::{check_comfyui_endpoint, validate_comfyui_workflows};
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
    let ollama = check_llm_endpoint(&settings.ollama_endpoint, "ollama").await;
    let openai = check_llm_endpoint(&settings.openai_endpoint, "openai").await;
    let comfy = check_comfyui_endpoint(&settings.comfyui_endpoint).await;
    Ok(vec![ollama, openai, comfy])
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
    validate_local_endpoint(&settings.ollama_endpoint)?;
    validate_local_endpoint(&settings.openai_endpoint)?;
    validate_local_endpoint(&settings.comfyui_endpoint)?;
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
