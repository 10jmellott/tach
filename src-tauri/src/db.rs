use crate::catalog::load_embedded_catalog;
use crate::models::{
    AppSettings, BenchmarkRun, CatalogChipset, CatalogCounts, CatalogCpu, CatalogGpu,
    CatalogMemoryKit, CatalogPlatformOption, CatalogPlatformOptions, ComfyUiSample,
    ComparisonReport, CreateProfileInput, DbDiagnostics, GamingCapture, HardwareCatalog,
    HardwareProfile, LlmSample, ModuleType, PresetComparisonRow, PreswapStep, RunDetail,
    RunListItem, RunStatus, SuitePreset, TelemetrySample,
};
use crate::stats::{compute_ab_delta, compute_stats};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

pub struct Database {
    conn: Mutex<Connection>,
    pub db_path: PathBuf,
    pub artifacts_dir: PathBuf,
}

impl Database {
    pub fn open(db_path: PathBuf, artifacts_dir: PathBuf) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create database directory: {e}"))?;
        }
        std::fs::create_dir_all(&artifacts_dir)
            .map_err(|e| format!("Failed to create artifacts directory: {e}"))?;

        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Failed to open SQLite database: {e}"))?;

        Self::configure_and_init(&conn)?;
        let db = Self {
            conn: Mutex::new(conn),
            db_path,
            artifacts_dir,
        };
        db.seed_defaults()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite: {e}"))?;
        Self::configure_and_init(&conn)?;
        let db = Self {
            conn: Mutex::new(conn),
            db_path: PathBuf::from(":memory:"),
            artifacts_dir: PathBuf::from("/tmp/gpu-bench-studio-test-artifacts"),
        };
        db.seed_defaults()?;
        Ok(db)
    }

    fn configure_and_init(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;",
        )
        .map_err(|e| format!("Failed to apply SQLite pragmas: {e}"))?;

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS hardware_profiles (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                gpu_vendor TEXT NOT NULL,
                gpu_name TEXT NOT NULL,
                vram_mb INTEGER NOT NULL,
                driver_version TEXT NOT NULL,
                vbios TEXT,
                cpu_name TEXT NOT NULL,
                ram_gb INTEGER NOT NULL,
                rebar_enabled INTEGER NOT NULL,
                hags_enabled INTEGER NOT NULL,
                monitor_config_json TEXT NOT NULL,
                ambient_temp_c REAL,
                notes TEXT,
                created_at TEXT NOT NULL,
                gpu_catalog_id TEXT,
                gpu_architecture TEXT,
                gpu_memory_type TEXT,
                gpu_memory_bus_bit INTEGER,
                gpu_memory_bandwidth_gbps REAL,
                gpu_pcie_interface TEXT,
                gpu_tdp_w INTEGER,
                gpu_fp8_native INTEGER DEFAULT 0 NOT NULL,
                cpu_catalog_id TEXT,
                cpu_vendor TEXT,
                cpu_architecture TEXT,
                cpu_socket TEXT,
                cpu_cores INTEGER,
                cpu_threads INTEGER,
                chipset_id TEXT,
                chipset_name TEXT,
                motherboard_model TEXT,
                bios_version TEXT,
                ram_catalog_id TEXT,
                ram_type TEXT,
                ram_speed_mts INTEGER,
                ram_timings TEXT,
                ram_channels TEXT,
                ram_ecc INTEGER DEFAULT 0 NOT NULL,
                storage_spec TEXT,
                psu_spec TEXT,
                os_version TEXT,
                power_plan TEXT,
                chassis_cooling TEXT
            );

            CREATE TABLE IF NOT EXISTS catalog_gpus (
                id TEXT PRIMARY KEY,
                vendor TEXT NOT NULL,
                family TEXT NOT NULL,
                model_name TEXT NOT NULL,
                architecture TEXT NOT NULL,
                vram_mb INTEGER NOT NULL,
                memory_type TEXT NOT NULL,
                memory_bus_bit INTEGER NOT NULL,
                memory_bandwidth_gbps REAL NOT NULL,
                pcie_interface TEXT NOT NULL,
                tdp_w INTEGER NOT NULL,
                fp8_native INTEGER NOT NULL,
                preferred_backend TEXT NOT NULL,
                release_year INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalog_cpus (
                id TEXT PRIMARY KEY,
                vendor TEXT NOT NULL,
                family TEXT NOT NULL,
                model_name TEXT NOT NULL,
                architecture TEXT NOT NULL,
                socket TEXT NOT NULL,
                cores INTEGER NOT NULL,
                threads INTEGER NOT NULL,
                base_clock_ghz REAL NOT NULL,
                boost_clock_ghz REAL NOT NULL,
                l3_cache_mb INTEGER NOT NULL,
                tdp_w INTEGER NOT NULL,
                supported_memory TEXT NOT NULL,
                pcie_version TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalog_chipsets (
                id TEXT PRIMARY KEY,
                vendor TEXT NOT NULL,
                name TEXT NOT NULL,
                socket TEXT NOT NULL,
                pcie_gpu_gen TEXT NOT NULL,
                pcie_nvme_gen TEXT NOT NULL,
                memory_types_json TEXT NOT NULL,
                max_memory_channels INTEGER NOT NULL,
                supports_rebar INTEGER NOT NULL,
                notes TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalog_memory (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                mem_type TEXT NOT NULL,
                speed_mts INTEGER NOT NULL,
                cas_latency INTEGER NOT NULL,
                timings TEXT NOT NULL,
                bandwidth_gbps_dual REAL NOT NULL,
                form_factor TEXT NOT NULL,
                ecc INTEGER NOT NULL,
                profile_standard TEXT NOT NULL,
                capacities_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS catalog_platform_options (
                category TEXT NOT NULL,
                id TEXT NOT NULL,
                label TEXT NOT NULL,
                spec TEXT NOT NULL,
                PRIMARY KEY (category, id)
            );

            CREATE TABLE IF NOT EXISTS suite_presets (
                id TEXT PRIMARY KEY,
                module_type TEXT CHECK(module_type IN ('llm', 'comfyui', 'gaming')) NOT NULL,
                preset_name TEXT NOT NULL,
                config_json TEXT NOT NULL,
                is_locked INTEGER DEFAULT 0 NOT NULL,
                is_archived INTEGER DEFAULT 0 NOT NULL,
                schema_version INTEGER DEFAULT 1 NOT NULL
            );

            CREATE TABLE IF NOT EXISTS benchmark_runs (
                id TEXT PRIMARY KEY,
                profile_id TEXT NOT NULL REFERENCES hardware_profiles(id),
                preset_id TEXT NOT NULL REFERENCES suite_presets(id),
                status TEXT CHECK(status IN ('pending', 'running', 'completed', 'failed', 'aborted')) NOT NULL,
                is_warmup INTEGER DEFAULT 0 NOT NULL,
                iteration_index INTEGER NOT NULL,
                started_at_utc TEXT NOT NULL,
                ended_at_utc TEXT,
                idle_power_w REAL,
                idle_temp_c REAL,
                error_message TEXT
            );

            CREATE TABLE IF NOT EXISTS llm_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL REFERENCES benchmark_runs(id),
                endpoint_type TEXT NOT NULL,
                model_name TEXT NOT NULL,
                quant_label TEXT NOT NULL,
                backend_tag TEXT NOT NULL,
                prompt_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                ttft_ms REAL NOT NULL,
                tpot_mean_ms REAL NOT NULL,
                tpot_p95_ms REAL NOT NULL,
                prefill_tps REAL NOT NULL,
                decode_tps REAL NOT NULL,
                cold_load_ms REAL,
                total_ms REAL NOT NULL,
                peak_vram_mb REAL NOT NULL,
                ram_spillover_flag INTEGER DEFAULT 0 NOT NULL,
                output_sha256 TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS comfyui_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL REFERENCES benchmark_runs(id),
                endpoint_url TEXT NOT NULL,
                prompt_id TEXT NOT NULL,
                workflow_hash TEXT NOT NULL,
                resolution TEXT NOT NULL,
                batch_size INTEGER NOT NULL,
                steps INTEGER NOT NULL,
                cfg REAL NOT NULL,
                sampler TEXT NOT NULL,
                seed INTEGER NOT NULL,
                wall_time_s REAL NOT NULL,
                sampling_time_s REAL NOT NULL,
                avg_s_per_it REAL NOT NULL,
                cold_load_s REAL,
                peak_vram_mb REAL NOT NULL,
                energy_wh REAL NOT NULL,
                ssim_score REAL,
                artifact_path TEXT
            );

            CREATE TABLE IF NOT EXISTS gaming_captures (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL REFERENCES benchmark_runs(id),
                game_title TEXT NOT NULL,
                api TEXT NOT NULL,
                resolution TEXT NOT NULL,
                preset_label TEXT NOT NULL,
                upscaler_mode TEXT NOT NULL,
                rt_enabled INTEGER NOT NULL,
                capture_mode TEXT CHECK(capture_mode IN ('automated', 'hotkey', 'imported')) NOT NULL,
                duration_s REAL NOT NULL,
                frame_count INTEGER NOT NULL,
                avg_fps REAL NOT NULL,
                low_1pct_fps REAL NOT NULL,
                low_01pct_fps REAL NOT NULL,
                p50_ms REAL NOT NULL,
                p95_ms REAL NOT NULL,
                p99_ms REAL NOT NULL,
                p999_ms REAL NOT NULL,
                gpu_busy_pct REAL NOT NULL,
                stutter_count INTEGER NOT NULL,
                avg_power_w REAL NOT NULL,
                fps_per_watt REAL NOT NULL,
                raw_csv_path TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS telemetry_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL REFERENCES benchmark_runs(id),
                elapsed_ms INTEGER NOT NULL,
                gpu_temp_c REAL NOT NULL,
                hotspot_temp_c REAL NOT NULL,
                mem_temp_c REAL,
                power_w REAL NOT NULL,
                core_clock_mhz REAL NOT NULL,
                mem_clock_mhz REAL NOT NULL,
                fan_rpm INTEGER,
                fan_pct REAL,
                gpu_util_pct REAL NOT NULL,
                vram_used_mb REAL NOT NULL,
                cpu_temp_c REAL,
                cpu_power_w REAL,
                cpu_util_pct REAL,
                ram_used_gb REAL,
                throttle_flags INTEGER DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS preswap_checklist (
                id INTEGER PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                completed INTEGER DEFAULT 0 NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_runs_profile_preset
                ON benchmark_runs(profile_id, preset_id);
            CREATE INDEX IF NOT EXISTS idx_telemetry_run_elapsed
                ON telemetry_samples(run_id, elapsed_ms);
            ",
        )
        .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        Self::migrate_hardware_profiles(conn)?;
        Self::migrate_suite_presets(conn)?;
        Self::migrate_gaming_captures(conn)
    }

    /// Idempotently adds is_archived column to pre-existing suite_presets tables.
    fn migrate_suite_presets(conn: &Connection) -> Result<(), String> {
        let mut stmt = conn
            .prepare("PRAGMA table_info(suite_presets)")
            .map_err(|e| e.to_string())?;
        let existing: std::collections::HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);

        if !existing.contains("is_archived") {
            conn.execute(
                "ALTER TABLE suite_presets ADD COLUMN is_archived INTEGER DEFAULT 0 NOT NULL",
                [],
            )
            .map_err(|e| format!("Failed migrating suite_presets.is_archived: {e}"))?;
        }
        Ok(())
    }

    /// Idempotently adds native raster metadata columns to pre-existing gaming_captures tables.
    fn migrate_gaming_captures(conn: &Connection) -> Result<(), String> {
        let mut stmt = conn
            .prepare("PRAGMA table_info(gaming_captures)")
            .map_err(|e| e.to_string())?;
        let existing: std::collections::HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);

        let columns = [
            ("scene_id", "TEXT"),
            ("adapter_name", "TEXT"),
            ("render_resolution", "TEXT"),
            ("msaa_samples", "INTEGER"),
            ("vsync_enabled", "INTEGER"),
        ];
        for (col, col_type) in columns {
            if !existing.contains(col) {
                conn.execute(
                    &format!("ALTER TABLE gaming_captures ADD COLUMN {col} {col_type}"),
                    [],
                )
                .map_err(|e| format!("Failed migrating gaming_captures.{col}: {e}"))?;
            }
        }
        Ok(())
    }

    /// Idempotently adds comprehensive hardware columns to pre-existing 15-column SQLite DBs.
    fn migrate_hardware_profiles(conn: &Connection) -> Result<(), String> {
        let mut stmt = conn
            .prepare("PRAGMA table_info(hardware_profiles)")
            .map_err(|e| e.to_string())?;
        let existing: std::collections::HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);

        let columns = [
            ("gpu_catalog_id", "TEXT"),
            ("gpu_architecture", "TEXT"),
            ("gpu_memory_type", "TEXT"),
            ("gpu_memory_bus_bit", "INTEGER"),
            ("gpu_memory_bandwidth_gbps", "REAL"),
            ("gpu_pcie_interface", "TEXT"),
            ("gpu_tdp_w", "INTEGER"),
            ("gpu_fp8_native", "INTEGER DEFAULT 0 NOT NULL"),
            ("cpu_catalog_id", "TEXT"),
            ("cpu_vendor", "TEXT"),
            ("cpu_architecture", "TEXT"),
            ("cpu_socket", "TEXT"),
            ("cpu_cores", "INTEGER"),
            ("cpu_threads", "INTEGER"),
            ("chipset_id", "TEXT"),
            ("chipset_name", "TEXT"),
            ("motherboard_model", "TEXT"),
            ("bios_version", "TEXT"),
            ("ram_catalog_id", "TEXT"),
            ("ram_type", "TEXT"),
            ("ram_speed_mts", "INTEGER"),
            ("ram_timings", "TEXT"),
            ("ram_channels", "TEXT"),
            ("ram_ecc", "INTEGER DEFAULT 0 NOT NULL"),
            ("storage_spec", "TEXT"),
            ("psu_spec", "TEXT"),
            ("os_version", "TEXT"),
            ("power_plan", "TEXT"),
            ("chassis_cooling", "TEXT"),
        ];

        for (col, col_type) in columns {
            if !existing.contains(col) {
                conn.execute(
                    &format!("ALTER TABLE hardware_profiles ADD COLUMN {col} {col_type}"),
                    [],
                )
                .map_err(|e| format!("Failed migrating column {col}: {e}"))?;
            }
        }
        Ok(())
    }

    fn seed_catalog(conn: &Connection) -> Result<(), String> {
        let cat = load_embedded_catalog()?;
        for g in &cat.gpus {
            conn.execute(
                "INSERT OR REPLACE INTO catalog_gpus (id, vendor, family, model_name, architecture, vram_mb, memory_type, memory_bus_bit, memory_bandwidth_gbps, pcie_interface, tdp_w, fp8_native, preferred_backend, release_year)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    g.id, g.vendor, g.family, g.model_name, g.architecture, g.vram_mb,
                    g.memory_type, g.memory_bus_bit, g.memory_bandwidth_gbps, g.pcie_interface,
                    g.tdp_w, if g.fp8_native { 1 } else { 0 }, g.preferred_backend, g.release_year
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        for c in &cat.cpus {
            conn.execute(
                "INSERT OR REPLACE INTO catalog_cpus (id, vendor, family, model_name, architecture, socket, cores, threads, base_clock_ghz, boost_clock_ghz, l3_cache_mb, tdp_w, supported_memory, pcie_version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    c.id, c.vendor, c.family, c.model_name, c.architecture, c.socket,
                    c.cores, c.threads, c.base_clock_ghz, c.boost_clock_ghz, c.l3_cache_mb,
                    c.tdp_w, c.supported_memory, c.pcie_version
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        for ch in &cat.chipsets {
            let mem_json = serde_json::to_string(&ch.memory_types).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT OR REPLACE INTO catalog_chipsets (id, vendor, name, socket, pcie_gpu_gen, pcie_nvme_gen, memory_types_json, max_memory_channels, supports_rebar, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    ch.id, ch.vendor, ch.name, ch.socket, ch.pcie_gpu_gen, ch.pcie_nvme_gen,
                    mem_json, ch.max_memory_channels, if ch.supports_rebar { 1 } else { 0 }, ch.notes
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        for m in &cat.memory_kits {
            let cap_json = serde_json::to_string(&m.capacities_gb).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT OR REPLACE INTO catalog_memory (id, label, mem_type, speed_mts, cas_latency, timings, bandwidth_gbps_dual, form_factor, ecc, profile_standard, capacities_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    m.id, m.label, m.mem_type, m.speed_mts, m.cas_latency, m.timings,
                    m.bandwidth_gbps_dual, m.form_factor, if m.ecc { 1 } else { 0 },
                    m.profile_standard, cap_json
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        let insert_opts = |category: &str, items: &[CatalogPlatformOption]| -> Result<(), String> {
            for item in items {
                conn.execute(
                    "INSERT OR REPLACE INTO catalog_platform_options (category, id, label, spec) VALUES (?1, ?2, ?3, ?4)",
                    params![category, item.id, item.label, item.spec],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        };
        insert_opts("storage", &cat.platform_options.storage)?;
        insert_opts("psus", &cat.platform_options.psus)?;
        insert_opts("displays", &cat.platform_options.displays)?;
        insert_opts("os_configs", &cat.platform_options.os_configs)?;
        insert_opts("cooling_options", &cat.platform_options.cooling_options)?;
        Ok(())
    }

    fn built_in_native_gaming_presets() -> Vec<(&'static str, &'static str, serde_json::Value)> {
        vec![
            (
                "RASTER-FUR-1440P-VK",
                "Fur Torus — 1440p Native (Vulkan)",
                json!({
                    "scene": "fur_torus",
                    "api": "vulkan",
                    "resolution": "2560x1440",
                    "fullscreen": false,
                    "quality": "high",
                    "msaa": 4,
                    "upscaler": "none",
                    "renderScalePct": 100,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
            (
                "RASTER-FUR-4K-DX12",
                "Fur Torus — 4K Native (DirectX 12)",
                json!({
                    "scene": "fur_torus",
                    "api": "dx12",
                    "resolution": "3840x2160",
                    "fullscreen": false,
                    "quality": "ultra",
                    "msaa": 1,
                    "upscaler": "none",
                    "renderScalePct": 100,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
            (
                "RASTER-FUR-4K-FSR-VK",
                "Fur Torus — 4K FSR1 Quality (Vulkan)",
                json!({
                    "scene": "fur_torus",
                    "api": "vulkan",
                    "resolution": "3840x2160",
                    "fullscreen": false,
                    "quality": "ultra",
                    "msaa": 1,
                    "upscaler": "fsr1",
                    "renderScalePct": 67,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
            (
                "RASTER-KNOT-1440P-GL",
                "Tessellated Knot — 1440p Native (OpenGL)",
                json!({
                    "scene": "geometry_knot",
                    "api": "opengl",
                    "resolution": "2560x1440",
                    "fullscreen": false,
                    "quality": "high",
                    "msaa": 4,
                    "upscaler": "none",
                    "renderScalePct": 100,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
            (
                "RASTER-VOLUMETRIC-4K-FSR",
                "Volumetric Core — 4K FSR1 Perf (Auto)",
                json!({
                    "scene": "shader_tunnel",
                    "api": "auto",
                    "resolution": "3840x2160",
                    "fullscreen": false,
                    "quality": "high",
                    "msaa": 1,
                    "upscaler": "fsr1",
                    "renderScalePct": 50,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
            (
                "RASTER-PBR-1080P-AUTO",
                "PBR Monolith Array — 1080p Native (Auto)",
                json!({
                    "scene": "pbr_grid",
                    "api": "auto",
                    "resolution": "1920x1080",
                    "fullscreen": false,
                    "quality": "high",
                    "msaa": 4,
                    "upscaler": "none",
                    "renderScalePct": 100,
                    "sharpness": 0.5,
                    "vsync": false,
                    "durationS": 20,
                    "warmupS": 3,
                    "showOverlay": true
                }),
            ),
        ]
    }

    fn seed_defaults(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;

        Self::seed_catalog(&conn)?;

        // Clean up any legacy seeded placeholder profiles that have no recorded runs.
        conn.execute(
            "DELETE FROM hardware_profiles
             WHERE id IN ('card-a-rx6950xt', 'card-b-rtx4080s')
               AND NOT EXISTS (SELECT 1 FROM benchmark_runs WHERE profile_id = hardware_profiles.id)",
            [],
        )
        .map_err(|e| e.to_string())?;

        // Reconcile stale preset locks if all completed baseline runs were previously deleted.
        conn.execute(
            "UPDATE suite_presets
             SET is_locked = 0
             WHERE is_locked = 1
               AND NOT EXISTS (
                 SELECT 1 FROM benchmark_runs
                 WHERE preset_id = suite_presets.id
                   AND status = 'completed'
                   AND is_warmup = 0
               )",
            [],
        )
        .map_err(|e| e.to_string())?;

        // Clean up unreferenced legacy placeholder game presets.
        conn.execute(
            "DELETE FROM suite_presets
             WHERE id IN ('GAME-POE2-4K', 'GAME-CP2077-4K', 'GAME-BMW-1440P', 'GAME-CS2-1440P')
               AND NOT EXISTS (SELECT 1 FROM benchmark_runs WHERE preset_id = suite_presets.id)",
            [],
        )
        .map_err(|e| e.to_string())?;

        // Seed built-in native Rust rasterization presets once (tracked in app_settings).
        let native_seeded: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_settings WHERE key = 'native_gaming_presets_v1'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        if native_seeded == 0 {
            for (id, name, cfg) in Self::built_in_native_gaming_presets() {
                conn.execute(
                    "INSERT OR IGNORE INTO suite_presets (id, module_type, preset_name, config_json, is_locked, is_archived, schema_version) VALUES (?1, 'gaming', ?2, ?3, 0, 0, 1)",
                    params![id, name, cfg.to_string()],
                )
                .map_err(|e| e.to_string())?;
            }
            conn.execute(
                "INSERT INTO app_settings (key, value_json) VALUES ('native_gaming_presets_v1', 'true')",
                [],
            )
            .map_err(|e| e.to_string())?;
        }

        // Always ensure the import-only PresentMon CSV target preset exists.
        conn.execute(
            "INSERT OR IGNORE INTO suite_presets (id, module_type, preset_name, config_json, is_locked, is_archived, schema_version)
             VALUES ('IMPORT-GAME-CSV', 'gaming', 'External Game Capture (PresentMon CSV)', ?1, 0, 0, 1)",
            params![json!({"importOnly": true, "captureMode": "imported"}).to_string()],
        )
        .map_err(|e| e.to_string())?;

        let settings_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_settings WHERE key = 'default'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if settings_exists == 0 {
            let defaults = serde_json::to_string(&AppSettings::default()).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO app_settings (key, value_json) VALUES ('default', ?1)",
                params![defaults],
            )
            .map_err(|e| e.to_string())?;
        }

        let checklist_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM preswap_checklist", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if checklist_count == 0 {
            let steps = vec![
                (1, "Execute Baseline Runs", "Run the suite on the current GPU ensuring CV ≤ 3.0% across measured iterations."),
                (2, "Export and Back Up Data", "Export results (CSV, Markdown, JSON) and back up benchmark_studio.db to secondary storage."),
                (3, "Power Delivery Inspection", "Confirm dedicated 8-pin PCIe leads or ATX 3.0/3.1 native 12V-2x6 / 12VHPWR cabling."),
                (4, "Clean Driver Uninstallation", "Boot safe mode and run DDU (or uninstall existing driver stack cleanly) before powering down."),
                (5, "Physical Hardware Swap", "Seat the replacement GPU firmly in the primary PCIe x16 slot and verify power connector seating."),
                (6, "Platform Verification", "Confirm Resizable BAR / SAM in BIOS, install clean drivers, and match display refresh/HDR topology."),
                (7, "Record & Run Comparison", "Record ambient temp, activate the new profile, run matching presets, and optionally open Compare."),
            ];
            for (id, title, desc) in steps {
                conn.execute(
                    "INSERT INTO preswap_checklist (id, title, description, completed) VALUES (?1, ?2, ?3, 0)",
                    params![id, title, desc],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        Ok(())
    }

    pub fn list_profiles(&self) -> Result<Vec<HardwareProfile>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb,
                        rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at,
                        gpu_catalog_id, gpu_architecture, gpu_memory_type, gpu_memory_bus_bit, gpu_memory_bandwidth_gbps, gpu_pcie_interface, gpu_tdp_w, gpu_fp8_native,
                        cpu_catalog_id, cpu_vendor, cpu_architecture, cpu_socket, cpu_cores, cpu_threads,
                        chipset_id, chipset_name, motherboard_model, bios_version,
                        ram_catalog_id, ram_type, ram_speed_mts, ram_timings, ram_channels, ram_ecc,
                        storage_spec, psu_spec, os_version, power_plan, chassis_cooling
                 FROM hardware_profiles ORDER BY created_at ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(HardwareProfile {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    gpu_vendor: r.get(2)?,
                    gpu_name: r.get(3)?,
                    vram_mb: r.get(4)?,
                    driver_version: r.get(5)?,
                    vbios: r.get(6)?,
                    cpu_name: r.get(7)?,
                    ram_gb: r.get(8)?,
                    rebar_enabled: r.get::<_, i64>(9)? != 0,
                    hags_enabled: r.get::<_, i64>(10)? != 0,
                    monitor_config_json: r.get(11)?,
                    ambient_temp_c: r.get(12)?,
                    notes: r.get(13)?,
                    created_at: r.get(14)?,
                    gpu_catalog_id: r.get(15)?,
                    gpu_architecture: r.get(16)?,
                    gpu_memory_type: r.get(17)?,
                    gpu_memory_bus_bit: r.get(18)?,
                    gpu_memory_bandwidth_gbps: r.get(19)?,
                    gpu_pcie_interface: r.get(20)?,
                    gpu_tdp_w: r.get(21)?,
                    gpu_fp8_native: r.get::<_, i64>(22)? != 0,
                    cpu_catalog_id: r.get(23)?,
                    cpu_vendor: r.get(24)?,
                    cpu_architecture: r.get(25)?,
                    cpu_socket: r.get(26)?,
                    cpu_cores: r.get(27)?,
                    cpu_threads: r.get(28)?,
                    chipset_id: r.get(29)?,
                    chipset_name: r.get(30)?,
                    motherboard_model: r.get(31)?,
                    bios_version: r.get(32)?,
                    ram_catalog_id: r.get(33)?,
                    ram_type: r.get(34)?,
                    ram_speed_mts: r.get(35)?,
                    ram_timings: r.get(36)?,
                    ram_channels: r.get(37)?,
                    ram_ecc: r.get::<_, i64>(38)? != 0,
                    storage_spec: r.get(39)?,
                    psu_spec: r.get(40)?,
                    os_version: r.get(41)?,
                    power_plan: r.get(42)?,
                    chassis_cooling: r.get(43)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_profile(&self, id: &str) -> Result<HardwareProfile, String> {
        let profiles = self.list_profiles()?;
        profiles
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Hardware profile '{id}' not found."))
    }

    pub fn create_profile(&self, input: CreateProfileInput) -> Result<HardwareProfile, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let id = format!("profile-{}", &Uuid::new_v4().to_string()[..8]);
        let created_at = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO hardware_profiles (
                id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb,
                rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at,
                gpu_catalog_id, gpu_architecture, gpu_memory_type, gpu_memory_bus_bit, gpu_memory_bandwidth_gbps, gpu_pcie_interface, gpu_tdp_w, gpu_fp8_native,
                cpu_catalog_id, cpu_vendor, cpu_architecture, cpu_socket, cpu_cores, cpu_threads,
                chipset_id, chipset_name, motherboard_model, bios_version,
                ram_catalog_id, ram_type, ram_speed_mts, ram_timings, ram_channels, ram_ecc,
                storage_spec, psu_spec, os_version, power_plan, chassis_cooling
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23,
                ?24, ?25, ?26, ?27, ?28, ?29,
                ?30, ?31, ?32, ?33,
                ?34, ?35, ?36, ?37, ?38, ?39,
                ?40, ?41, ?42, ?43, ?44
             )",
            params![
                id,
                input.label,
                input.gpu_vendor,
                input.gpu_name,
                input.vram_mb,
                input.driver_version,
                input.vbios,
                input.cpu_name,
                input.ram_gb,
                if input.rebar_enabled { 1 } else { 0 },
                if input.hags_enabled { 1 } else { 0 },
                input.monitor_config_json,
                input.ambient_temp_c,
                input.notes,
                created_at,
                input.gpu_catalog_id,
                input.gpu_architecture,
                input.gpu_memory_type,
                input.gpu_memory_bus_bit,
                input.gpu_memory_bandwidth_gbps,
                input.gpu_pcie_interface,
                input.gpu_tdp_w,
                if input.gpu_fp8_native { 1 } else { 0 },
                input.cpu_catalog_id,
                input.cpu_vendor,
                input.cpu_architecture,
                input.cpu_socket,
                input.cpu_cores,
                input.cpu_threads,
                input.chipset_id,
                input.chipset_name,
                input.motherboard_model,
                input.bios_version,
                input.ram_catalog_id,
                input.ram_type,
                input.ram_speed_mts,
                input.ram_timings,
                input.ram_channels,
                if input.ram_ecc { 1 } else { 0 },
                input.storage_spec,
                input.psu_spec,
                input.os_version,
                input.power_plan,
                input.chassis_cooling
            ],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_profile(&id)
    }

    pub fn update_profile(&self, id: &str, input: CreateProfileInput) -> Result<HardwareProfile, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let changed = conn
            .execute(
                "UPDATE hardware_profiles SET
                    label = ?2, gpu_vendor = ?3, gpu_name = ?4, vram_mb = ?5, driver_version = ?6, vbios = ?7,
                    cpu_name = ?8, ram_gb = ?9, rebar_enabled = ?10, hags_enabled = ?11, monitor_config_json = ?12,
                    ambient_temp_c = ?13, notes = ?14,
                    gpu_catalog_id = ?15, gpu_architecture = ?16, gpu_memory_type = ?17, gpu_memory_bus_bit = ?18,
                    gpu_memory_bandwidth_gbps = ?19, gpu_pcie_interface = ?20, gpu_tdp_w = ?21, gpu_fp8_native = ?22,
                    cpu_catalog_id = ?23, cpu_vendor = ?24, cpu_architecture = ?25, cpu_socket = ?26,
                    cpu_cores = ?27, cpu_threads = ?28,
                    chipset_id = ?29, chipset_name = ?30, motherboard_model = ?31, bios_version = ?32,
                    ram_catalog_id = ?33, ram_type = ?34, ram_speed_mts = ?35, ram_timings = ?36,
                    ram_channels = ?37, ram_ecc = ?38,
                    storage_spec = ?39, psu_spec = ?40, os_version = ?41, power_plan = ?42, chassis_cooling = ?43
                 WHERE id = ?1",
                params![
                    id,
                    input.label,
                    input.gpu_vendor,
                    input.gpu_name,
                    input.vram_mb,
                    input.driver_version,
                    input.vbios,
                    input.cpu_name,
                    input.ram_gb,
                    if input.rebar_enabled { 1 } else { 0 },
                    if input.hags_enabled { 1 } else { 0 },
                    input.monitor_config_json,
                    input.ambient_temp_c,
                    input.notes,
                    input.gpu_catalog_id,
                    input.gpu_architecture,
                    input.gpu_memory_type,
                    input.gpu_memory_bus_bit,
                    input.gpu_memory_bandwidth_gbps,
                    input.gpu_pcie_interface,
                    input.gpu_tdp_w,
                    if input.gpu_fp8_native { 1 } else { 0 },
                    input.cpu_catalog_id,
                    input.cpu_vendor,
                    input.cpu_architecture,
                    input.cpu_socket,
                    input.cpu_cores,
                    input.cpu_threads,
                    input.chipset_id,
                    input.chipset_name,
                    input.motherboard_model,
                    input.bios_version,
                    input.ram_catalog_id,
                    input.ram_type,
                    input.ram_speed_mts,
                    input.ram_timings,
                    input.ram_channels,
                    if input.ram_ecc { 1 } else { 0 },
                    input.storage_spec,
                    input.psu_spec,
                    input.os_version,
                    input.power_plan,
                    input.chassis_cooling
                ],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err(format!("Hardware profile '{id}' not found."));
        }
        drop(conn);
        self.get_profile(id)
    }

    pub fn delete_profile(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let run_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM benchmark_runs WHERE profile_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if run_count > 0 {
            return Err(format!(
                "Cannot delete profile '{id}' because {run_count} benchmark run(s) reference it."
            ));
        }
        let deleted = conn
            .execute("DELETE FROM hardware_profiles WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        if deleted == 0 {
            return Err(format!("Hardware profile '{id}' not found."));
        }
        Ok(())
    }

    pub fn get_hardware_catalog(&self) -> Result<HardwareCatalog, String> {
        let embedded = load_embedded_catalog()?;
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;

        let mut gpu_stmt = conn
            .prepare(
                "SELECT id, vendor, family, model_name, architecture, vram_mb, memory_type, memory_bus_bit, memory_bandwidth_gbps, pcie_interface, tdp_w, fp8_native, preferred_backend, release_year
                 FROM catalog_gpus ORDER BY vendor ASC, release_year DESC, vram_mb DESC, model_name ASC",
            )
            .map_err(|e| e.to_string())?;
        let gpus = gpu_stmt
            .query_map([], |r| {
                Ok(CatalogGpu {
                    id: r.get(0)?,
                    vendor: r.get(1)?,
                    family: r.get(2)?,
                    model_name: r.get(3)?,
                    architecture: r.get(4)?,
                    vram_mb: r.get(5)?,
                    memory_type: r.get(6)?,
                    memory_bus_bit: r.get(7)?,
                    memory_bandwidth_gbps: r.get(8)?,
                    pcie_interface: r.get(9)?,
                    tdp_w: r.get(10)?,
                    fp8_native: r.get::<_, i64>(11)? != 0,
                    preferred_backend: r.get(12)?,
                    release_year: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut cpu_stmt = conn
            .prepare(
                "SELECT id, vendor, family, model_name, architecture, socket, cores, threads, base_clock_ghz, boost_clock_ghz, l3_cache_mb, tdp_w, supported_memory, pcie_version
                 FROM catalog_cpus ORDER BY vendor ASC, socket ASC, cores DESC, model_name ASC",
            )
            .map_err(|e| e.to_string())?;
        let cpus = cpu_stmt
            .query_map([], |r| {
                Ok(CatalogCpu {
                    id: r.get(0)?,
                    vendor: r.get(1)?,
                    family: r.get(2)?,
                    model_name: r.get(3)?,
                    architecture: r.get(4)?,
                    socket: r.get(5)?,
                    cores: r.get(6)?,
                    threads: r.get(7)?,
                    base_clock_ghz: r.get(8)?,
                    boost_clock_ghz: r.get(9)?,
                    l3_cache_mb: r.get(10)?,
                    tdp_w: r.get(11)?,
                    supported_memory: r.get(12)?,
                    pcie_version: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut chip_stmt = conn
            .prepare(
                "SELECT id, vendor, name, socket, pcie_gpu_gen, pcie_nvme_gen, memory_types_json, max_memory_channels, supports_rebar, notes
                 FROM catalog_chipsets ORDER BY vendor ASC, socket ASC, name ASC",
            )
            .map_err(|e| e.to_string())?;
        let chipsets = chip_stmt
            .query_map([], |r| {
                let mem_json: String = r.get(6)?;
                let memory_types: Vec<String> = serde_json::from_str(&mem_json).unwrap_or_default();
                Ok(CatalogChipset {
                    id: r.get(0)?,
                    vendor: r.get(1)?,
                    name: r.get(2)?,
                    socket: r.get(3)?,
                    pcie_gpu_gen: r.get(4)?,
                    pcie_nvme_gen: r.get(5)?,
                    memory_types,
                    max_memory_channels: r.get(7)?,
                    supports_rebar: r.get::<_, i64>(8)? != 0,
                    notes: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut mem_stmt = conn
            .prepare(
                "SELECT id, label, mem_type, speed_mts, cas_latency, timings, bandwidth_gbps_dual, form_factor, ecc, profile_standard, capacities_json
                 FROM catalog_memory ORDER BY mem_type ASC, speed_mts DESC, cas_latency ASC",
            )
            .map_err(|e| e.to_string())?;
        let memory_kits = mem_stmt
            .query_map([], |r| {
                let cap_json: String = r.get(10)?;
                let capacities_gb: Vec<i64> = serde_json::from_str(&cap_json).unwrap_or_default();
                Ok(CatalogMemoryKit {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    mem_type: r.get(2)?,
                    speed_mts: r.get(3)?,
                    cas_latency: r.get(4)?,
                    timings: r.get(5)?,
                    bandwidth_gbps_dual: r.get(6)?,
                    form_factor: r.get(7)?,
                    ecc: r.get::<_, i64>(8)? != 0,
                    profile_standard: r.get(9)?,
                    capacities_gb,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let read_opts = |category: &str| -> Result<Vec<CatalogPlatformOption>, String> {
            let mut stmt = conn
                .prepare("SELECT id, label, spec FROM catalog_platform_options WHERE category = ?1 ORDER BY rowid ASC")
                .map_err(|e| e.to_string())?;
            let items = stmt
                .query_map(params![category], |r| {
                    Ok(CatalogPlatformOption {
                        id: r.get(0)?,
                        label: r.get(1)?,
                        spec: r.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(items)
        };

        Ok(HardwareCatalog {
            version: embedded.version,
            gpus,
            cpus,
            chipsets,
            memory_kits,
            platform_options: CatalogPlatformOptions {
                storage: read_opts("storage")?,
                psus: read_opts("psus")?,
                displays: read_opts("displays")?,
                os_configs: read_opts("os_configs")?,
                cooling_options: read_opts("cooling_options")?,
                ram_capacities_gb: embedded.platform_options.ram_capacities_gb,
                ram_channel_configs: embedded.platform_options.ram_channel_configs,
            },
        })
    }

    pub fn list_presets(&self) -> Result<Vec<SuitePreset>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, module_type, preset_name, config_json, is_locked, is_archived, schema_version
                 FROM suite_presets ORDER BY is_archived ASC, module_type ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let mt: String = r.get(1)?;
                Ok(SuitePreset {
                    id: r.get(0)?,
                    module_type: ModuleType::from_db(&mt),
                    preset_name: r.get(2)?,
                    config_json: r.get(3)?,
                    is_locked: r.get::<_, i64>(4)? != 0,
                    is_archived: r.get::<_, i64>(5)? != 0,
                    schema_version: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_preset(&self, id: &str) -> Result<SuitePreset, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.query_row(
            "SELECT id, module_type, preset_name, config_json, is_locked, is_archived, schema_version
             FROM suite_presets WHERE id = ?1",
            params![id],
            |r| {
                let mt: String = r.get(1)?;
                Ok(SuitePreset {
                    id: r.get(0)?,
                    module_type: ModuleType::from_db(&mt),
                    preset_name: r.get(2)?,
                    config_json: r.get(3)?,
                    is_locked: r.get::<_, i64>(4)? != 0,
                    is_archived: r.get::<_, i64>(5)? != 0,
                    schema_version: r.get(6)?,
                })
            },
        )
        .map_err(|e| format!("Preset '{id}' not found: {e}"))
    }

    pub fn create_preset(
        &self,
        module_type: ModuleType,
        preset_name: &str,
        config_json: &str,
    ) -> Result<SuitePreset, String> {
        let trimmed_name = preset_name.trim();
        if trimmed_name.is_empty() {
            return Err("Benchmark name cannot be empty.".to_string());
        }
        serde_json::from_str::<serde_json::Value>(config_json)
            .map_err(|e| format!("Invalid preset config JSON: {e}"))?;

        let prefix = match module_type {
            ModuleType::Llm => "LLM",
            ModuleType::Comfyui => "IMG",
            ModuleType::Gaming => "GAME",
        };
        let slug: String = trimmed_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .take(3)
            .collect::<Vec<_>>()
            .join("-");
        let short_id = &Uuid::new_v4().simple().to_string()[..6];
        let id = if slug.is_empty() {
            format!("{prefix}-{short_id}")
        } else {
            format!("{prefix}-{slug}-{short_id}")
        };

        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO suite_presets (id, module_type, preset_name, config_json, is_locked, is_archived, schema_version)
             VALUES (?1, ?2, ?3, ?4, 0, 0, 1)",
            params![id, module_type.as_str(), trimmed_name, config_json],
        )
        .map_err(|e| format!("Failed to create preset: {e}"))?;
        drop(conn);
        self.get_preset(&id)
    }

    pub fn rename_preset(&self, id: &str, preset_name: &str) -> Result<SuitePreset, String> {
        let trimmed_name = preset_name.trim();
        if trimmed_name.is_empty() {
            return Err("Benchmark name cannot be empty.".to_string());
        }
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let updated = conn
            .execute(
                "UPDATE suite_presets SET preset_name = ?1 WHERE id = ?2",
                params![trimmed_name, id],
            )
            .map_err(|e| format!("Failed to rename preset: {e}"))?;
        if updated == 0 {
            return Err(format!("Preset '{id}' not found."));
        }
        drop(conn);
        self.get_preset(id)
    }

    pub fn set_preset_archived(&self, id: &str, archived: bool) -> Result<SuitePreset, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let updated = conn
            .execute(
                "UPDATE suite_presets SET is_archived = ?1 WHERE id = ?2",
                params![if archived { 1 } else { 0 }, id],
            )
            .map_err(|e| e.to_string())?;
        if updated == 0 {
            return Err(format!("Preset '{id}' not found."));
        }
        drop(conn);
        self.get_preset(id)
    }

    pub fn delete_preset(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM suite_presets WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if exists.is_none() {
            return Err(format!("Preset '{id}' not found."));
        }
        let ref_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM benchmark_runs WHERE preset_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if ref_count > 0 {
            return Err(format!(
                "Cannot remove '{id}' because {ref_count} recorded run(s) reference it. Archive it instead to keep history intact."
            ));
        }
        conn.execute("DELETE FROM suite_presets WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_run(&self, id: &str) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let preset_id: Option<String> = tx
            .query_row(
                "SELECT preset_id FROM benchmark_runs WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(preset_id) = preset_id else {
            return Err(format!("Run '{id}' not found."));
        };

        tx.execute("DELETE FROM llm_samples WHERE run_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM comfyui_samples WHERE run_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM gaming_captures WHERE run_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM telemetry_samples WHERE run_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM benchmark_runs WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;

        let remaining_completed: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM benchmark_runs WHERE preset_id = ?1 AND status = 'completed' AND is_warmup = 0",
                params![preset_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if remaining_completed == 0 {
            tx.execute(
                "UPDATE suite_presets SET is_locked = 0 WHERE id = ?1",
                params![preset_id],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        drop(conn);

        let run_artifacts = self.artifacts_dir.join(id);
        if run_artifacts.exists() {
            let _ = std::fs::remove_dir_all(run_artifacts);
        }
        Ok(())
    }

    /// Rejects mutations against locked presets to prevent baseline configuration drift (PRD §8).
    pub fn update_preset_config(&self, id: &str, config_json: &str) -> Result<SuitePreset, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let locked: Option<i64> = conn
            .query_row(
                "SELECT is_locked FROM suite_presets WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match locked {
            None => return Err(format!("Preset '{id}' not found.")),
            Some(1) => {
                return Err(format!(
                    "Preset '{id}' is locked because baseline runs reference it. Clone or create a new preset instead."
                ));
            }
            _ => {}
        }
        serde_json::from_str::<serde_json::Value>(config_json)
            .map_err(|e| format!("Invalid preset config JSON: {e}"))?;

        conn.execute(
            "UPDATE suite_presets SET config_json = ?1, schema_version = schema_version + 1 WHERE id = ?2",
            params![config_json, id],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_preset(id)
    }

    pub fn insert_run(&self, run: &BenchmarkRun) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO benchmark_runs (id, profile_id, preset_id, status, is_warmup, iteration_index, started_at_utc, ended_at_utc, idle_power_w, idle_temp_c, error_message)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                run.id,
                run.profile_id,
                run.preset_id,
                run.status.as_str(),
                if run.is_warmup { 1 } else { 0 },
                run.iteration_index,
                run.started_at_utc,
                run.ended_at_utc,
                run.idle_power_w,
                run.idle_temp_c,
                run.error_message
            ],
        )
        .map_err(|e| e.to_string())?;

        if run.status == RunStatus::Completed && !run.is_warmup {
            conn.execute(
                "UPDATE suite_presets SET is_locked = 1 WHERE id = ?1",
                params![run.preset_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn complete_run(
        &self,
        run_id: &str,
        status: RunStatus,
        error_message: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE benchmark_runs SET status = ?1, ended_at_utc = ?2, error_message = ?3 WHERE id = ?4",
            params![status.as_str(), now, error_message, run_id],
        )
        .map_err(|e| e.to_string())?;
        if status == RunStatus::Completed {
            conn.execute(
                "UPDATE suite_presets SET is_locked = 1 WHERE id = (SELECT preset_id FROM benchmark_runs WHERE id = ?1 AND is_warmup = 0)",
                params![run_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn insert_llm_sample(&self, s: &LlmSample) -> Result<LlmSample, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO llm_samples (run_id, endpoint_type, model_name, quant_label, backend_tag, prompt_tokens, output_tokens, ttft_ms, tpot_mean_ms, tpot_p95_ms, prefill_tps, decode_tps, cold_load_ms, total_ms, peak_vram_mb, ram_spillover_flag, output_sha256)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                s.run_id,
                s.endpoint_type,
                s.model_name,
                s.quant_label,
                s.backend_tag,
                s.prompt_tokens,
                s.output_tokens,
                s.ttft_ms,
                s.tpot_mean_ms,
                s.tpot_p95_ms,
                s.prefill_tps,
                s.decode_tps,
                s.cold_load_ms,
                s.total_ms,
                s.peak_vram_mb,
                if s.ram_spillover_flag { 1 } else { 0 },
                s.output_sha256
            ],
        )
        .map_err(|e| e.to_string())?;
        let mut inserted = s.clone();
        inserted.id = conn.last_insert_rowid();
        Ok(inserted)
    }

    pub fn insert_comfyui_sample(&self, s: &ComfyUiSample) -> Result<ComfyUiSample, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO comfyui_samples (run_id, endpoint_url, prompt_id, workflow_hash, resolution, batch_size, steps, cfg, sampler, seed, wall_time_s, sampling_time_s, avg_s_per_it, cold_load_s, peak_vram_mb, energy_wh, ssim_score, artifact_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                s.run_id,
                s.endpoint_url,
                s.prompt_id,
                s.workflow_hash,
                s.resolution,
                s.batch_size,
                s.steps,
                s.cfg,
                s.sampler,
                s.seed,
                s.wall_time_s,
                s.sampling_time_s,
                s.avg_s_per_it,
                s.cold_load_s,
                s.peak_vram_mb,
                s.energy_wh,
                s.ssim_score,
                s.artifact_path
            ],
        )
        .map_err(|e| e.to_string())?;
        let mut inserted = s.clone();
        inserted.id = conn.last_insert_rowid();
        Ok(inserted)
    }

    pub fn insert_gaming_capture(&self, c: &GamingCapture) -> Result<GamingCapture, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO gaming_captures (run_id, game_title, api, resolution, preset_label, upscaler_mode, rt_enabled, capture_mode, duration_s, frame_count, avg_fps, low_1pct_fps, low_01pct_fps, p50_ms, p95_ms, p99_ms, p999_ms, gpu_busy_pct, stutter_count, avg_power_w, fps_per_watt, raw_csv_path, scene_id, adapter_name, render_resolution, msaa_samples, vsync_enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27)",
            params![
                c.run_id,
                c.game_title,
                c.api,
                c.resolution,
                c.preset_label,
                c.upscaler_mode,
                if c.rt_enabled { 1 } else { 0 },
                c.capture_mode,
                c.duration_s,
                c.frame_count,
                c.avg_fps,
                c.low_1pct_fps,
                c.low_01pct_fps,
                c.p50_ms,
                c.p95_ms,
                c.p99_ms,
                c.p999_ms,
                c.gpu_busy_pct,
                c.stutter_count,
                c.avg_power_w,
                c.fps_per_watt,
                c.raw_csv_path,
                c.scene_id,
                c.adapter_name,
                c.render_resolution,
                c.msaa_samples,
                c.vsync_enabled.map(|v| if v { 1 } else { 0 })
            ],
        )
        .map_err(|e| e.to_string())?;
        let mut inserted = c.clone();
        inserted.id = conn.last_insert_rowid();
        Ok(inserted)
    }

    pub fn insert_telemetry_sample(&self, run_id: &str, t: &TelemetrySample) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.execute(
            "INSERT INTO telemetry_samples (run_id, elapsed_ms, gpu_temp_c, hotspot_temp_c, mem_temp_c, power_w, core_clock_mhz, mem_clock_mhz, fan_rpm, fan_pct, gpu_util_pct, vram_used_mb, cpu_temp_c, cpu_power_w, cpu_util_pct, ram_used_gb, throttle_flags)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                run_id,
                t.elapsed_ms,
                t.gpu_temp_c,
                t.hotspot_temp_c,
                t.mem_temp_c,
                t.power_w,
                t.core_clock_mhz,
                t.mem_clock_mhz,
                t.fan_rpm,
                t.fan_pct,
                t.gpu_util_pct,
                t.vram_used_mb,
                t.cpu_temp_c,
                t.cpu_power_w,
                t.cpu_util_pct,
                t.ram_used_gb,
                t.throttle_flags
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_runs(&self) -> Result<Vec<RunListItem>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT r.id, r.profile_id, hp.label, r.preset_id, sp.preset_name, sp.module_type,
                        r.status, r.is_warmup, r.iteration_index, r.started_at_utc, r.ended_at_utc, r.error_message,
                        (SELECT decode_tps FROM llm_samples WHERE run_id = r.id LIMIT 1),
                        (SELECT avg(power_w) FROM telemetry_samples WHERE run_id = r.id),
                        (SELECT wall_time_s FROM comfyui_samples WHERE run_id = r.id LIMIT 1),
                        (SELECT energy_wh FROM comfyui_samples WHERE run_id = r.id LIMIT 1),
                        (SELECT avg_fps FROM gaming_captures WHERE run_id = r.id LIMIT 1),
                        (SELECT fps_per_watt FROM gaming_captures WHERE run_id = r.id LIMIT 1),
                        (SELECT low_1pct_fps FROM gaming_captures WHERE run_id = r.id LIMIT 1)
                 FROM benchmark_runs r
                 JOIN hardware_profiles hp ON hp.id = r.profile_id
                 JOIN suite_presets sp ON sp.id = r.preset_id
                 ORDER BY r.started_at_utc DESC, r.iteration_index DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                let mt_str: String = r.get(5)?;
                let module_type = ModuleType::from_db(&mt_str);
                let llm_tps: Option<f64> = r.get(12)?;
                let avg_w: Option<f64> = r.get(13)?;
                let comfy_wall: Option<f64> = r.get(14)?;
                let comfy_wh: Option<f64> = r.get(15)?;
                let game_fps: Option<f64> = r.get(16)?;
                let game_eff: Option<f64> = r.get(17)?;
                let game_low_1pct: Option<f64> = r.get(18)?;

                let (primary_label, primary_val, eff_label, eff_val) = match module_type {
                    ModuleType::Llm => {
                        let eff = match (llm_tps, avg_w) {
                            (Some(t), Some(w)) if w > 0.1 => Some(t / w),
                            _ => None,
                        };
                        ("tok/s".to_string(), llm_tps, "tok/s/W".to_string(), eff)
                    }
                    ModuleType::Comfyui => {
                        let eff = comfy_wh.filter(|v| *v > 0.0).map(|wh| 1.0 / wh);
                        ("s/run".to_string(), comfy_wall, "img/Wh".to_string(), eff)
                    }
                    ModuleType::Gaming => (
                        "Avg FPS".to_string(),
                        game_fps,
                        "FPS/W".to_string(),
                        game_eff,
                    ),
                };

                let low_1pct_fps = if module_type == ModuleType::Gaming {
                    game_low_1pct
                } else {
                    None
                };

                Ok(RunListItem {
                    id: r.get(0)?,
                    profile_id: r.get(1)?,
                    profile_label: r.get(2)?,
                    preset_id: r.get(3)?,
                    preset_name: r.get(4)?,
                    module_type,
                    status: RunStatus::from_db(&r.get::<_, String>(6)?),
                    is_warmup: r.get::<_, i64>(7)? != 0,
                    iteration_index: r.get(8)?,
                    started_at_utc: r.get(9)?,
                    ended_at_utc: r.get(10)?,
                    primary_metric_label: primary_label,
                    primary_metric_value: primary_val,
                    low_1pct_fps,
                    efficiency_label: eff_label,
                    efficiency_value: eff_val,
                    cv_pct: None,
                    error_message: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        // Compute CV% per (profile_id, preset_id) group for stability flagging
        let mut groups: HashMap<(String, String), Vec<f64>> = HashMap::new();
        for item in &items {
            if !item.is_warmup && item.status == RunStatus::Completed {
                if let Some(v) = item.primary_metric_value {
                    groups
                        .entry((item.profile_id.clone(), item.preset_id.clone()))
                        .or_default()
                        .push(v);
                }
            }
        }
        for item in &mut items {
            if let Some(vals) = groups.get(&(item.profile_id.clone(), item.preset_id.clone())) {
                if vals.len() >= 2 {
                    item.cv_pct = Some(compute_stats(vals).cv_pct);
                }
            }
        }
        Ok(items)
    }

    pub fn get_run_detail(&self, run_id: &str) -> Result<RunDetail, String> {
        let (run, llm_samples, comfyui_samples, gaming_captures, telemetry_samples) = {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let run = conn
            .query_row(
                "SELECT id, profile_id, preset_id, status, is_warmup, iteration_index, started_at_utc, ended_at_utc, idle_power_w, idle_temp_c, error_message
                 FROM benchmark_runs WHERE id = ?1",
                params![run_id],
                |r| {
                    Ok(BenchmarkRun {
                        id: r.get(0)?,
                        profile_id: r.get(1)?,
                        preset_id: r.get(2)?,
                        status: RunStatus::from_db(&r.get::<_, String>(3)?),
                        is_warmup: r.get::<_, i64>(4)? != 0,
                        iteration_index: r.get(5)?,
                        started_at_utc: r.get(6)?,
                        ended_at_utc: r.get(7)?,
                        idle_power_w: r.get(8)?,
                        idle_temp_c: r.get(9)?,
                        error_message: r.get(10)?,
                    })
                },
            )
            .map_err(|e| format!("Run '{run_id}' not found: {e}"))?;

        let mut llm_stmt = conn
            .prepare("SELECT id, run_id, endpoint_type, model_name, quant_label, backend_tag, prompt_tokens, output_tokens, ttft_ms, tpot_mean_ms, tpot_p95_ms, prefill_tps, decode_tps, cold_load_ms, total_ms, peak_vram_mb, ram_spillover_flag, output_sha256 FROM llm_samples WHERE run_id = ?1")
            .map_err(|e| e.to_string())?;
        let llm_samples = llm_stmt
            .query_map(params![run_id], |r| {
                Ok(LlmSample {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    endpoint_type: r.get(2)?,
                    model_name: r.get(3)?,
                    quant_label: r.get(4)?,
                    backend_tag: r.get(5)?,
                    prompt_tokens: r.get(6)?,
                    output_tokens: r.get(7)?,
                    ttft_ms: r.get(8)?,
                    tpot_mean_ms: r.get(9)?,
                    tpot_p95_ms: r.get(10)?,
                    prefill_tps: r.get(11)?,
                    decode_tps: r.get(12)?,
                    cold_load_ms: r.get(13)?,
                    total_ms: r.get(14)?,
                    peak_vram_mb: r.get(15)?,
                    ram_spillover_flag: r.get::<_, i64>(16)? != 0,
                    output_sha256: r.get(17)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut comfy_stmt = conn
            .prepare("SELECT id, run_id, endpoint_url, prompt_id, workflow_hash, resolution, batch_size, steps, cfg, sampler, seed, wall_time_s, sampling_time_s, avg_s_per_it, cold_load_s, peak_vram_mb, energy_wh, ssim_score, artifact_path FROM comfyui_samples WHERE run_id = ?1")
            .map_err(|e| e.to_string())?;
        let comfyui_samples = comfy_stmt
            .query_map(params![run_id], |r| {
                Ok(ComfyUiSample {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    endpoint_url: r.get(2)?,
                    prompt_id: r.get(3)?,
                    workflow_hash: r.get(4)?,
                    resolution: r.get(5)?,
                    batch_size: r.get(6)?,
                    steps: r.get(7)?,
                    cfg: r.get(8)?,
                    sampler: r.get(9)?,
                    seed: r.get(10)?,
                    wall_time_s: r.get(11)?,
                    sampling_time_s: r.get(12)?,
                    avg_s_per_it: r.get(13)?,
                    cold_load_s: r.get(14)?,
                    peak_vram_mb: r.get(15)?,
                    energy_wh: r.get(16)?,
                    ssim_score: r.get(17)?,
                    artifact_path: r.get(18)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut game_stmt = conn
            .prepare("SELECT id, run_id, game_title, api, resolution, preset_label, upscaler_mode, rt_enabled, capture_mode, duration_s, frame_count, avg_fps, low_1pct_fps, low_01pct_fps, p50_ms, p95_ms, p99_ms, p999_ms, gpu_busy_pct, stutter_count, avg_power_w, fps_per_watt, raw_csv_path, scene_id, adapter_name, render_resolution, msaa_samples, vsync_enabled FROM gaming_captures WHERE run_id = ?1")
            .map_err(|e| e.to_string())?;
        let gaming_captures = game_stmt
            .query_map(params![run_id], |r| {
                Ok(GamingCapture {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    game_title: r.get(2)?,
                    api: r.get(3)?,
                    resolution: r.get(4)?,
                    preset_label: r.get(5)?,
                    upscaler_mode: r.get(6)?,
                    rt_enabled: r.get::<_, i64>(7)? != 0,
                    capture_mode: r.get(8)?,
                    duration_s: r.get(9)?,
                    frame_count: r.get(10)?,
                    avg_fps: r.get(11)?,
                    low_1pct_fps: r.get(12)?,
                    low_01pct_fps: r.get(13)?,
                    p50_ms: r.get(14)?,
                    p95_ms: r.get(15)?,
                    p99_ms: r.get(16)?,
                    p999_ms: r.get(17)?,
                    gpu_busy_pct: r.get(18)?,
                    stutter_count: r.get(19)?,
                    avg_power_w: r.get(20)?,
                    fps_per_watt: r.get(21)?,
                    raw_csv_path: r.get(22)?,
                    scene_id: r.get(23)?,
                    adapter_name: r.get(24)?,
                    render_resolution: r.get(25)?,
                    msaa_samples: r.get(26)?,
                    vsync_enabled: r.get::<_, Option<i64>>(27)?.map(|v| v != 0),
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut tel_stmt = conn
            .prepare("SELECT id, run_id, elapsed_ms, gpu_temp_c, hotspot_temp_c, mem_temp_c, power_w, core_clock_mhz, mem_clock_mhz, fan_rpm, fan_pct, gpu_util_pct, vram_used_mb, cpu_temp_c, cpu_power_w, cpu_util_pct, ram_used_gb, throttle_flags FROM telemetry_samples WHERE run_id = ?1 ORDER BY elapsed_ms ASC")
            .map_err(|e| e.to_string())?;
        let telemetry_samples = tel_stmt
            .query_map(params![run_id], |r| {
                Ok(TelemetrySample {
                    id: r.get(0)?,
                    run_id: Some(r.get::<_, String>(1)?),
                    elapsed_ms: r.get(2)?,
                    timestamp_utc: run.started_at_utc.clone(),
                    provider: "recorded".to_string(),
                    gpu_temp_c: r.get(3)?,
                    hotspot_temp_c: r.get(4)?,
                    mem_temp_c: r.get(5)?,
                    power_w: r.get(6)?,
                    core_clock_mhz: r.get(7)?,
                    mem_clock_mhz: r.get(8)?,
                    fan_rpm: r.get(9)?,
                    fan_pct: r.get(10)?,
                    gpu_util_pct: r.get(11)?,
                    vram_used_mb: r.get(12)?,
                    cpu_temp_c: r.get(13)?,
                    cpu_power_w: r.get(14)?,
                    cpu_util_pct: r.get(15)?,
                    ram_used_gb: r.get(16)?,
                    throttle_flags: r.get(17)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        (run, llm_samples, comfyui_samples, gaming_captures, telemetry_samples)
        };
        let profile = self.get_profile(&run.profile_id)?;
        let preset = self.get_preset(&run.preset_id)?;

        Ok(RunDetail {
            run,
            profile,
            preset,
            llm_samples,
            comfyui_samples,
            gaming_captures,
            telemetry_samples,
        })
    }

    pub fn build_comparison_report(
        &self,
        baseline_id: &str,
        challenger_id: &str,
    ) -> Result<ComparisonReport, String> {
        let baseline_profile = self.get_profile(baseline_id)?;
        let challenger_profile = self.get_profile(challenger_id)?;
        let presets = self.list_presets()?;
        let runs = self.list_runs()?;

        let mut rows = Vec::new();
        let mut llm_speedups = Vec::new();
        let mut comfy_speedups = Vec::new();
        let mut gaming_speedups = Vec::new();
        let mut eff_deltas = Vec::new();

        for preset in presets {
            let a_vals: Vec<f64> = runs
                .iter()
                .filter(|r| {
                    r.profile_id == baseline_id
                        && r.preset_id == preset.id
                        && !r.is_warmup
                        && r.status == RunStatus::Completed
                })
                .filter_map(|r| r.primary_metric_value)
                .collect();
            let b_vals: Vec<f64> = runs
                .iter()
                .filter(|r| {
                    r.profile_id == challenger_id
                        && r.preset_id == preset.id
                        && !r.is_warmup
                        && r.status == RunStatus::Completed
                })
                .filter_map(|r| r.primary_metric_value)
                .collect();

            if a_vals.is_empty() || b_vals.is_empty() {
                continue;
            }

            let a_eff_vals: Vec<f64> = runs
                .iter()
                .filter(|r| {
                    r.profile_id == baseline_id
                        && r.preset_id == preset.id
                        && !r.is_warmup
                        && r.status == RunStatus::Completed
                })
                .filter_map(|r| r.efficiency_value)
                .collect();
            let b_eff_vals: Vec<f64> = runs
                .iter()
                .filter(|r| {
                    r.profile_id == challenger_id
                        && r.preset_id == preset.id
                        && !r.is_warmup
                        && r.status == RunStatus::Completed
                })
                .filter_map(|r| r.efficiency_value)
                .collect();

            let a_stats = compute_stats(&a_vals);
            let b_stats = compute_stats(&b_vals);
            let a_eff = if a_eff_vals.is_empty() {
                0.0
            } else {
                compute_stats(&a_eff_vals).median
            };
            let b_eff = if b_eff_vals.is_empty() {
                0.0
            } else {
                compute_stats(&b_eff_vals).median
            };

            let backend_for = |vendor: &str, fp8: bool, is_comfy: bool| -> &'static str {
                match vendor.to_ascii_uppercase().as_str() {
                    "NVIDIA" => {
                        if is_comfy && fp8 { "CUDA (Native FP8)" }
                        else if is_comfy { "CUDA (FP16/BF16)" }
                        else { "CUDA" }
                    }
                    "AMD" => {
                        if is_comfy && fp8 { "ROCm (Native FP8)" }
                        else if is_comfy { "ROCm (BF16 fallback)" }
                        else { "ROCm / Vulkan" }
                    }
                    "INTEL" => {
                        if is_comfy { "oneAPI / XPU / Vulkan" } else { "oneAPI / Vulkan" }
                    }
                    "APPLE" => "Metal / MLX",
                    _ => "Vulkan / DirectML",
                }
            };

            let (metric_label, unit, higher_is_better, eff_label, a_backend, b_backend) =
                match preset.module_type {
                    ModuleType::Llm => (
                        "Decode TPS",
                        "tok/s",
                        true,
                        "tok/s/W",
                        backend_for(&baseline_profile.gpu_vendor, baseline_profile.gpu_fp8_native, false).to_string(),
                        backend_for(&challenger_profile.gpu_vendor, challenger_profile.gpu_fp8_native, false).to_string(),
                    ),
                    ModuleType::Comfyui => (
                        "Wall Time",
                        "s",
                        false,
                        "img/Wh",
                        backend_for(&baseline_profile.gpu_vendor, baseline_profile.gpu_fp8_native, true).to_string(),
                        backend_for(&challenger_profile.gpu_vendor, challenger_profile.gpu_fp8_native, true).to_string(),
                    ),
                    ModuleType::Gaming => {
                        let apis_for = |profile_id: &str| -> String {
                            let conn = match self.conn.lock() {
                                Ok(c) => c,
                                Err(_) => return "Unknown".to_string(),
                            };
                            let mut apis = Vec::new();
                            if let Ok(mut stmt) = conn.prepare(
                                "SELECT DISTINCT gc.api
                                 FROM gaming_captures gc
                                 JOIN benchmark_runs r ON r.id = gc.run_id
                                 WHERE r.profile_id = ?1
                                   AND r.preset_id = ?2
                                   AND r.is_warmup = 0
                                   AND r.status = 'completed'
                                 ORDER BY gc.api ASC",
                            ) {
                                if let Ok(rows) = stmt.query_map(params![profile_id, preset.id], |r| r.get::<_, String>(0)) {
                                    for a in rows.flatten() {
                                        let t = a.trim();
                                        if !t.is_empty() {
                                            apis.push(t.to_string());
                                        }
                                    }
                                }
                            }
                            match apis.len() {
                                0 => "Unknown".to_string(),
                                1 => apis.remove(0),
                                _ => format!("Mixed ({})", apis.join(" / ")),
                            }
                        };
                        (
                            "Average FPS",
                            "FPS",
                            true,
                            "FPS/W",
                            apis_for(baseline_id),
                            apis_for(challenger_id),
                        )
                    }
                };

            let delta = compute_ab_delta(a_stats.median, b_stats.median, higher_is_better);
            let eff_delta_pct = if a_eff.abs() > f64::EPSILON {
                ((b_eff - a_eff) / a_eff) * 100.0
            } else {
                0.0
            };

            match preset.module_type {
                ModuleType::Llm => llm_speedups.push(delta.speedup),
                ModuleType::Comfyui => comfy_speedups.push(delta.speedup),
                ModuleType::Gaming => gaming_speedups.push(delta.speedup),
            }
            if a_eff > 0.0 && b_eff > 0.0 {
                eff_deltas.push(eff_delta_pct);
            }

            let (baseline_low_1pct_fps, challenger_low_1pct_fps) =
                if preset.module_type == ModuleType::Gaming {
                    let collect_lows = |profile_id: &str| -> Option<f64> {
                        let vals: Vec<f64> = runs
                            .iter()
                            .filter(|r| {
                                r.profile_id == profile_id
                                    && r.preset_id == preset.id
                                    && !r.is_warmup
                                    && r.status == RunStatus::Completed
                            })
                            .filter_map(|r| r.low_1pct_fps)
                            .collect();
                        if vals.is_empty() {
                            None
                        } else {
                            Some(compute_stats(&vals).median)
                        }
                    };
                    (collect_lows(baseline_id), collect_lows(challenger_id))
                } else {
                    (None, None)
                };

            rows.push(PresetComparisonRow {
                preset_id: preset.id,
                preset_name: preset.preset_name,
                module_type: preset.module_type,
                metric_label: metric_label.to_string(),
                unit: unit.to_string(),
                higher_is_better,
                baseline_median: a_stats.median,
                challenger_median: b_stats.median,
                baseline_low_1pct_fps,
                challenger_low_1pct_fps,
                abs_delta: delta.abs_delta,
                pct_delta: delta.pct_delta,
                speedup: delta.speedup,
                baseline_efficiency: a_eff,
                challenger_efficiency: b_eff,
                efficiency_label: eff_label.to_string(),
                efficiency_delta_pct: eff_delta_pct,
                baseline_cv_pct: a_stats.cv_pct,
                challenger_cv_pct: b_stats.cv_pct,
                unstable_flag: a_stats.is_unstable || b_stats.is_unstable,
                baseline_backend: a_backend,
                challenger_backend: b_backend,
            });
        }

        let avg = |v: &[f64]| -> Option<f64> {
            if v.is_empty() {
                None
            } else {
                Some(v.iter().sum::<f64>() / v.len() as f64)
            }
        };

        let mut fairness_warnings = vec![
            "Backend asymmetry: Comparing different GPU ecosystems (CUDA / ROCm / oneAPI / Metal / Vulkan) reflects real runtime stacks — always cite exact backend tags.".to_string(),
            "Upscaling separation: Keep native rendering strictly isolated from FSR/DLSS/XeSS/Frame Generation rows.".to_string(),
            "Display topology normalization: Verify identical monitor resolution, refresh rate, and HDR state across both profiles.".to_string(),
        ];
        if baseline_profile.cpu_name != challenger_profile.cpu_name {
            fairness_warnings.push(format!(
                "Platform CPU mismatch: Baseline uses '{}' while Challenger uses '{}'. CPU-bound gaming and prompt preprocessing may skew.",
                baseline_profile.cpu_name, challenger_profile.cpu_name
            ));
        }
        if baseline_profile.chipset_name != challenger_profile.chipset_name {
            fairness_warnings.push(format!(
                "Platform chipset mismatch: '{}' vs '{}'. PCIe generation and memory topology may differ.",
                baseline_profile.chipset_name.as_deref().unwrap_or("Unspecified"),
                challenger_profile.chipset_name.as_deref().unwrap_or("Unspecified")
            ));
        }
        if baseline_profile.ram_gb != challenger_profile.ram_gb
            || baseline_profile.ram_type != challenger_profile.ram_type
            || baseline_profile.ram_speed_mts != challenger_profile.ram_speed_mts
        {
            fairness_warnings.push(format!(
                "System RAM mismatch: {} GB {} @ {} MT/s vs {} GB {} @ {} MT/s. Offloaded LLM layers and shader compiles are sensitive to host memory bandwidth.",
                baseline_profile.ram_gb,
                baseline_profile.ram_type.as_deref().unwrap_or("RAM"),
                baseline_profile.ram_speed_mts.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                challenger_profile.ram_gb,
                challenger_profile.ram_type.as_deref().unwrap_or("RAM"),
                challenger_profile.ram_speed_mts.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
            ));
        }
        if baseline_profile.rebar_enabled != challenger_profile.rebar_enabled {
            fairness_warnings.push(format!(
                "Resizable BAR mismatch: Baseline={} vs Challenger={}.",
                if baseline_profile.rebar_enabled { "Enabled" } else { "Disabled" },
                if challenger_profile.rebar_enabled { "Enabled" } else { "Disabled" }
            ));
        }
        if baseline_profile.hags_enabled != challenger_profile.hags_enabled {
            fairness_warnings.push(format!(
                "HAGS mismatch: Baseline={} vs Challenger={}.",
                if baseline_profile.hags_enabled { "Enabled" } else { "Disabled" },
                if challenger_profile.hags_enabled { "Enabled" } else { "Disabled" }
            ));
        }
        if baseline_profile.os_version != challenger_profile.os_version {
            fairness_warnings.push(format!(
                "OS mismatch: '{}' vs '{}'. Scheduler and kernel driver stacks differ.",
                baseline_profile.os_version.as_deref().unwrap_or("Unspecified"),
                challenger_profile.os_version.as_deref().unwrap_or("Unspecified")
            ));
        }
        if baseline_profile.gpu_fp8_native != challenger_profile.gpu_fp8_native {
            fairness_warnings.push(format!(
                "Native FP8 asymmetry: Baseline native FP8={} vs Challenger native FP8={}. FP8 diffusion/LLM presets will use fallback precision on the non-FP8 GPU.",
                if baseline_profile.gpu_fp8_native { "Yes" } else { "No" },
                if challenger_profile.gpu_fp8_native { "Yes" } else { "No" }
            ));
        }

        Ok(ComparisonReport {
            generated_at_utc: Utc::now().to_rfc3339(),
            baseline_profile,
            challenger_profile,
            rows,
            avg_llm_speedup: avg(&llm_speedups),
            avg_comfy_speedup: avg(&comfy_speedups),
            avg_gaming_speedup: avg(&gaming_speedups),
            avg_efficiency_delta_pct: avg(&eff_deltas),
            fairness_warnings,
        })
    }

    /// Opt-in helper to seed realistic paired RX 6950 XT vs RTX 4080 Super runs across all 3 modules.
    pub fn seed_demo_ab_dataset(&self) -> Result<usize, String> {
        let existing = self.list_runs()?;
        if !existing.is_empty() {
            return Ok(existing.len());
        }

        let now = Utc::now();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            for (id, module_type, name, cfg) in [
                ("LLM-Short-QA", "llm", "LLM Short QA", r#"{"modelName":"gemma-4-12b-unified","endpointType":"ollama"}"#),
                ("LLM-Code-Gen", "llm", "LLM Code Gen", r#"{"modelName":"gemma-4-12b-unified","endpointType":"ollama"}"#),
                ("LLM-RAG-Med", "llm", "LLM RAG Medium", r#"{"modelName":"gemma-4-12b-unified","endpointType":"ollama"}"#),
                ("LLM-RAG-Long", "llm", "LLM RAG Long", r#"{"modelName":"gemma-4-12b-unified","endpointType":"ollama"}"#),
                ("LLM-Reasoning", "llm", "LLM Reasoning", r#"{"modelName":"gemma-4-12b-unified","endpointType":"ollama"}"#),
                ("IMG-ZImage-Turbo-Speed", "comfyui", "ZImage Turbo Speed", r#"{"resolution":"1024x1024","steps":8}"#),
                ("IMG-FLUX3-Klein-Gen", "comfyui", "FLUX3 Klein Gen", r#"{"resolution":"1024x1024","steps":16}"#),
                ("IMG-Krea2-Turbo-Photo", "comfyui", "Krea2 Turbo Photo", r#"{"resolution":"1024x1024","steps":8}"#),
                ("IMG-QwenImage21-Text", "comfyui", "QwenImage21 Text", r#"{"resolution":"1024x1024","steps":25}"#),
            ] {
                conn.execute(
                    "INSERT OR IGNORE INTO suite_presets (id, module_type, preset_name, config_json, is_locked, is_archived, schema_version)
                     VALUES (?1, ?2, ?3, ?4, 0, 0, 1)",
                    params![id, module_type, name, cfg],
                )
                .map_err(|e| e.to_string())?;
            }
            for (id, name, cfg) in Self::built_in_native_gaming_presets() {
                if matches!(
                    id,
                    "RASTER-FUR-1440P-VK"
                        | "RASTER-FUR-4K-DX12"
                        | "RASTER-FUR-4K-FSR-VK"
                        | "RASTER-KNOT-1440P-GL"
                ) {
                    conn.execute(
                        "INSERT OR IGNORE INTO suite_presets (id, module_type, preset_name, config_json, is_locked, is_archived, schema_version)
                         VALUES (?1, 'gaming', ?2, ?3, 0, 0, 1)",
                        params![id, name, cfg.to_string()],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }
        let llm_pairs = vec![
            ("LLM-Short-QA", 58.2, 102.4, 310.0, 245.0, 145.0, 68.0),
            ("LLM-Code-Gen", 44.8, 82.1, 318.0, 260.0, 198.0, 84.0),
            ("LLM-RAG-Med", 42.3, 76.9, 325.0, 268.0, 520.0, 195.0),
            ("LLM-RAG-Long", 31.4, 62.5, 330.0, 275.0, 1680.0, 610.0),
            ("LLM-Reasoning", 24.1, 49.8, 335.0, 282.0, 220.0, 96.0),
        ];
        let mut created = 0;

        for (preset_id, a_tps, b_tps, a_w, b_w, a_ttft, b_ttft) in llm_pairs {
            for (profile_id, tps, w, ttft, backend) in [
                ("card-a-rx6950xt", a_tps, a_w, a_ttft, "ROCm"),
                ("card-b-rtx4080s", b_tps, b_w, b_ttft, "CUDA"),
            ] {
                for iter in 1..=3 {
                    let jitter = if iter == 1 { -0.01 } else if iter == 2 { 0.0 } else { 0.012 };
                    let run_id = Uuid::new_v4().to_string();
                    let ts = (now - chrono::Duration::minutes(20 - iter * 2)).to_rfc3339();
                    self.insert_run(&BenchmarkRun {
                        id: run_id.clone(),
                        profile_id: profile_id.to_string(),
                        preset_id: preset_id.to_string(),
                        status: RunStatus::Completed,
                        is_warmup: false,
                        iteration_index: iter,
                        started_at_utc: ts.clone(),
                        ended_at_utc: Some(ts),
                        idle_power_w: Some(if profile_id.contains("4080") { 24.0 } else { 38.0 }),
                        idle_temp_c: Some(41.0),
                        error_message: None,
                    })?;
                    self.insert_llm_sample(&LlmSample {
                        id: 0,
                        run_id: run_id.clone(),
                        endpoint_type: "ollama".to_string(),
                        model_name: "gemma-4-12b-unified".to_string(),
                        quant_label: "UD-Q4_K_XL".to_string(),
                        backend_tag: backend.to_string(),
                        prompt_tokens: 400,
                        output_tokens: 256,
                        ttft_ms: ttft * (1.0 + jitter),
                        tpot_mean_ms: 1000.0 / (tps * (1.0 + jitter)),
                        tpot_p95_ms: 1000.0 / (tps * (1.0 + jitter)) * 1.18,
                        prefill_tps: tps * 8.5,
                        decode_tps: tps * (1.0 + jitter),
                        cold_load_ms: Some(if iter == 1 { 2450.0 } else { 12.0 }),
                        total_ms: ttft + 256000.0 / tps,
                        peak_vram_mb: 9820.0,
                        ram_spillover_flag: preset_id == "LLM-Dense-Ceiling",
                        output_sha256: "e3b0c44298fc1c149afbf4c8996fb924".to_string(),
                    })?;
                    for tick in 0..8 {
                        self.insert_telemetry_sample(
                            &run_id,
                            &TelemetrySample {
                                id: 0,
                                run_id: Some(run_id.clone()),
                                elapsed_ms: tick * 500,
                                timestamp_utc: Utc::now().to_rfc3339(),
                                provider: "demo".to_string(),
                                gpu_temp_c: 58.0 + tick as f64 * 1.6,
                                hotspot_temp_c: 72.0 + tick as f64 * 2.1,
                                mem_temp_c: Some(70.0 + tick as f64 * 1.4),
                                power_w: w * (0.94 + tick as f64 * 0.01),
                                core_clock_mhz: if backend == "CUDA" { 2685.0 } else { 2490.0 },
                                mem_clock_mhz: if backend == "CUDA" { 1438.0 } else { 2250.0 },
                                fan_rpm: Some(1550 + tick * 35),
                                fan_pct: Some(52.0 + tick as f64 * 1.5),
                                gpu_util_pct: 98.0,
                                vram_used_mb: 9820.0,
                                cpu_temp_c: Some(54.0),
                                cpu_power_w: Some(48.0),
                                cpu_util_pct: Some(18.0),
                                ram_used_gb: Some(14.2),
                                throttle_flags: 0,
                            },
                        )?;
                    }
                    created += 1;
                }
            }
        }

        let comfy_pairs = vec![
            ("IMG-ZImage-Turbo-Speed", 9.8, 4.9, 0.84, 0.36, 1024, 8, "Euler", 104729),
            ("IMG-FLUX3-Klein-Gen", 19.4, 8.2, 1.72, 0.62, 1024, 16, "FlowMatchEuler", 208391),
            ("IMG-Krea2-Turbo-Photo", 26.8, 9.4, 2.41, 0.71, 1024, 8, "DPM++ 2M", 309142),
            ("IMG-QwenImage21-Text", 38.5, 16.7, 3.45, 1.24, 1024, 25, "DPM++ 2M Karras", 412887),
        ];

        for (preset_id, a_s, b_s, a_wh, b_wh, _res, steps, sampler, seed) in comfy_pairs {
            for (profile_id, wall_s, wh) in [
                ("card-a-rx6950xt", a_s, a_wh),
                ("card-b-rtx4080s", b_s, b_wh),
            ] {
                for iter in 1..=3 {
                    let jitter = (iter - 2) as f64 * 0.015;
                    let run_id = Uuid::new_v4().to_string();
                    let ts = (now - chrono::Duration::minutes(12)).to_rfc3339();
                    self.insert_run(&BenchmarkRun {
                        id: run_id.clone(),
                        profile_id: profile_id.to_string(),
                        preset_id: preset_id.to_string(),
                        status: RunStatus::Completed,
                        is_warmup: false,
                        iteration_index: iter,
                        started_at_utc: ts.clone(),
                        ended_at_utc: Some(ts),
                        idle_power_w: Some(30.0),
                        idle_temp_c: Some(42.0),
                        error_message: None,
                    })?;
                    self.insert_comfyui_sample(&ComfyUiSample {
                        id: 0,
                        run_id,
                        endpoint_url: "http://127.0.0.1:8188".to_string(),
                        prompt_id: format!("demo-{preset_id}-{iter}"),
                        workflow_hash: "sha256:9f86d081884c7d65".to_string(),
                        resolution: "1024x1024".to_string(),
                        batch_size: 1,
                        steps,
                        cfg: 3.5,
                        sampler: sampler.to_string(),
                        seed,
                        wall_time_s: wall_s * (1.0 + jitter),
                        sampling_time_s: wall_s * 0.88 * (1.0 + jitter),
                        avg_s_per_it: wall_s * 0.88 / steps as f64,
                        cold_load_s: Some(if iter == 1 { 4.2 } else { 0.0 }),
                        peak_vram_mb: 12100.0,
                        energy_wh: wh * (1.0 + jitter),
                        ssim_score: Some(if profile_id.contains("4080") { 0.942 } else { 1.0 }),
                        artifact_path: None,
                    })?;
                    created += 1;
                }
            }
        }

        let gaming_pairs = vec![
            ("RASTER-FUR-1440P-VK", "Fur Torus", "fur_torus", "Vulkan", "2560x1440", "2560x1440", "Native (100%)", 4i64, 118.4, 174.2, 325.0, 272.0),
            ("RASTER-FUR-4K-DX12", "Fur Torus", "fur_torus", "DirectX 12", "3840x2160", "3840x2160", "Native (100%)", 1, 54.2, 92.5, 335.0, 285.0),
            ("RASTER-FUR-4K-FSR-VK", "Fur Torus", "fur_torus", "Vulkan", "2572x1448", "3840x2160", "FSR1 (EASU+RCAS) · 67%", 1, 88.1, 142.7, 322.0, 268.0),
            ("RASTER-KNOT-1440P-GL", "Tessellated Knot", "geometry_knot", "OpenGL", "2560x1440", "2560x1440", "Native (100%)", 4, 162.0, 238.0, 285.0, 232.0),
        ];

        for (preset_id, title, scene_id, api, render_res, res, upscaler, msaa, a_fps, b_fps, a_w, b_w) in gaming_pairs {
            for (profile_id, fps, w) in [
                ("card-a-rx6950xt", a_fps, a_w),
                ("card-b-rtx4080s", b_fps, b_w),
            ] {
                for iter in 1..=3 {
                    let jitter = (iter - 2) as f64 * 0.01;
                    let f = fps * (1.0 + jitter);
                    let run_id = Uuid::new_v4().to_string();
                    let ts = (now - chrono::Duration::minutes(5)).to_rfc3339();
                    self.insert_run(&BenchmarkRun {
                        id: run_id.clone(),
                        profile_id: profile_id.to_string(),
                        preset_id: preset_id.to_string(),
                        status: RunStatus::Completed,
                        is_warmup: false,
                        iteration_index: iter,
                        started_at_utc: ts.clone(),
                        ended_at_utc: Some(ts),
                        idle_power_w: Some(32.0),
                        idle_temp_c: Some(43.0),
                        error_message: None,
                    })?;
                    self.insert_gaming_capture(&GamingCapture {
                        id: 0,
                        run_id,
                        game_title: title.to_string(),
                        api: api.to_string(),
                        resolution: res.to_string(),
                        preset_label: "High".to_string(),
                        upscaler_mode: upscaler.to_string(),
                        rt_enabled: false,
                        capture_mode: "automated".to_string(),
                        duration_s: 20.0,
                        frame_count: (f * 20.0) as i64,
                        avg_fps: f,
                        low_1pct_fps: f * 0.78,
                        low_01pct_fps: f * 0.64,
                        p50_ms: 1000.0 / f,
                        p95_ms: 1000.0 / (f * 0.88),
                        p99_ms: 1000.0 / (f * 0.78),
                        p999_ms: 1000.0 / (f * 0.64),
                        gpu_busy_pct: 96.4,
                        stutter_count: if profile_id.contains("4080") { 0 } else { 1 },
                        avg_power_w: w,
                        fps_per_watt: f / w,
                        raw_csv_path: format!("demo/{preset_id}_{profile_id}.csv"),
                        scene_id: Some(scene_id.to_string()),
                        adapter_name: Some(if profile_id.contains("4080") {
                            "NVIDIA GeForce RTX 4080 Super".to_string()
                        } else {
                            "AMD Radeon RX 6950 XT".to_string()
                        }),
                        render_resolution: Some(render_res.to_string()),
                        msaa_samples: Some(msaa),
                        vsync_enabled: Some(false),
                    })?;
                    created += 1;
                }
            }
        }

        Ok(created)
    }

    pub fn get_settings(&self) -> Result<AppSettings, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'default'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match raw {
            Some(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let json_str = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES ('default', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json_str],
        )
        .map_err(|e| e.to_string())?;
        Ok(settings.clone())
    }

    pub fn list_preswap_steps(&self) -> Result<Vec<PreswapStep>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let mut stmt = conn
            .prepare("SELECT id, title, description, completed FROM preswap_checklist ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PreswapStep {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    completed: r.get::<_, i64>(3)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn toggle_preswap_step(&self, id: i64, completed: bool) -> Result<Vec<PreswapStep>, String> {
        {
            let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
            conn.execute(
                "UPDATE preswap_checklist SET completed = ?1 WHERE id = ?2",
                params![if completed { 1 } else { 0 }, id],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_preswap_steps()
    }

    pub fn diagnostics(&self) -> Result<DbDiagnostics, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let count = |table: &str| -> Result<i64, String> {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .map_err(|e| e.to_string())
        };
        Ok(DbDiagnostics {
            db_path: self.db_path.to_string_lossy().to_string(),
            journal_mode,
            profiles_count: count("hardware_profiles")?,
            presets_count: count("suite_presets")?,
            runs_count: count("benchmark_runs")?,
            telemetry_count: count("telemetry_samples")?,
            artifacts_dir: Path::new(&self.artifacts_dir).to_string_lossy().to_string(),
            catalog_counts: CatalogCounts {
                gpus: count("catalog_gpus")?,
                cpus: count("catalog_cpus")?,
                chipsets: count("catalog_chipsets")?,
                memory_kits: count("catalog_memory")?,
                platform_options: count("catalog_platform_options")?,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile_input(label: &str) -> CreateProfileInput {
        CreateProfileInput {
            label: label.to_string(),
            gpu_vendor: "Intel".to_string(),
            gpu_name: "Intel Arc B580".to_string(),
            vram_mb: 12288,
            driver_version: "32.0.101.6559".to_string(),
            vbios: None,
            cpu_name: "Intel Core Ultra 7 265K".to_string(),
            ram_gb: 64,
            rebar_enabled: true,
            hags_enabled: true,
            monitor_config_json: r#"{"primary":"2560x1440@165Hz SDR","hdrEnabled":false,"vrrMode":"Adaptive Sync"}"#.to_string(),
            ambient_temp_c: Some(21.5),
            notes: Some("Battlemage validation rig".to_string()),
            gpu_catalog_id: Some("intel-arc-b580".to_string()),
            gpu_architecture: Some("Battlemage".to_string()),
            gpu_memory_type: Some("GDDR6".to_string()),
            gpu_memory_bus_bit: Some(192),
            gpu_memory_bandwidth_gbps: Some(456.0),
            gpu_pcie_interface: Some("PCIe 4.0 x8".to_string()),
            gpu_tdp_w: Some(190),
            gpu_fp8_native: false,
            cpu_catalog_id: Some("intel-u7-265k".to_string()),
            cpu_vendor: Some("Intel".to_string()),
            cpu_architecture: Some("Arrow Lake".to_string()),
            cpu_socket: Some("LGA1851".to_string()),
            cpu_cores: Some(20),
            cpu_threads: Some(20),
            chipset_id: Some("intel-z890".to_string()),
            chipset_name: Some("Intel Z890".to_string()),
            motherboard_model: Some("Z890 Pro ATX".to_string()),
            bios_version: Some("1004".to_string()),
            ram_catalog_id: Some("cudimm-8000-cl38".to_string()),
            ram_type: Some("DDR5 CUDIMM".to_string()),
            ram_speed_mts: Some(8000),
            ram_timings: Some("38-48-48-128".to_string()),
            ram_channels: Some("Dual Channel (2 DIMMs)".to_string()),
            ram_ecc: false,
            storage_spec: Some("PCIe 5.0 x4 NVMe SSD".to_string()),
            psu_spec: Some("ATX 3.1 850W".to_string()),
            os_version: Some("Ubuntu 24.04 LTS".to_string()),
            power_plan: Some("performance".to_string()),
            chassis_cooling: Some("Open Test Bench".to_string()),
        }
    }

    #[test]
    fn initializes_wal_schema_and_defaults() {
        let db = Database::open_in_memory().unwrap();
        let profiles = db.list_profiles().unwrap();
        assert_eq!(profiles.len(), 0);
        let presets = db.list_presets().unwrap();
        assert_eq!(presets.len(), 7);
        assert!(presets.iter().all(|p| p.module_type == ModuleType::Gaming));
        assert_eq!(
            presets.iter().filter(|p| p.id.starts_with("RASTER-")).count(),
            6
        );
        assert!(presets.iter().any(|p| p.id == "IMPORT-GAME-CSV"));
        assert_eq!(db.list_preswap_steps().unwrap().len(), 7);
    }

    #[test]
    fn migrates_legacy_gaming_captures_table_and_cleans_placeholder_presets() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE gaming_captures (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL,
                game_title TEXT NOT NULL,
                api TEXT NOT NULL,
                resolution TEXT NOT NULL,
                preset_label TEXT NOT NULL,
                upscaler_mode TEXT NOT NULL,
                rt_enabled INTEGER NOT NULL,
                capture_mode TEXT CHECK(capture_mode IN ('automated', 'hotkey', 'imported')) NOT NULL,
                duration_s REAL NOT NULL,
                frame_count INTEGER NOT NULL,
                avg_fps REAL NOT NULL,
                low_1pct_fps REAL NOT NULL,
                low_01pct_fps REAL NOT NULL,
                p50_ms REAL NOT NULL,
                p95_ms REAL NOT NULL,
                p99_ms REAL NOT NULL,
                p999_ms REAL NOT NULL,
                gpu_busy_pct REAL NOT NULL,
                stutter_count INTEGER NOT NULL,
                avg_power_w REAL NOT NULL,
                fps_per_watt REAL NOT NULL,
                raw_csv_path TEXT NOT NULL
            );",
        )
        .unwrap();

        Database::migrate_gaming_captures(&conn).unwrap();
        // Second pass must remain idempotent
        Database::migrate_gaming_captures(&conn).unwrap();

        let mut stmt = conn.prepare("PRAGMA table_info(gaming_captures)").unwrap();
        let cols: std::collections::HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for expected in ["scene_id", "adapter_name", "render_resolution", "msaa_samples", "vsync_enabled"] {
            assert!(cols.contains(expected), "missing migrated column {expected}");
        }

        let db = Database::open_in_memory().unwrap();
        {
            let c = db.conn.lock().unwrap();
            c.execute(
                "INSERT INTO suite_presets (id, module_type, preset_name, config_json, is_locked, schema_version)
                 VALUES ('GAME-POE2-4K', 'gaming', 'Legacy', '{}', 0, 1)",
                [],
            )
            .unwrap();
        }
        db.seed_defaults().unwrap();
        assert!(db.get_preset("GAME-POE2-4K").is_err());

        let profile = db.create_profile(sample_profile_input("Native Test Rig")).unwrap();
        let now = Utc::now().to_rfc3339();
        db.insert_run(&BenchmarkRun {
            id: "run-native-1".into(),
            profile_id: profile.id,
            preset_id: "RASTER-FUR-1440P-VK".into(),
            status: RunStatus::Completed,
            is_warmup: false,
            iteration_index: 1,
            started_at_utc: now.clone(),
            ended_at_utc: Some(now),
            idle_power_w: Some(25.0),
            idle_temp_c: Some(40.0),
            error_message: None,
        })
        .unwrap();
        db.insert_gaming_capture(&GamingCapture {
            id: 0,
            run_id: "run-native-1".into(),
            game_title: "Fur Torus".into(),
            api: "Vulkan".into(),
            resolution: "2560x1440".into(),
            preset_label: "High".into(),
            upscaler_mode: "FSR1 (EASU+RCAS) · 67%".into(),
            rt_enabled: false,
            capture_mode: "automated".into(),
            duration_s: 20.0,
            frame_count: 2400,
            avg_fps: 120.0,
            low_1pct_fps: 96.0,
            low_01pct_fps: 80.0,
            p50_ms: 8.33,
            p95_ms: 9.8,
            p99_ms: 10.4,
            p999_ms: 12.5,
            gpu_busy_pct: 95.5,
            stutter_count: 0,
            avg_power_w: 250.0,
            fps_per_watt: 0.48,
            raw_csv_path: "test/presentmon_capture.csv".into(),
            scene_id: Some("fur_torus".into()),
            adapter_name: Some("Test Vulkan GPU".into()),
            render_resolution: Some("1716x964".into()),
            msaa_samples: Some(4),
            vsync_enabled: Some(false),
        })
        .unwrap();
        let detail = db.get_run_detail("run-native-1").unwrap();
        assert_eq!(detail.gaming_captures.len(), 1);
        let cap = &detail.gaming_captures[0];
        assert_eq!(cap.scene_id.as_deref(), Some("fur_torus"));
        assert_eq!(cap.adapter_name.as_deref(), Some("Test Vulkan GPU"));
        assert_eq!(cap.render_resolution.as_deref(), Some("1716x964"));
        assert_eq!(cap.msaa_samples, Some(4));
        assert_eq!(cap.vsync_enabled, Some(false));
    }

    #[test]
    fn seeds_hardware_catalog_and_reports_diagnostics() {
        let db = Database::open_in_memory().unwrap();
        let cat = db.get_hardware_catalog().unwrap();
        assert!(cat.gpus.len() >= 65);
        assert!(cat.cpus.len() >= 40);
        assert!(cat.chipsets.len() >= 20);
        assert!(cat.memory_kits.len() >= 25);
        assert!(!cat.platform_options.storage.is_empty());
        assert!(!cat.platform_options.ram_capacities_gb.is_empty());

        let diag = db.diagnostics().unwrap();
        assert_eq!(diag.catalog_counts.gpus as usize, cat.gpus.len());
        assert_eq!(diag.catalog_counts.cpus as usize, cat.cpus.len());
        assert_eq!(diag.catalog_counts.chipsets as usize, cat.chipsets.len());
        assert_eq!(diag.catalog_counts.memory_kits as usize, cat.memory_kits.len());
    }

    #[test]
    fn supports_profile_crud_and_guards_delete_when_runs_exist() {
        let db = Database::open_in_memory().unwrap();
        let created = db.create_profile(sample_profile_input("Rig C — Arc B580")).unwrap();
        assert_eq!(created.chipset_name.as_deref(), Some("Intel Z890"));
        assert_eq!(created.ram_speed_mts, Some(8000));

        let mut edit = sample_profile_input("Rig C — Arc B580 (Updated)");
        edit.ram_gb = 96;
        edit.ram_ecc = true;
        let updated = db.update_profile(&created.id, edit).unwrap();
        assert_eq!(updated.label, "Rig C — Arc B580 (Updated)");
        assert_eq!(updated.ram_gb, 96);
        assert!(updated.ram_ecc);

        let preset = db
            .create_preset(ModuleType::Llm, "Delete Guard LLM", r#"{"modelName":"test"}"#)
            .unwrap();
        let now = Utc::now().to_rfc3339();
        db.insert_run(&BenchmarkRun {
            id: "run-delete-guard".into(),
            profile_id: created.id.clone(),
            preset_id: preset.id,
            status: RunStatus::Completed,
            is_warmup: false,
            iteration_index: 1,
            started_at_utc: now.clone(),
            ended_at_utc: Some(now),
            idle_power_w: Some(25.0),
            idle_temp_c: Some(40.0),
            error_message: None,
        })
        .unwrap();
        assert!(db.delete_profile(&created.id).is_err());

        let unreferenced = db.create_profile(sample_profile_input("Temp Rig")).unwrap();
        assert!(db.delete_profile(&unreferenced.id).is_ok());
        assert!(db.get_profile(&unreferenced.id).is_err());
    }

    #[test]
    fn migrates_legacy_15_column_hardware_profiles_table() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE hardware_profiles (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                gpu_vendor TEXT NOT NULL,
                gpu_name TEXT NOT NULL,
                vram_mb INTEGER NOT NULL,
                driver_version TEXT NOT NULL,
                vbios TEXT,
                cpu_name TEXT NOT NULL,
                ram_gb INTEGER NOT NULL,
                rebar_enabled INTEGER NOT NULL,
                hags_enabled INTEGER NOT NULL,
                monitor_config_json TEXT NOT NULL,
                ambient_temp_c REAL,
                notes TEXT,
                created_at TEXT NOT NULL
            );
            INSERT INTO hardware_profiles VALUES (
                'legacy-1', 'Legacy Rig', 'NVIDIA', 'RTX 3090', 24576, '560.94', NULL,
                'Ryzen 9 5950X', 64, 1, 1, '{}', 22.0, NULL, '2025-01-01T00:00:00Z'
            );",
        )
        .unwrap();

        Database::migrate_hardware_profiles(&conn).unwrap();
        // Second pass must remain idempotent
        Database::migrate_hardware_profiles(&conn).unwrap();

        let (fp8, ecc, chipset): (i64, i64, Option<String>) = conn
            .query_row(
                "SELECT gpu_fp8_native, ram_ecc, chipset_name FROM hardware_profiles WHERE id = 'legacy-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(fp8, 0);
        assert_eq!(ecc, 0);
        assert!(chipset.is_none());
    }

    #[test]
    fn enforces_preset_lock_after_completed_run() {
        let db = Database::open_in_memory().unwrap();
        let profile = db.create_profile(sample_profile_input("Lock Test Rig")).unwrap();
        let created_preset = db
            .create_preset(ModuleType::Llm, "Lock Test LLM", r#"{"modelName":"test"}"#)
            .unwrap();
        let now = Utc::now().to_rfc3339();
        db.insert_run(&BenchmarkRun {
            id: "run-lock-test".into(),
            profile_id: profile.id,
            preset_id: created_preset.id.clone(),
            status: RunStatus::Completed,
            is_warmup: false,
            iteration_index: 1,
            started_at_utc: now.clone(),
            ended_at_utc: Some(now),
            idle_power_w: Some(38.0),
            idle_temp_c: Some(42.0),
            error_message: None,
        })
        .unwrap();

        let preset = db.get_preset(&created_preset.id).unwrap();
        assert!(preset.is_locked);
        assert!(db.update_preset_config(&created_preset.id, "{}").is_err());

        // Deleting the last completed run must unlock the preset so it can be edited or removed.
        db.delete_run("run-lock-test").unwrap();
        let unlocked = db.get_preset(&created_preset.id).unwrap();
        assert!(!unlocked.is_locked);
        assert!(db.delete_preset(&created_preset.id).is_ok());
    }

    #[test]
    fn reconciles_stale_preset_locks_on_startup() {
        let db = Database::open_in_memory().unwrap();
        let created_preset = db
            .create_preset(ModuleType::Llm, "Stale Lock LLM", r#"{"modelName":"test"}"#)
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE suite_presets SET is_locked = 1 WHERE id = ?1",
                params![created_preset.id],
            )
            .unwrap();
        }
        assert!(db.get_preset(&created_preset.id).unwrap().is_locked);
        db.seed_defaults().unwrap();
        assert!(!db.get_preset(&created_preset.id).unwrap().is_locked);
    }

    #[test]
    fn seeds_and_builds_ab_comparison_report_with_dynamic_parity_warnings() {
        let db = Database::open_in_memory().unwrap();
        let now = Utc::now().to_rfc3339();
        let conn = db.conn.lock().unwrap();
        let mon = r#"{"primary":"2560x1440@240Hz HDR","secondary":"1920x1080@144Hz SDR","hdrEnabled":true,"vrrMode":"Adaptive Sync"}"#;
        for (id, label, vendor, name, fp8) in [
            ("card-a-rx6950xt", "RX 6950 XT", "AMD", "AMD Radeon RX 6950 XT", 0),
            ("card-b-rtx4080s", "RTX 4080 Super", "NVIDIA", "NVIDIA GeForce RTX 4080 Super", 1),
        ] {
            conn.execute(
                "INSERT INTO hardware_profiles (
                    id, label, gpu_vendor, gpu_name, vram_mb, driver_version, cpu_name, ram_gb,
                    rebar_enabled, hags_enabled, monitor_config_json, created_at,
                    gpu_fp8_native, chipset_name, os_version
                 ) VALUES (?1, ?2, ?3, ?4, 16384, 'test', 'AMD Ryzen 7 9800X3D', 32, 1, 1, ?5, ?6, ?7, 'AMD X670E', 'Windows 11 Pro')",
                params![id, label, vendor, name, mon, now, fp8],
            )
            .unwrap();
        }
        drop(conn);

        let created = db.seed_demo_ab_dataset().unwrap();
        assert!(created >= 30);

        let report = db
            .build_comparison_report("card-a-rx6950xt", "card-b-rtx4080s")
            .unwrap();
        assert!(!report.rows.is_empty());
        assert!(report.avg_llm_speedup.unwrap() > 1.5);
        assert!(report.avg_comfy_speedup.unwrap() > 1.5);
        assert!(report.avg_gaming_speedup.unwrap() > 1.2);
        assert!(report.fairness_warnings.iter().any(|w| w.contains("Native FP8 asymmetry")));

        let mut mismatched = sample_profile_input("Intel Rig");
        mismatched.rebar_enabled = false;
        let intel = db.create_profile(mismatched).unwrap();
        let cross = db
            .build_comparison_report("card-a-rx6950xt", &intel.id)
            .unwrap();
        assert!(cross.fairness_warnings.iter().any(|w| w.contains("Platform CPU mismatch")));
        assert!(cross.fairness_warnings.iter().any(|w| w.contains("Platform chipset mismatch")));
        assert!(cross.fairness_warnings.iter().any(|w| w.contains("System RAM mismatch")));
        assert!(cross.fairness_warnings.iter().any(|w| w.contains("Resizable BAR mismatch")));
        assert!(cross.fairness_warnings.iter().any(|w| w.contains("OS mismatch")));
    }

    #[test]
    fn derives_gaming_comparison_backend_labels_from_actual_captures() {
        let db = Database::open_in_memory().unwrap();
        let a = db.create_profile(sample_profile_input("Card A")).unwrap();
        let b = db.create_profile(sample_profile_input("Card B")).unwrap();
        let now = Utc::now().to_rfc3339();

        let insert = |run_id: &str, profile_id: &str, api: &str, fps: f64| {
            db.insert_run(&BenchmarkRun {
                id: run_id.into(),
                profile_id: profile_id.into(),
                preset_id: "RASTER-PBR-1080P-AUTO".into(),
                status: RunStatus::Completed,
                is_warmup: false,
                iteration_index: 1,
                started_at_utc: now.clone(),
                ended_at_utc: Some(now.clone()),
                idle_power_w: Some(25.0),
                idle_temp_c: Some(40.0),
                error_message: None,
            })
            .unwrap();
            db.insert_gaming_capture(&GamingCapture {
                id: 0,
                run_id: run_id.into(),
                game_title: "PBR Monolith Array".into(),
                api: api.into(),
                resolution: "1920x1080".into(),
                preset_label: "High".into(),
                upscaler_mode: "Native (100%)".into(),
                rt_enabled: false,
                capture_mode: "automated".into(),
                duration_s: 20.0,
                frame_count: 2000,
                avg_fps: fps,
                low_1pct_fps: fps * 0.8,
                low_01pct_fps: fps * 0.7,
                p50_ms: 1000.0 / fps,
                p95_ms: 1000.0 / (fps * 0.9),
                p99_ms: 1000.0 / (fps * 0.8),
                p999_ms: 1000.0 / (fps * 0.7),
                gpu_busy_pct: 95.0,
                stutter_count: 0,
                avg_power_w: 200.0,
                fps_per_watt: fps / 200.0,
                raw_csv_path: "test.csv".into(),
                scene_id: Some("pbr_grid".into()),
                adapter_name: Some("Test GPU".into()),
                render_resolution: Some("1920x1080".into()),
                msaa_samples: Some(4),
                vsync_enabled: Some(false),
            })
            .unwrap();
        };

        insert("auto-a-1", &a.id, "DirectX 12", 100.0);
        insert("auto-b-1", &b.id, "DirectX 12", 120.0);
        insert("auto-b-2", &b.id, "Vulkan", 130.0);

        let report = db.build_comparison_report(&a.id, &b.id).unwrap();
        let row = report
            .rows
            .iter()
            .find(|r| r.preset_id == "RASTER-PBR-1080P-AUTO")
            .expect("comparison row for RASTER-PBR-1080P-AUTO");
        assert_eq!(row.baseline_backend, "DirectX 12");
        assert_eq!(row.challenger_backend, "Mixed (DirectX 12 / Vulkan)");
        assert_eq!(row.baseline_low_1pct_fps, Some(80.0));
        assert_eq!(row.challenger_low_1pct_fps, Some(100.0));

        let list = db.list_runs().unwrap();
        let g_run = list.iter().find(|r| r.id == "auto-a-1").unwrap();
        assert_eq!(g_run.low_1pct_fps, Some(80.0));
    }

    #[test]
    fn seed_demo_ab_dataset_restores_deleted_gaming_preset() {
        let db = Database::open_in_memory().unwrap();
        db.delete_preset("RASTER-FUR-1440P-VK").unwrap();
        assert!(db.get_preset("RASTER-FUR-1440P-VK").is_err());

        let now = Utc::now().to_rfc3339();
        {
            let conn = db.conn.lock().unwrap();
            for (id, label) in [
                ("card-a-rx6950xt", "RX 6950 XT"),
                ("card-b-rtx4080s", "RTX 4080 Super"),
            ] {
                conn.execute(
                    "INSERT INTO hardware_profiles (
                        id, label, gpu_vendor, gpu_name, vram_mb, driver_version, cpu_name, ram_gb,
                        rebar_enabled, hags_enabled, monitor_config_json, created_at
                     ) VALUES (?1, ?2, 'AMD', 'GPU', 16384, 'test', 'CPU', 32, 1, 1, '{}', ?3)",
                    params![id, label, now],
                )
                .unwrap();
            }
        }
        let created = db.seed_demo_ab_dataset().unwrap();
        assert!(created >= 30);
        assert!(db.get_preset("RASTER-FUR-1440P-VK").is_ok());
    }
}
