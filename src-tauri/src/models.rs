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
    // Comprehensive GPU specs
    pub gpu_catalog_id: Option<String>,
    pub gpu_architecture: Option<String>,
    pub gpu_memory_type: Option<String>,
    pub gpu_memory_bus_bit: Option<i64>,
    pub gpu_memory_bandwidth_gbps: Option<f64>,
    pub gpu_pcie_interface: Option<String>,
    pub gpu_tdp_w: Option<i64>,
    pub gpu_fp8_native: bool,
    // Comprehensive CPU specs
    pub cpu_catalog_id: Option<String>,
    pub cpu_vendor: Option<String>,
    pub cpu_architecture: Option<String>,
    pub cpu_socket: Option<String>,
    pub cpu_cores: Option<i64>,
    pub cpu_threads: Option<i64>,
    // Motherboard / Chipset
    pub chipset_id: Option<String>,
    pub chipset_name: Option<String>,
    pub motherboard_model: Option<String>,
    pub bios_version: Option<String>,
    // System Memory (RAM)
    pub ram_catalog_id: Option<String>,
    pub ram_type: Option<String>,
    pub ram_speed_mts: Option<i64>,
    pub ram_timings: Option<String>,
    pub ram_channels: Option<String>,
    pub ram_ecc: bool,
    // Platform & Environment
    pub storage_spec: Option<String>,
    pub psu_spec: Option<String>,
    pub os_version: Option<String>,
    pub power_plan: Option<String>,
    pub chassis_cooling: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileInput {
    pub label: String,
    pub gpu_vendor: String,
    pub gpu_name: String,
    pub vram_mb: i64,
    pub driver_version: String,
    #[serde(default)]
    pub vbios: Option<String>,
    pub cpu_name: String,
    pub ram_gb: i64,
    pub rebar_enabled: bool,
    pub hags_enabled: bool,
    pub monitor_config_json: String,
    #[serde(default)]
    pub ambient_temp_c: Option<f64>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub gpu_catalog_id: Option<String>,
    #[serde(default)]
    pub gpu_architecture: Option<String>,
    #[serde(default)]
    pub gpu_memory_type: Option<String>,
    #[serde(default)]
    pub gpu_memory_bus_bit: Option<i64>,
    #[serde(default)]
    pub gpu_memory_bandwidth_gbps: Option<f64>,
    #[serde(default)]
    pub gpu_pcie_interface: Option<String>,
    #[serde(default)]
    pub gpu_tdp_w: Option<i64>,
    #[serde(default)]
    pub gpu_fp8_native: bool,
    #[serde(default)]
    pub cpu_catalog_id: Option<String>,
    #[serde(default)]
    pub cpu_vendor: Option<String>,
    #[serde(default)]
    pub cpu_architecture: Option<String>,
    #[serde(default)]
    pub cpu_socket: Option<String>,
    #[serde(default)]
    pub cpu_cores: Option<i64>,
    #[serde(default)]
    pub cpu_threads: Option<i64>,
    #[serde(default)]
    pub chipset_id: Option<String>,
    #[serde(default)]
    pub chipset_name: Option<String>,
    #[serde(default)]
    pub motherboard_model: Option<String>,
    #[serde(default)]
    pub bios_version: Option<String>,
    #[serde(default)]
    pub ram_catalog_id: Option<String>,
    #[serde(default)]
    pub ram_type: Option<String>,
    #[serde(default)]
    pub ram_speed_mts: Option<i64>,
    #[serde(default)]
    pub ram_timings: Option<String>,
    #[serde(default)]
    pub ram_channels: Option<String>,
    #[serde(default)]
    pub ram_ecc: bool,
    #[serde(default)]
    pub storage_spec: Option<String>,
    #[serde(default)]
    pub psu_spec: Option<String>,
    #[serde(default)]
    pub os_version: Option<String>,
    #[serde(default)]
    pub power_plan: Option<String>,
    #[serde(default)]
    pub chassis_cooling: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuitePreset {
    pub id: String,
    pub module_type: ModuleType,
    pub preset_name: String,
    pub config_json: String,
    pub is_locked: bool,
    #[serde(default)]
    pub is_archived: bool,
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
    #[serde(default)]
    pub scene_id: Option<String>,
    #[serde(default)]
    pub adapter_name: Option<String>,
    #[serde(default)]
    pub render_resolution: Option<String>,
    #[serde(default)]
    pub msaa_samples: Option<i64>,
    #[serde(default)]
    pub vsync_enabled: Option<bool>,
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
            openai_endpoint: String::new(),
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
    #[serde(default)]
    pub latest_fps: Option<f64>,
    #[serde(default)]
    pub latest_frame_time_ms: Option<f64>,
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
            latest_fps: None,
            latest_frame_time_ms: None,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelaunchResult {
    pub exiting: bool,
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
pub struct OllamaPullProgress {
    pub model_name: String,
    pub status: String,
    pub completed: Option<u64>,
    pub total: Option<u64>,
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyWorkflowCheckInput {
    pub id: String,
    pub workflow_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ComfyMissingModel {
    pub node_id: String,
    pub class_type: String,
    pub input_name: String,
    pub model_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyWorkflowValidation {
    pub id: String,
    pub status: String, // "valid" | "missing_models" | "missing_nodes" | "no_workflow" | "invalid_json" | "unreachable"
    pub missing_models: Vec<ComfyMissingModel>,
    pub missing_nodes: Vec<String>,
    pub details: String,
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
    #[serde(default)]
    pub baseline_low_1pct_fps: Option<f64>,
    #[serde(default)]
    pub challenger_low_1pct_fps: Option<f64>,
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
    #[serde(default)]
    pub low_1pct_fps: Option<f64>,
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
pub struct CatalogGpu {
    pub id: String,
    pub vendor: String,
    pub family: String,
    pub model_name: String,
    pub architecture: String,
    pub vram_mb: i64,
    pub memory_type: String,
    pub memory_bus_bit: i64,
    pub memory_bandwidth_gbps: f64,
    pub pcie_interface: String,
    pub tdp_w: i64,
    pub fp8_native: bool,
    pub preferred_backend: String,
    pub release_year: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCpu {
    pub id: String,
    pub vendor: String,
    pub family: String,
    pub model_name: String,
    pub architecture: String,
    pub socket: String,
    pub cores: i64,
    pub threads: i64,
    pub base_clock_ghz: f64,
    pub boost_clock_ghz: f64,
    pub l3_cache_mb: i64,
    pub tdp_w: i64,
    pub supported_memory: String,
    pub pcie_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogChipset {
    pub id: String,
    pub vendor: String,
    pub name: String,
    pub socket: String,
    pub pcie_gpu_gen: String,
    pub pcie_nvme_gen: String,
    pub memory_types: Vec<String>,
    pub max_memory_channels: i64,
    pub supports_rebar: bool,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMemoryKit {
    pub id: String,
    pub label: String,
    pub mem_type: String,
    pub speed_mts: i64,
    pub cas_latency: i64,
    pub timings: String,
    pub bandwidth_gbps_dual: f64,
    pub form_factor: String,
    pub ecc: bool,
    pub profile_standard: String,
    pub capacities_gb: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlatformOption {
    pub id: String,
    pub label: String,
    pub spec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlatformOptions {
    pub storage: Vec<CatalogPlatformOption>,
    pub psus: Vec<CatalogPlatformOption>,
    pub displays: Vec<CatalogPlatformOption>,
    pub os_configs: Vec<CatalogPlatformOption>,
    pub cooling_options: Vec<CatalogPlatformOption>,
    pub ram_capacities_gb: Vec<i64>,
    pub ram_channel_configs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareCatalog {
    pub version: String,
    pub gpus: Vec<CatalogGpu>,
    pub cpus: Vec<CatalogCpu>,
    pub chipsets: Vec<CatalogChipset>,
    pub memory_kits: Vec<CatalogMemoryKit>,
    pub platform_options: CatalogPlatformOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCounts {
    pub gpus: i64,
    pub cpus: i64,
    pub chipsets: i64,
    pub memory_kits: i64,
    pub platform_options: i64,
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
    pub catalog_counts: CatalogCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDownloadResult {
    pub tool: String,
    pub version: String,
    pub exe_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPaths {
    pub lhm_exe_path: Option<String>,
    pub presentmon_exe_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Html,
    Csv,
    Json,
    Markdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDisplay {
    pub device_name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub is_primary: bool,
    pub hdr_enabled: Option<bool>,
    pub spec: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedSystemInfo {
    pub gpu_vendor: Option<String>,
    pub gpu_name: Option<String>,
    pub vram_mb: Option<i64>,
    pub driver_version: Option<String>,
    pub cpu_vendor: Option<String>,
    pub cpu_name: Option<String>,
    pub cpu_cores: Option<i64>,
    pub cpu_threads: Option<i64>,
    pub motherboard_model: Option<String>,
    pub bios_version: Option<String>,
    pub ram_gb: Option<i64>,
    pub ram_type: Option<String>,
    pub ram_speed_mts: Option<i64>,
    pub ram_channels: Option<String>,
    pub ram_ecc: Option<bool>,
    pub storage_spec: Option<String>,
    pub os_version: Option<String>,
    pub power_plan: Option<String>,
    pub hags_enabled: Option<bool>,
    pub vbios: Option<String>,
    pub rebar_enabled: Option<bool>,
    pub gpu_tdp_w: Option<i64>,
    pub gpu_pcie_interface: Option<String>,
    pub displays: Vec<DetectedDisplay>,
}
