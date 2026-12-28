use crate::db::Database;
use crate::models::{BenchmarkRun, GamingCapture, RunStatus};
use crate::stats::{compute_gaming_summary, GamingMetricsSummary};
use chrono::Utc;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ParsedPresentMon {
    pub summary: GamingMetricsSummary,
    pub present_modes: Vec<String>,
    pub sync_interval_seen: Option<i32>,
}

/// Parses PresentMon CSV exports supporting canonical headers (`MsBetweenPresents`,
/// `MsBetweenDisplayChange`, `MsGpuActive`, `MsUntilRenderComplete`, `PresentMode`, `SyncInterval`).
pub fn parse_presentmon_csv(csv_content: &str, avg_power_w: f64) -> Result<ParsedPresentMon, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(csv_content.as_bytes());

    let headers = reader
        .headers()
        .map_err(|e| format!("Failed to read CSV headers: {e}"))?
        .clone();

    let find_col = |names: &[&str]| -> Option<usize> {
        headers.iter().position(|h| {
            let clean = h.trim().to_ascii_lowercase();
            names.iter().any(|n| clean == n.to_ascii_lowercase())
        })
    };

    let idx_presents = find_col(&["MsBetweenPresents", "FrameTime", "frame_time_ms"])
        .ok_or_else(|| "CSV is missing required column 'MsBetweenPresents' (or 'FrameTime').".to_string())?;
    let idx_gpu_active = find_col(&["MsGpuActive", "GpuBusy", "GPU Busy", "ms_gpu_active"]);
    let idx_present_mode = find_col(&["PresentMode", "present_mode"]);
    let idx_sync = find_col(&["SyncInterval", "sync_interval"]);

    let mut frame_times = Vec::new();
    let mut gpu_active = Vec::new();
    let mut present_modes = Vec::new();
    let mut sync_interval_seen = None;

    for record in reader.records() {
        let rec = record.map_err(|e| format!("Malformed CSV row: {e}"))?;
        if let Some(raw_ft) = rec.get(idx_presents) {
            if let Ok(ft) = raw_ft.parse::<f64>() {
                if ft.is_finite() && ft > 0.0 {
                    frame_times.push(ft);
                    if let Some(i_act) = idx_gpu_active {
                        if let Some(v) = rec.get(i_act).and_then(|s| s.parse::<f64>().ok()) {
                            gpu_active.push(v);
                        } else {
                            gpu_active.push(ft * 0.92);
                        }
                    }
                }
            }
        }
        if let Some(i_mode) = idx_present_mode {
            if let Some(mode) = rec.get(i_mode) {
                let m = mode.trim();
                if !m.is_empty() && !present_modes.iter().any(|x| x == m) {
                    present_modes.push(m.to_string());
                }
            }
        }
        if sync_interval_seen.is_none() {
            if let Some(i_sync) = idx_sync {
                sync_interval_seen = rec.get(i_sync).and_then(|s| s.parse::<i32>().ok());
            }
        }
    }

    if frame_times.is_empty() {
        return Err("No valid positive frame-time rows found in PresentMon CSV.".to_string());
    }

    let summary = compute_gaming_summary(&frame_times, &gpu_active, avg_power_w);
    Ok(ParsedPresentMon {
        summary,
        present_modes,
        sync_interval_seen,
    })
}

pub struct ImportGamingRequest {
    pub profile_id: String,
    pub preset_id: String,
    pub game_title: String,
    pub api: String,
    pub resolution: String,
    pub preset_label: String,
    pub upscaler_mode: String,
    pub rt_enabled: bool,
    pub avg_power_w: f64,
    pub csv_content: String,
}

