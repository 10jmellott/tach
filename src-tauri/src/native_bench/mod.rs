pub mod geometry;
pub mod probe;
pub mod renderer;
pub mod runner;
pub mod shaders;
pub mod window;

use crate::stats::GamingMetricsSummary;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Native GPU graphics API backend selection.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsApi {
    #[default]
    Auto,
    Vulkan,
    Dx12,
    Opengl,
    Metal,
}

impl GraphicsApi {
    pub fn from_str_lossy(raw: &str) -> Self {
        let s = raw.trim().to_ascii_lowercase();
        match s.as_str() {
            "vulkan" | "vk" => Self::Vulkan,
            "dx12" | "d3d12" | "directx 12" | "directx12" => Self::Dx12,
            "opengl" | "gl" | "gles" | "opengl es" => Self::Opengl,
            "metal" | "mtl" => Self::Metal,
            _ => Self::Auto,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Vulkan => "vulkan",
            Self::Dx12 => "dx12",
            Self::Opengl => "opengl",
            Self::Metal => "metal",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best Native)",
            Self::Vulkan => "Vulkan",
            Self::Dx12 => "DirectX 12",
            Self::Opengl => "OpenGL",
            Self::Metal => "Metal",
        }
    }

    pub fn to_wgpu_backends(self) -> wgpu::Backends {
        match self {
            Self::Auto => {
                wgpu::Backends::VULKAN
                    | wgpu::Backends::DX12
                    | wgpu::Backends::METAL
                    | wgpu::Backends::GL
            }
            Self::Vulkan => wgpu::Backends::VULKAN,
            Self::Dx12 => wgpu::Backends::DX12,
            Self::Opengl => wgpu::Backends::GL,
            Self::Metal => wgpu::Backends::METAL,
        }
    }
}

pub fn wgpu_backend_key(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "vulkan",
        wgpu::Backend::Dx12 => "dx12",
        wgpu::Backend::Gl => "opengl",
        wgpu::Backend::Metal => "metal",
        wgpu::Backend::BrowserWebGpu => "webgpu",
        wgpu::Backend::Noop => "noop",
    }
}

pub fn wgpu_backend_display_name(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Noop => "Noop",
    }
}

/// Built-in procedural 3D rasterization workload scenes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BenchScene {
    #[default]
    FurTorus,
    GeometryKnot,
    ShaderTunnel,
    PbrGrid,
}

impl BenchScene {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "geometry_knot" | "knot" | "tessellated_knot" => Self::GeometryKnot,
            "shader_tunnel" | "tunnel" | "volumetric_core" | "sdf" => Self::ShaderTunnel,
            "pbr_grid" | "pbr" | "monolith_grid" => Self::PbrGrid,
            _ => Self::FurTorus,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::FurTorus => "fur_torus",
            Self::GeometryKnot => "geometry_knot",
            Self::ShaderTunnel => "shader_tunnel",
            Self::PbrGrid => "pbr_grid",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::FurTorus => "Fur Torus",
            Self::GeometryKnot => "Tessellated Knot",
            Self::ShaderTunnel => "Volumetric Core",
            Self::PbrGrid => "PBR Monolith Array",
        }
    }
}

/// Geometric/shader complexity tier.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityTier {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
    Extreme,
}

impl QualityTier {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Self::Low,
            "medium" | "med" => Self::Medium,
            "ultra" => Self::Ultra,
            "extreme" => Self::Extreme,
            _ => Self::High,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Ultra => "ultra",
            Self::Extreme => "extreme",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
            Self::Extreme => "Extreme",
        }
    }

    pub fn level_u32(self) -> u32 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Ultra => 3,
            Self::Extreme => 4,
        }
    }
}

/// Native GPU spatial upscaling / sharpening pass mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpscalerMode {
    #[default]
    None,
    Bilinear,
    Bicubic,
    Cas,
    Fsr1,
}

