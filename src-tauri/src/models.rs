use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModuleType {
    Llm,
    Comfyui,
    Gaming,
}

impl ModuleType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ModuleType::Llm => "llm",
            ModuleType::Comfyui => "comfyui",
            ModuleType::Gaming => "gaming",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "comfyui" => ModuleType::Comfyui,
            "gaming" => ModuleType::Gaming,
            _ => ModuleType::Llm,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Aborted,
}

impl RunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunStatus::Pending => "pending",
            RunStatus::Running => "running",
            RunStatus::Completed => "completed",
            RunStatus::Failed => "failed",
            RunStatus::Aborted => "aborted",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "running" => RunStatus::Running,
            "completed" => RunStatus::Completed,
            "failed" => RunStatus::Failed,
            "aborted" => RunStatus::Aborted,
            _ => RunStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunPhase {
    Idle,
    Preflight,
    IdleBaseline,
    WarmupRun,
    CooldownGate,
    MeasuredRun,
    Finalize,
    Complete,
    Aborted,
    FailedOom,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorConfig {
    pub primary: String,
    pub secondary: Option<String>,
    pub hdr_enabled: bool,
    pub vrr_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub id: String,
    pub label: String,
    pub gpu_vendor: String,
    pub gpu_name: String,
    pub vram_mb: i64,
    pub driver_version: String,
    pub vbios: Option<String>,
    pub cpu_name: String,
    pub ram_gb: i64,
    pub rebar_enabled: bool,
    pub hags_enabled: bool,
    pub monitor_config_json: String,
    pub ambient_temp_c: Option<f64>,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileInput {
    pub label: String,
    pub gpu_vendor: String,
    pub gpu_name: String,
    pub vram_mb: i64,
    pub driver_version: String,
    pub vbios: Option<String>,
    pub cpu_name: String,
    pub ram_gb: i64,
    pub rebar_enabled: bool,
    pub hags_enabled: bool,
    pub monitor_config_json: String,
    pub ambient_temp_c: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuitePreset {
    pub id: String,
    pub module_type: ModuleType,
    pub preset_name: String,
    pub config_json: String,
    pub is_locked: bool,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkRun {
    pub id: String,
    pub profile_id: String,
    pub preset_id: String,
    pub status: RunStatus,
    pub is_warmup: bool,
    pub iteration_index: i64,
    pub started_at_utc: String,
    pub ended_at_utc: Option<String>,
    pub idle_power_w: Option<f64>,
    pub idle_temp_c: Option<f64>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmSample {
    pub id: i64,
    pub run_id: String,
    pub endpoint_type: String,
    pub model_name: String,
    pub quant_label: String,
    pub backend_tag: String,
    pub prompt_tokens: i64,
    pub output_tokens: i64,
    pub ttft_ms: f64,
    pub tpot_mean_ms: f64,
    pub tpot_p95_ms: f64,
    pub prefill_tps: f64,
    pub decode_tps: f64,
    pub cold_load_ms: Option<f64>,
    pub total_ms: f64,
    pub peak_vram_mb: f64,
    pub ram_spillover_flag: bool,
    pub output_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmRunRequest {
    pub endpoint_url: String,
    pub endpoint_type: String,
    pub auth_header: Option<String>,
    pub model_name: String,
    pub quant_label: String,
    pub backend_tag: String,
    pub prompt: String,
    pub num_ctx: i64,
    pub max_tokens: i64,
    pub temperature: f64,
    pub seed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyUiSample {
    pub id: i64,
    pub run_id: String,
    pub endpoint_url: String,
    pub prompt_id: String,
    pub workflow_hash: String,
    pub resolution: String,
    pub batch_size: i64,
    pub steps: i64,
    pub cfg: f64,
    pub sampler: String,
    pub seed: i64,
    pub wall_time_s: f64,
    pub sampling_time_s: f64,
    pub avg_s_per_it: f64,
    pub cold_load_s: Option<f64>,
    pub peak_vram_mb: f64,
    pub energy_wh: f64,
    pub ssim_score: Option<f64>,
    pub artifact_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamingCapture {
    pub id: i64,
    pub run_id: String,
    pub game_title: String,
    pub api: String,
    pub resolution: String,
    pub preset_label: String,
    pub upscaler_mode: String,
    pub rt_enabled: bool,
    pub capture_mode: String,
    pub duration_s: f64,
    pub frame_count: i64,
    pub avg_fps: f64,
    pub low_1pct_fps: f64,
    pub low_01pct_fps: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub gpu_busy_pct: f64,
    pub stutter_count: i64,
    pub avg_power_w: f64,
    pub fps_per_watt: f64,
    pub raw_csv_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySample {
    pub id: i64,
    pub run_id: Option<String>,
    pub elapsed_ms: i64,
    pub timestamp_utc: String,
    pub provider: String,
    pub gpu_temp_c: f64,
    pub hotspot_temp_c: f64,
    pub mem_temp_c: Option<f64>,
    pub power_w: f64,
    pub core_clock_mhz: f64,
    pub mem_clock_mhz: f64,
    pub fan_rpm: Option<i64>,
    pub fan_pct: Option<f64>,
    pub gpu_util_pct: f64,
    pub vram_used_mb: f64,
    pub cpu_temp_c: Option<f64>,
    pub cpu_power_w: Option<f64>,
    pub cpu_util_pct: Option<f64>,
    pub ram_used_gb: Option<f64>,
    pub throttle_flags: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub polling_interval_ms: u64,
    pub sensor_provider: String,
    pub cooldown_target_c: f64,
    pub cooldown_slope_c_per_15s: f64,
    pub thermal_core_limit_c: f64,
    pub thermal_hotspot_limit_c: f64,
    pub thermal_hold_seconds: u64,
    pub ollama_endpoint: String,
    pub openai_endpoint: String,
    pub comfyui_endpoint: String,
    pub presentmon_path: String,
    pub global_hotkey: String,
    pub idle_baseline_seconds: u64,
    pub measured_iterations: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            polling_interval_ms: 500,
            sensor_provider: "auto".to_string(),
            cooldown_target_c: 45.0,
            cooldown_slope_c_per_15s: 2.0,
            thermal_core_limit_c: 95.0,
            thermal_hotspot_limit_c: 110.0,
            thermal_hold_seconds: 3,
            ollama_endpoint: "http://127.0.0.1:11434".to_string(),
            openai_endpoint: "http://127.0.0.1:1234".to_string(),
            comfyui_endpoint: "http://127.0.0.1:8188".to_string(),
            presentmon_path: "PresentMon.exe".to_string(),
            global_hotkey: "Ctrl+Shift+F10".to_string(),
            idle_baseline_seconds: 30,
            measured_iterations: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestratorState {
    pub phase: RunPhase,
    pub run_id: Option<String>,
    pub profile_id: Option<String>,
    pub preset_id: Option<String>,
    pub iteration: u32,
    pub total_iterations: u32,
    pub progress_pct: f64,
    pub message: String,
    pub dry_run: bool,
    pub current_step: u32,
    pub total_steps: u32,
    pub latest_ttft_ms: Option<f64>,
    pub latest_decode_tps: Option<f64>,
    pub updated_at_utc: String,
}

impl Default for OrchestratorState {
    fn default() -> Self {
        Self {
            phase: RunPhase::Idle,
            run_id: None,
            profile_id: None,
            preset_id: None,
            iteration: 0,
            total_iterations: 3,
            progress_pct: 0.0,
            message: "Ready to execute benchmark suite".to_string(),
            dry_run: true,
            current_step: 0,
            total_steps: 0,
            latest_ttft_ms: None,
            latest_decode_tps: None,
            updated_at_utc: chrono::Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThermalAlertEvent {
    pub gpu_temp_c: f64,
    pub hotspot_temp_c: f64,
    pub limit_core_c: f64,
    pub limit_hotspot_c: f64,
    pub duration_s: f64,
    pub timestamp_utc: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevationStatus {
    pub platform: String,
    pub is_windows: bool,
    pub is_elevated: bool,
    pub requires_elevation: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointHealth {
    pub endpoint_url: String,
    pub service_type: String,
    pub reachable: bool,
    pub latency_ms: Option<f64>,
    pub details: String,
    pub models_or_stats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatisticalSummary {
    pub count: usize,
    pub median: f64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub std_dev: f64,
    pub cv_pct: f64,
    pub is_unstable: bool,
    pub meets_repeatability_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetComparisonRow {
    pub preset_id: String,
    pub preset_name: String,
    pub module_type: ModuleType,
    pub metric_label: String,
    pub unit: String,
    pub higher_is_better: bool,
    pub baseline_median: f64,
    pub challenger_median: f64,
    pub abs_delta: f64,
    pub pct_delta: f64,
    pub speedup: f64,
    pub baseline_efficiency: f64,
    pub challenger_efficiency: f64,
    pub efficiency_label: String,
    pub efficiency_delta_pct: f64,
    pub baseline_cv_pct: f64,
    pub challenger_cv_pct: f64,
    pub unstable_flag: bool,
    pub baseline_backend: String,
    pub challenger_backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonReport {
    pub generated_at_utc: String,
    pub baseline_profile: HardwareProfile,
    pub challenger_profile: HardwareProfile,
    pub rows: Vec<PresetComparisonRow>,
    pub avg_llm_speedup: Option<f64>,
    pub avg_comfy_speedup: Option<f64>,
    pub avg_gaming_speedup: Option<f64>,
    pub avg_efficiency_delta_pct: Option<f64>,
    pub fairness_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunListItem {
    pub id: String,
    pub profile_id: String,
    pub profile_label: String,
    pub preset_id: String,
    pub preset_name: String,
    pub module_type: ModuleType,
    pub status: RunStatus,
    pub is_warmup: bool,
    pub iteration_index: i64,
    pub started_at_utc: String,
    pub ended_at_utc: Option<String>,
    pub primary_metric_label: String,
    pub primary_metric_value: Option<f64>,
    pub efficiency_label: String,
    pub efficiency_value: Option<f64>,
    pub cv_pct: Option<f64>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    pub run: BenchmarkRun,
    pub profile: HardwareProfile,
    pub preset: SuitePreset,
    pub llm_samples: Vec<LlmSample>,
    pub comfyui_samples: Vec<ComfyUiSample>,
    pub gaming_captures: Vec<GamingCapture>,
    pub telemetry_samples: Vec<TelemetrySample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreswapStep {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbDiagnostics {
    pub db_path: String,
    pub journal_mode: String,
    pub profiles_count: i64,
    pub presets_count: i64,
    pub runs_count: i64,
    pub telemetry_count: i64,
    pub artifacts_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Html,
    Csv,
    Json,
    Markdown,
}