/// Persists raw PresentMon CSV artifact and records the derived capture in SQLite.
pub fn import_gaming_capture(
    db: &Database,
    artifacts_dir: &Path,
    req: ImportGamingRequest,
) -> Result<GamingCapture, String> {
    let preset = db.get_preset(&req.preset_id)?;
    if let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&preset.config_json) {
        if crate::native_bench::NativeBenchConfig::is_native_preset_json(&cfg) {
            return Err(
                "Cannot import an external PresentMon CSV into a native raster benchmark preset; select or create an import-only preset instead."
                    .to_string(),
            );
        }
    }
    let parsed = parse_presentmon_csv(&req.csv_content, req.avg_power_w)?;
    let run_id = Uuid::new_v4().to_string();
    let run_dir = artifacts_dir.join(&run_id);
    std::fs::create_dir_all(&run_dir)
        .map_err(|e| format!("Failed to create artifact directory: {e}"))?;
    let csv_path = run_dir.join("presentmon_capture.csv");
    std::fs::write(&csv_path, req.csv_content.as_bytes())
        .map_err(|e| format!("Failed to persist raw CSV artifact: {e}"))?;

    let now = Utc::now().to_rfc3339();
    let run = BenchmarkRun {
        id: run_id.clone(),
        profile_id: req.profile_id,
        preset_id: req.preset_id,
        status: RunStatus::Completed,
        is_warmup: false,
        iteration_index: 1,
        started_at_utc: now.clone(),
        ended_at_utc: Some(now),
        idle_power_w: None,
        idle_temp_c: None,
        error_message: None,
    };
    db.insert_run(&run)?;

    let capture = GamingCapture {
        id: 0,
        run_id,
        game_title: req.game_title,
        api: req.api,
        resolution: req.resolution,
        preset_label: req.preset_label,
        upscaler_mode: req.upscaler_mode,
        rt_enabled: req.rt_enabled,
        capture_mode: "imported".to_string(),
        duration_s: parsed.summary.duration_s,
        frame_count: parsed.summary.frame_count,
        avg_fps: parsed.summary.avg_fps,
        low_1pct_fps: parsed.summary.low_1pct_fps,
        low_01pct_fps: parsed.summary.low_01pct_fps,
        p50_ms: parsed.summary.p50_ms,
        p95_ms: parsed.summary.p95_ms,
        p99_ms: parsed.summary.p99_ms,
        p999_ms: parsed.summary.p999_ms,
        gpu_busy_pct: parsed.summary.gpu_busy_pct,
        stutter_count: parsed.summary.stutter_count,
        avg_power_w: parsed.summary.avg_power_w,
        fps_per_watt: parsed.summary.fps_per_watt,
        raw_csv_path: csv_path.to_string_lossy().to_string(),
        scene_id: None,
        adapter_name: None,
        render_resolution: None,
        msaa_samples: None,
        vsync_enabled: None,
    };
    db.insert_gaming_capture(&capture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_presentmon_csv_correctly() {
        let sample = "\
Application,PresentMode,SyncInterval,MsBetweenPresents,MsBetweenDisplayChange,MsGpuActive,MsUntilRenderComplete
PathOfExile2.exe,Hardware Composed: Independent Flip,0,8.33,8.33,7.90,8.10
PathOfExile2.exe,Hardware Composed: Independent Flip,0,8.40,8.33,8.00,8.20
PathOfExile2.exe,Hardware Composed: Independent Flip,0,8.20,8.33,7.80,8.05
PathOfExile2.exe,Hardware Composed: Independent Flip,0,35.50,33.33,12.10,14.00
";
        let parsed = parse_presentmon_csv(sample, 280.0).expect("valid presentmon csv");
        assert_eq!(parsed.summary.frame_count, 4);
        assert_eq!(parsed.summary.stutter_count, 1);
        assert_eq!(parsed.sync_interval_seen, Some(0));
        assert!(parsed.present_modes.contains(&"Hardware Composed: Independent Flip".to_string()));
        assert!(parsed.summary.gpu_busy_pct > 70.0 && parsed.summary.gpu_busy_pct < 95.0);
        assert!(parsed.summary.fps_per_watt > 0.1);
    }

    #[test]
    fn rejects_presentmon_import_into_native_preset_and_allows_import_only() {
        let db = Database::open_in_memory().unwrap();
        let profile = db
            .create_profile(crate::models::CreateProfileInput {
                label: "Import Test Rig".into(),
                gpu_vendor: "AMD".into(),
                gpu_name: "RX 6950 XT".into(),
                vram_mb: 16384,
                driver_version: "25.1".into(),
                vbios: None,
                cpu_name: "Ryzen 7 9800X3D".into(),
                ram_gb: 32,
                rebar_enabled: true,
                hags_enabled: true,
                monitor_config_json: "{}".into(),
                ambient_temp_c: Some(22.0),
                notes: None,
                gpu_catalog_id: None,
                gpu_architecture: None,
                gpu_memory_type: None,
                gpu_memory_bus_bit: None,
                gpu_memory_bandwidth_gbps: None,
                gpu_pcie_interface: None,
                gpu_tdp_w: None,
                gpu_fp8_native: false,
                cpu_catalog_id: None,
                cpu_vendor: None,
                cpu_architecture: None,
                cpu_socket: None,
                cpu_cores: None,
                cpu_threads: None,
                chipset_id: None,
                chipset_name: None,
                motherboard_model: None,
                bios_version: None,
                ram_catalog_id: None,
                ram_type: None,
                ram_speed_mts: None,
                ram_timings: None,
                ram_channels: None,
                ram_ecc: false,
                storage_spec: None,
                psu_spec: None,
                os_version: None,
                power_plan: None,
                chassis_cooling: None,
            })
            .unwrap();
        let dir = std::env::temp_dir().join(format!("tach-import-test-{}", Uuid::new_v4()));
        let make_req = |preset_id: &str| ImportGamingRequest {
            profile_id: profile.id.clone(),
            preset_id: preset_id.into(),
            game_title: "External Game".into(),
            api: "DirectX 12".into(),
            resolution: "2560x1440".into(),
            preset_label: "High".into(),
            upscaler_mode: "Native (100%)".into(),
            rt_enabled: false,
            avg_power_w: 250.0,
            csv_content: "MsBetweenPresents\n12.5\n12.8\n12.2\n".into(),
        };

        let err = import_gaming_capture(&db, &dir, make_req("RASTER-FUR-1440P-VK")).unwrap_err();
        assert!(err.contains("import-only"));

        let ok = import_gaming_capture(&db, &dir, make_req("IMPORT-GAME-CSV")).unwrap();
        assert_eq!(ok.capture_mode, "imported");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