impl UpscalerMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        let s = raw.trim().to_ascii_lowercase();
        if s.contains("fsr") {
            Self::Fsr1
        } else if s.contains("cas") {
            Self::Cas
        } else if s.contains("bicubic") {
            Self::Bicubic
        } else if s.contains("bilinear") {
            Self::Bilinear
        } else {
            Self::None
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bilinear => "bilinear",
            Self::Bicubic => "bicubic",
            Self::Cas => "cas",
            Self::Fsr1 => "fsr1",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::None => "Native",
            Self::Bilinear => "Bilinear",
            Self::Bicubic => "Bicubic",
            Self::Cas => "CAS",
            Self::Fsr1 => "FSR1 (EASU+RCAS)",
        }
    }
}

/// Configuration for a native Rust rasterization benchmark run.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeBenchConfig {
    #[serde(default)]
    pub scene: BenchScene,
    #[serde(default)]
    pub api: GraphicsApi,
    #[serde(default = "default_resolution")]
    pub resolution: String,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub quality: QualityTier,
    #[serde(default = "default_msaa")]
    pub msaa: u32,
    #[serde(default)]
    pub upscaler: UpscalerMode,
    #[serde(default = "default_render_scale")]
    pub render_scale_pct: u32,
    #[serde(default = "default_sharpness")]
    pub sharpness: f32,
    #[serde(default)]
    pub vsync: bool,
    #[serde(default = "default_duration_s")]
    pub duration_s: u32,
    #[serde(default = "default_warmup_s")]
    pub warmup_s: u32,
    #[serde(default = "default_true")]
    pub show_overlay: bool,
}

fn default_resolution() -> String {
    "1920x1080".to_string()
}

fn default_msaa() -> u32 {
    1
}

fn default_render_scale() -> u32 {
    100
}

fn default_sharpness() -> f32 {
    0.5
}

fn default_duration_s() -> u32 {
    20
}

fn default_warmup_s() -> u32 {
    3
}

fn default_true() -> bool {
    true
}

impl Default for NativeBenchConfig {
    fn default() -> Self {
        Self {
            scene: BenchScene::FurTorus,
            api: GraphicsApi::Auto,
            resolution: default_resolution(),
            fullscreen: false,
            quality: QualityTier::High,
            msaa: default_msaa(),
            upscaler: UpscalerMode::None,
            render_scale_pct: default_render_scale(),
            sharpness: default_sharpness(),
            vsync: false,
            duration_s: default_duration_s(),
            warmup_s: default_warmup_s(),
            show_overlay: true,
        }
    }
}

impl NativeBenchConfig {
    /// Returns true only when `cfg` explicitly declares a built-in native raster scene
    /// and is not flagged `importOnly`.
    pub fn is_native_preset_json(cfg: &serde_json::Value) -> bool {
        if cfg.get("importOnly").and_then(|v| v.as_bool()) == Some(true) {
            return false;
        }
        matches!(
            cfg.get("scene").and_then(|v| v.as_str()).map(|s| s.trim().to_ascii_lowercase()).as_deref(),
            Some("fur_torus" | "geometry_knot" | "shader_tunnel" | "pbr_grid")
        )
    }

    /// Parses a preset `configJson` payload strictly, rejecting legacy or import-only presets.
    pub fn try_from_preset_json(cfg: &serde_json::Value) -> Result<Self, String> {
        if !Self::is_native_preset_json(cfg) {
            return Err(
                "Preset is not a native raster benchmark (missing supported 'scene' or marked import-only). Legacy GAME-* and PresentMon import presets cannot be executed by the native renderer."
                    .to_string(),
            );
        }
        Ok(Self::from_preset_json(cfg))
    }

