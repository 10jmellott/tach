pub mod catalog;
pub mod comfyui;
pub mod commands;
pub mod db;
pub mod elevation;
pub mod exporter;
pub mod gaming;
pub mod llm;
pub mod models;
pub mod network;
pub mod orchestrator;
pub mod stats;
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
            let default_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(".gpu-bench-data"));

            let open_workspace = |dir: &std::path::Path| {
                Database::open(dir.join("benchmark_studio.db"), dir.join("artifacts"))
            };

            let db = match elevation::resolve_data_dir_override(std::env::args_os()) {
                Some(override_dir) => match open_workspace(&override_dir) {
                    Ok(db) => db,
                    Err(err) => {
                        eprintln!(
                            "Failed to open --data-dir override ({}): {err}; falling back to default workspace.",
                            override_dir.display()
                        );
                        open_workspace(&default_data_dir)
                            .expect("failed to initialize Tach SQLite database")
                    }
                },
                None => open_workspace(&default_data_dir)
                    .expect("failed to initialize Tach SQLite database"),
            };
            let db = Arc::new(db);
            let abort_flag = Arc::new(AtomicBool::new(false));
            let telemetry = Arc::new(TelemetryShared::new());
            let orchestrator = Arc::new(Orchestrator::new(abort_flag.clone()));

            spawn_telemetry_loop(app.handle().clone(), db.clone(), telemetry.clone(), abort_flag);

            app.manage(AppState {
                db,
                telemetry,
                orchestrator,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_elevation_status,
            commands::request_admin_relaunch,
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::get_hardware_catalog,
            commands::list_presets,
            commands::update_preset_config,
            commands::list_runs,
            commands::get_run_detail,
            commands::get_telemetry_snapshot,
            commands::get_orchestrator_state,
            commands::start_run,
            commands::abort_run,
            commands::check_endpoints,
            commands::test_single_endpoint,
            commands::import_presentmon_csv,
            commands::get_comparison_report,
            commands::export_report,
            commands::seed_demo_data,
            commands::get_settings,
            commands::save_settings,
            commands::list_preswap_steps,
            commands::toggle_preswap_step,
            commands::get_db_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tach");
}
