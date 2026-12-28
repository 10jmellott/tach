pub mod catalog;
pub mod comfyui;
pub mod commands;
pub mod db;
pub mod elevation;
pub mod exporter;
pub mod gaming;
pub mod llm;
pub mod models;
pub mod native_bench;
pub mod network;
pub mod orchestrator;
pub mod stats;
pub mod sysdetect;
pub mod telemetry;

use crate::commands::AppState;
use crate::db::Database;
use crate::orchestrator::Orchestrator;
use crate::telemetry::{spawn_telemetry_loop, TelemetryShared};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(".gpu-bench-data"));
            let db_path = data_dir.join("benchmark_studio.db");
            let artifacts_dir = data_dir.join("artifacts");

            let relaunch_target = elevation::RelaunchSignalTarget::from_args(std::env::args_os());
            let db = match Database::open(db_path, artifacts_dir) {
                Ok(db) => {
                    if let Some(target) = relaunch_target.as_ref() {
                        elevation::notify_parent_ready(target);
                    }
                    Arc::new(db)
                }
                Err(err) => {
                    if let Some(target) = relaunch_target.as_ref() {
                        elevation::notify_parent_failed(target, &err);
                    }
                    panic!("failed to initialize Tach SQLite database: {err}");
                }
            };
            let abort_flag = Arc::new(AtomicBool::new(false));
            let telemetry = Arc::new(TelemetryShared::new());
            let orchestrator = Arc::new(Orchestrator::new(abort_flag.clone()));

            spawn_telemetry_loop(app.handle().clone(), db.clone(), telemetry.clone(), abort_flag);

            app.manage(AppState {
                db,
                telemetry,
                orchestrator,
                graphics_probe: std::sync::Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_elevation_status,
            commands::request_admin_relaunch,
            commands::detect_system_info,
            commands::detect_displays,
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::get_hardware_catalog,
            commands::list_presets,
            commands::create_preset,
            commands::update_preset_config,
            commands::rename_preset,
            commands::set_preset_archived,
            commands::delete_preset,
            commands::list_runs,
            commands::get_run_detail,
            commands::delete_run,
            commands::read_artifact_preview,
            commands::get_telemetry_snapshot,
            commands::get_orchestrator_state,
            commands::start_run,
            commands::abort_run,
            commands::check_endpoints,
            commands::detect_local_endpoints,
            commands::test_single_endpoint,
            commands::pull_ollama_model,
            commands::validate_comfyui_workflows_cmd,
            commands::upload_comfyui_image_cmd,
            commands::import_presentmon_csv,
            commands::probe_native_graphics_backends,
            commands::get_comparison_report,
            commands::export_report,
            commands::seed_demo_data,
            commands::get_settings,
            commands::save_settings,
            commands::list_preswap_steps,
            commands::toggle_preswap_step,
            commands::get_db_diagnostics,
            commands::open_external_url,
            commands::download_latest_tool,
            commands::get_tool_paths,
            commands::launch_lhm,
            commands::poll_telemetry_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tach");
}