    /// Parses a preset `configJson` payload defensively into a normalized `NativeBenchConfig`.
    pub fn from_preset_json(cfg: &serde_json::Value) -> Self {
        let mut out = Self::default();
        if let Some(s) = cfg.get("scene").and_then(|v| v.as_str()) {
            out.scene = BenchScene::from_str_lossy(s);
        }
        if let Some(s) = cfg.get("api").and_then(|v| v.as_str()) {
            out.api = GraphicsApi::from_str_lossy(s);
        }
        if let Some(s) = cfg.get("resolution").and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                out.resolution = s.trim().to_string();
            }
        }
        if let Some(b) = cfg.get("fullscreen").and_then(|v| v.as_bool()) {
            out.fullscreen = b;
        }
        if let Some(s) = cfg
            .get("quality")
            .or_else(|| cfg.get("presetLabel"))
            .and_then(|v| v.as_str())
        {
            out.quality = QualityTier::from_str_lossy(s);
        }
        if let Some(m) = cfg.get("msaa").and_then(|v| v.as_u64()) {
            out.msaa = if m >= 4 { 4 } else { 1 };
        }
        if let Some(s) = cfg
            .get("upscaler")
            .or_else(|| cfg.get("upscalerMode"))
            .and_then(|v| v.as_str())
        {
            out.upscaler = UpscalerMode::from_str_lossy(s);
        }
        if let Some(p) = cfg.get("renderScalePct").and_then(|v| v.as_u64()) {
            out.render_scale_pct = (p as u32).clamp(33, 200);
        }
        if let Some(sh) = cfg.get("sharpness").and_then(|v| v.as_f64()) {
            if sh.is_finite() {
                out.sharpness = (sh as f32).clamp(0.0, 1.0);
            }
        }
        if let Some(b) = cfg.get("vsync").and_then(|v| v.as_bool()) {
            out.vsync = b;
        }
        if let Some(d) = cfg.get("durationS").and_then(|v| v.as_u64()) {
            out.duration_s = (d as u32).clamp(5, 300);
        }
        if let Some(w) = cfg.get("warmupS").and_then(|v| v.as_u64()) {
            out.warmup_s = (w as u32).clamp(0, 30);
        }
        if let Some(b) = cfg.get("showOverlay").and_then(|v| v.as_bool()) {
            out.show_overlay = b;
        }
        out.normalized()
    }

    pub fn normalized(mut self) -> Self {
        self.msaa = if self.msaa >= 4 { 4 } else { 1 };
        self.render_scale_pct = self.render_scale_pct.clamp(33, 200);
        self.sharpness = if self.sharpness.is_finite() {
            self.sharpness.clamp(0.0, 1.0)
        } else {
            0.5
        };
        self.duration_s = self.duration_s.clamp(5, 300);
        self.warmup_s = self.warmup_s.clamp(0, 30);
        let (w, h) = self.parse_output_resolution();
        self.resolution = format!("{w}x{h}");
        self
    }

    /// Parses output resolution (`WxH`), clamped to `[320..=7680] x [240..=4320]`.
    pub fn parse_output_resolution(&self) -> (u32, u32) {
        let cleaned = self.resolution.trim().to_ascii_lowercase();
        if let Some((w_str, h_str)) = cleaned.split_once('x') {
            if let (Ok(w), Ok(h)) = (w_str.trim().parse::<u32>(), h_str.trim().parse::<u32>()) {
                return (w.clamp(320, 7680), h.clamp(240, 4320));
            }
        }
        (1920, 1080)
    }

    /// Computes output resolution proportionally scaled down to fit `max_texture_dim`
    /// while preserving the requested aspect ratio.
    pub fn compute_output_resolution(&self, max_texture_dim: u32) -> (u32, u32) {
        let (raw_w, raw_h) = self.parse_output_resolution();
        let cap = max_texture_dim.max(320);
        let max_axis = raw_w.max(raw_h);
        if max_axis <= cap {
            return (raw_w, raw_h);
        }
        let ratio = cap as f64 / max_axis as f64;
        let round_even = |v: f64, min_v: u32| -> u32 {
            let rounded = ((v / 2.0).round() as u32).saturating_mul(2);
            rounded.clamp(min_v, cap)
        };
        (
            round_even(raw_w as f64 * ratio, 160),
            round_even(raw_h as f64 * ratio, 90),
        )
    }

    /// Computes internal render resolution after applying `render_scale_pct`, rounded to even
    /// dimensions and proportionally capped by `max_texture_dim`.
    pub fn compute_internal_resolution(&self, max_texture_dim: u32) -> (u32, u32) {
        let cap = max_texture_dim.max(320);
        let (out_w, out_h) = self.compute_output_resolution(cap);
        let scale = self.render_scale_pct.clamp(33, 200) as f64 / 100.0;
        if self.upscaler == UpscalerMode::None && self.render_scale_pct == 100 {
            return (out_w, out_h);
        }
        let raw_rw = out_w as f64 * scale;
        let raw_rh = out_h as f64 * scale;
        let max_raw = raw_rw.max(raw_rh);
        let fit = if max_raw > cap as f64 {
            cap as f64 / max_raw
        } else {
            1.0
        };
        let round_even = |v: f64, min_v: u32| -> u32 {
            let rounded = ((v / 2.0).round() as u32).saturating_mul(2);
            rounded.clamp(min_v, cap)
        };
        (
            round_even(raw_rw * fit, 160),
            round_even(raw_rh * fit, 90),
        )
    }

    pub fn upscaler_summary_label(&self) -> String {
        let pct = self.render_scale_pct.clamp(33, 200);
        if self.upscaler == UpscalerMode::None {
            if pct == 100 {
                "Native (100%)".to_string()
            } else if pct > 100 {
                format!("Native + SSAA · {pct}%")
            } else {
                format!("Native Scale · {pct}%")
            }
        } else {
            format!("{} · {pct}%", self.upscaler.display_name())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGpuBackend {
    pub api: String,
    pub display_name: String,
    pub available: bool,
    pub adapter_name: Option<String>,
    pub device_type: Option<String>,
    pub driver: Option<String>,
    pub driver_info: Option<String>,
    pub supports_timestamps: bool,
    pub max_texture_dim: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeBenchProbeReport {
    pub platform: String,
    pub recommended_api: String,
    pub backends: Vec<DetectedGpuBackend>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameSample {
    pub frame_time_ms: f64,
    pub gpu_active_ms: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct CsvMeta {
    pub api_name: String,
    pub scene_key: String,
    pub present_mode: String,
    pub sync_interval: i32,
    pub render_width: u32,
    pub render_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub upscaler_label: String,
}

/// Writes per-frame telemetry to a PresentMon-compatible CSV artifact.
pub fn write_frames_csv(path: &Path, meta: &CsvMeta, samples: &[FrameSample]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating CSV artifact directory: {e}"))?;
    }
    let mut writer = csv::Writer::from_path(path)
        .map_err(|e| format!("Failed opening frame CSV for write: {e}"))?;
    writer
        .write_record([
            "Application",
            "Api",
            "Scene",
            "PresentMode",
            "SyncInterval",
            "MsBetweenPresents",
            "MsGpuActive",
            "RenderWidth",
            "RenderHeight",
            "OutputWidth",
            "OutputHeight",
            "Upscaler",
        ])
        .map_err(|e| format!("Failed writing CSV header: {e}"))?;

    for s in samples {
        let gpu_str = s
            .gpu_active_ms
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| format!("{v:.4}"))
            .unwrap_or_default();
        writer
            .write_record([
                "TachRasterBench".to_string(),
                meta.api_name.clone(),
                meta.scene_key.clone(),
                meta.present_mode.clone(),
                meta.sync_interval.to_string(),
                format!("{:.4}", s.frame_time_ms),
                gpu_str,
                meta.render_width.to_string(),
                meta.render_height.to_string(),
                meta.output_width.to_string(),
                meta.output_height.to_string(),
                meta.upscaler_label.clone(),
            ])
            .map_err(|e| format!("Failed writing CSV row: {e}"))?;
    }

    writer
        .flush()
        .map_err(|e| format!("Failed flushing CSV file: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeBenchResult {
    pub scene: String,
    pub scene_label: String,
    pub api: String,
    pub api_label: String,
    pub adapter_name: String,
    pub driver_info: String,
    pub render_resolution: String,
    pub output_resolution: String,
    pub upscaler_label: String,
    pub quality_label: String,
    pub msaa_samples: u32,
    pub vsync_enabled: bool,
    pub present_mode: String,
    pub supports_gpu_timestamps: bool,
    pub csv_path: String,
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
}

impl NativeBenchResult {
    #[allow(clippy::too_many_arguments)]
    pub fn from_summary(
        cfg: &NativeBenchConfig,
        meta: &CsvMeta,
        adapter_name: &str,
        driver_info: &str,
        supports_gpu_timestamps: bool,
        effective_msaa: u32,
        effective_vsync: bool,
        csv_path: &Path,
        summary: &GamingMetricsSummary,
    ) -> Self {
        Self {
            scene: cfg.scene.as_key().to_string(),
            scene_label: cfg.scene.display_name().to_string(),
            api: wgpu_backend_key_from_name(&meta.api_name).to_string(),
            api_label: meta.api_name.clone(),
            adapter_name: adapter_name.to_string(),
            driver_info: driver_info.to_string(),
            render_resolution: format!("{}x{}", meta.render_width, meta.render_height),
            output_resolution: format!("{}x{}", meta.output_width, meta.output_height),
            upscaler_label: cfg.upscaler_summary_label(),
            quality_label: cfg.quality.display_name().to_string(),
            msaa_samples: effective_msaa,
            vsync_enabled: effective_vsync,
            present_mode: meta.present_mode.clone(),
            supports_gpu_timestamps,
            csv_path: csv_path.to_string_lossy().to_string(),
            duration_s: summary.duration_s,
            frame_count: summary.frame_count,
            avg_fps: summary.avg_fps,
            low_1pct_fps: summary.low_1pct_fps,
            low_01pct_fps: summary.low_01pct_fps,
            p50_ms: summary.p50_ms,
            p95_ms: summary.p95_ms,
            p99_ms: summary.p99_ms,
            p999_ms: summary.p999_ms,
            gpu_busy_pct: summary.gpu_busy_pct,
            stutter_count: summary.stutter_count,
        }
    }
}

fn wgpu_backend_key_from_name(name: &str) -> &'static str {
    GraphicsApi::from_str_lossy(name).as_key()
}

/// NDJSON progress events emitted from the native renderer worker process on stdout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum NativeBenchEvent {
    Started {
        api: String,
        adapter: String,
        render_resolution: String,
        output_resolution: String,
        upscaler: String,
        warmup_s: u32,
        duration_s: u32,
    },
    MeasuringStarted,
    Progress {
        phase: String,
        elapsed_s: f64,
        total_s: f64,
        fps: f64,
        frame_time_ms: f64,
        frames: u64,
    },
    Completed {
        result: NativeBenchResult,
    },
    Aborted {
        reason: String,
    },
    Error {
        message: String,
    },
}

pub fn emit_event(event: &NativeBenchEvent) {
    use std::io::Write;
    if let Ok(line) = serde_json::to_string(event) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
}

/// Runs self-re-exec CLI mode if `--bench-probe` or `--bench-worker` is passed before Tauri starts.
/// Returns `Some(exit_code)` when handled, or `None` to launch the normal Tach GUI shell.
pub fn try_run_cli_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--bench-probe") {
        let report = probe::probe_native_backends();
        return match serde_json::to_string(&report) {
            Ok(json) => {
                println!("{json}");
                Some(0)
            }
            Err(err) => {
                eprintln!("Failed serializing graphics probe report: {err}");
                Some(1)
            }
        };
    }

    if !args.iter().any(|a| a == "--bench-worker") {
        return None;
    }

    let get_arg = |flag: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    };
    let headless = args.iter().any(|a| a == "--headless");
    let max_frames = get_arg("--max-frames").and_then(|s| s.parse::<u64>().ok());

    let (Some(cfg_path), Some(csv_path), Some(out_path)) = (
        get_arg("--config").map(PathBuf::from),
        get_arg("--csv").map(PathBuf::from),
        get_arg("--output").map(PathBuf::from),
    ) else {
        let msg = "Missing required arguments: --config <path> --csv <path> --output <path>".to_string();
        emit_event(&NativeBenchEvent::Error {
            message: msg.clone(),
        });
        eprintln!("{msg}");
        return Some(1);
    };

    let raw_cfg = match std::fs::read_to_string(&cfg_path) {
        Ok(s) => s,
        Err(err) => {
            let msg = format!("Failed reading benchmark config '{}': {err}", cfg_path.display());
            emit_event(&NativeBenchEvent::Error {
                message: msg.clone(),
            });
            eprintln!("{msg}");
            return Some(1);
        }
    };
    let config: NativeBenchConfig = match serde_json::from_str::<NativeBenchConfig>(&raw_cfg) {
        Ok(c) => c.normalized(),
        Err(err) => {
            let msg = format!("Invalid benchmark config JSON: {err}");
            emit_event(&NativeBenchEvent::Error {
                message: msg.clone(),
            });
            eprintln!("{msg}");
            return Some(1);
        }
    };

    let outcome = if headless {
        renderer::run_headless_worker(config, &csv_path, &out_path, max_frames)
    } else {
        window::run_windowed_worker(config, &csv_path, &out_path, max_frames)
    };

    match outcome {
        Ok(result) => {
            emit_event(&NativeBenchEvent::Completed { result });
            Some(0)
        }
        Err(err) if err == "ABORTED" => {
            emit_event(&NativeBenchEvent::Aborted {
                reason: "Benchmark aborted by user or window closed.".to_string(),
            });
            Some(2)
        }
        Err(err) => {
            emit_event(&NativeBenchEvent::Error {
                message: err.clone(),
            });
            eprintln!("{err}");
            Some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gaming::parse_presentmon_csv;

    #[test]
    fn parses_config_and_computes_resolutions() {
        let json = serde_json::json!({
            "scene": "fur_torus",
            "api": "DirectX 12",
            "resolution": "3840x2160",
            "quality": "ultra",
            "msaa": 8,
            "upscaler": "fsr1",
            "renderScalePct": 67,
            "sharpness": 1.5,
            "vsync": false,
            "durationS": 15,
            "warmupS": 2,
            "showOverlay": true
        });
        let cfg = NativeBenchConfig::from_preset_json(&json);
        assert_eq!(cfg.scene, BenchScene::FurTorus);
        assert_eq!(cfg.api, GraphicsApi::Dx12);
        assert_eq!(cfg.quality, QualityTier::Ultra);
        assert_eq!(cfg.msaa, 4);
        assert_eq!(cfg.upscaler, UpscalerMode::Fsr1);
        assert_eq!(cfg.render_scale_pct, 67);
        assert!((cfg.sharpness - 1.0).abs() < 1e-6);
        assert_eq!(cfg.parse_output_resolution(), (3840, 2160));

        let (rw, rh) = cfg.compute_internal_resolution(8192);
        assert_eq!(rw % 2, 0);
        assert_eq!(rh % 2, 0);
        assert!(rw > 2500 && rw < 2620);
        assert!(rh > 1400 && rh < 1480);
        assert!(cfg.upscaler_summary_label().contains("FSR1"));
    }

    #[test]
    fn native_and_ssaa_labels_and_clamping() {
        let mut cfg = NativeBenchConfig {
            resolution: "2560x1440".into(),
            ..Default::default()
        };
        assert_eq!(cfg.upscaler_summary_label(), "Native (100%)");
        assert_eq!(cfg.compute_internal_resolution(4096), (2560, 1440));

        cfg.render_scale_pct = 150;
        assert_eq!(cfg.upscaler_summary_label(), "Native + SSAA · 150%");
        assert_eq!(cfg.compute_internal_resolution(8192), (3840, 2160));
        assert_eq!(cfg.compute_internal_resolution(2048), (2048, 1152));
    }

    #[test]
    fn csv_round_trips_through_presentmon_parser() {
        let dir = std::env::temp_dir().join(format!("tach-csv-test-{}", uuid::Uuid::new_v4()));
        let csv_path = dir.join("frames.csv");
        let meta = CsvMeta {
            api_name: "Vulkan".to_string(),
            scene_key: "fur_torus".to_string(),
            present_mode: "Immediate".to_string(),
            sync_interval: 0,
            render_width: 1706,
            render_height: 960,
            output_width: 2560,
            output_height: 1440,
            upscaler_label: "FSR1 (EASU+RCAS) · 67%".to_string(),
        };
        let samples = vec![
            FrameSample {
                frame_time_ms: 8.2,
                gpu_active_ms: Some(7.5),
            },
            FrameSample {
                frame_time_ms: 8.5,
                gpu_active_ms: Some(7.8),
            },
            FrameSample {
                frame_time_ms: 8.1,
                gpu_active_ms: Some(7.4),
            },
            FrameSample {
                frame_time_ms: 34.0,
                gpu_active_ms: Some(12.2),
            },
        ];
        write_frames_csv(&csv_path, &meta, &samples).expect("write frames csv");
        let content = std::fs::read_to_string(&csv_path).expect("read frames csv");
        let parsed = parse_presentmon_csv(&content, 250.0).expect("presentmon parse");
        assert_eq!(parsed.summary.frame_count, 4);
        assert_eq!(parsed.summary.stutter_count, 1);
        assert_eq!(parsed.sync_interval_seen, Some(0));
        assert!(parsed.present_modes.contains(&"Immediate".to_string()));
        assert!(parsed.summary.gpu_busy_pct > 70.0 && parsed.summary.gpu_busy_pct < 95.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_native_vs_legacy_and_import_only_presets() {
        let native_cfg = serde_json::json!({
            "scene": "fur_torus",
            "api": "vulkan",
            "resolution": "2560x1440"
        });
        assert!(NativeBenchConfig::is_native_preset_json(&native_cfg));
        assert!(NativeBenchConfig::try_from_preset_json(&native_cfg).is_ok());

        let legacy_game = serde_json::json!({
            "gameTitle": "Path of Exile 2",
            "api": "DirectX 12",
            "resolution": "3840x2160"
        });
        assert!(!NativeBenchConfig::is_native_preset_json(&legacy_game));
        assert!(NativeBenchConfig::try_from_preset_json(&legacy_game).is_err());

        let import_only = serde_json::json!({
            "scene": "fur_torus",
            "importOnly": true
        });
        assert!(!NativeBenchConfig::is_native_preset_json(&import_only));
        assert!(NativeBenchConfig::try_from_preset_json(&import_only).is_err());
    }

    #[test]
    fn preserves_aspect_ratio_when_clamped_by_adapter_limit() {
        let cfg_4k = NativeBenchConfig {
            resolution: "3840x2160".to_string(),
            render_scale_pct: 100,
            upscaler: UpscalerMode::None,
            ..Default::default()
        };
        assert_eq!(cfg_4k.compute_output_resolution(2048), (2048, 1152));
        assert_eq!(cfg_4k.compute_internal_resolution(2048), (2048, 1152));

        let cfg_ssaa = NativeBenchConfig {
            resolution: "2560x1440".to_string(),
            render_scale_pct: 150,
            upscaler: UpscalerMode::None,
            ..Default::default()
        };
        assert_eq!(cfg_ssaa.compute_output_resolution(2048), (2048, 1152));
        assert_eq!(cfg_ssaa.compute_internal_resolution(2048), (2048, 1152));
    }
}
