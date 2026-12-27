use crate::models::{
    AppSettings, BenchmarkRun, ComfyUiSample, ComparisonReport, CreateProfileInput, DbDiagnostics,
    GamingCapture, HardwareProfile, LlmSample, ModuleType, PresetComparisonRow, PreswapStep,
    RunDetail, RunListItem, RunStatus, SuitePreset, TelemetrySample,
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
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS suite_presets (
                id TEXT PRIMARY KEY,
                module_type TEXT CHECK(module_type IN ('llm', 'comfyui', 'gaming')) NOT NULL,
                preset_name TEXT NOT NULL,
                config_json TEXT NOT NULL,
                is_locked INTEGER DEFAULT 0 NOT NULL,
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
        .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))
    }

    fn seed_defaults(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;

        let profile_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM hardware_profiles", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;

        if profile_count == 0 {
            let monitor_json = json!({
                "primary": "3840x2160@144Hz HDR",
                "secondary": "2560x1440@144Hz SDR",
                "hdrEnabled": true,
                "vrrMode": "FreeSync / G-Sync Compatible"
            })
            .to_string();
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO hardware_profiles (id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb, rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    "card-a-rx6950xt",
                    "Card A — RX 6950 XT",
                    "AMD",
                    "XFX Speedster MERC 319 AMD Radeon RX 6950 XT",
                    16384,
                    "Adrenalin 24.9.1",
                    "020.004.000.015",
                    "Workstation Host CPU (PCIe 4.0 x16)",
                    32,
                    1,
                    1,
                    monitor_json,
                    22.5,
                    "Baseline RDNA 2 16 GB GDDR6 profile prior to swap.",
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            conn.execute(
                "INSERT INTO hardware_profiles (id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb, rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    "card-b-rtx4080s",
                    "Card B — RTX 4080 Super",
                    "NVIDIA",
                    "Zotac NVIDIA GeForce RTX 4080 Super",
                    16384,
                    "Game Ready / Studio 572.x",
                    "95.03.44.00.89",
                    "Workstation Host CPU (PCIe 4.0 x16)",
                    32,
                    1,
                    1,
                    monitor_json,
                    22.5,
                    "Challenger Ada Lovelace 16 GB GDDR6X profile (native FP8 Tensor Cores).",
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        let preset_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM suite_presets", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;

        if preset_count == 0 {
            let llm_presets = vec![
                (
                    "LLM-Short-QA",
                    "Short QA — Baseline Latency",
                    json!({
                        "category": "Baseline Latency",
                        "targetInputTokens": 100,
                        "maxTokens": 256,
                        "temperature": 0.0,
                        "seed": 42,
                        "numCtx": 2048,
                        "modelMatrixId": "LLM-Fast-Dense",
                        "modelName": "gemma-4-12b-unified",
                        "quantLabel": "UD-Q4_K_XL",
                        "endpointType": "ollama",
                        "prompt": "Explain in concise technical bullet points how PCIe 4.0 x16 bandwidth interacts with VRAM capacity when running quantized 12B language models locally."
                    }),
                ),
                (
                    "LLM-Code-Gen",
                    "Code Gen — Synthetic Throughput",
                    json!({
                        "category": "Synthetic Throughput",
                        "targetInputTokens": 400,
                        "maxTokens": 768,
                        "temperature": 0.0,
                        "seed": 42,
                        "numCtx": 4096,
                        "modelMatrixId": "LLM-MoE-Primary",
                        "modelName": "gemma-4-26b-a4b-moe",
                        "quantLabel": "UD-Q4_K_XL",
                        "endpointType": "ollama",
                        "prompt": "Write a complete Rust module implementing a lock-free ring buffer with unit tests for 500ms telemetry sampling, documenting memory ordering invariants clearly."
                    }),
                ),
                (
                    "LLM-RAG-Med",
                    "RAG Medium — Prefill Stress (4K)",
                    json!({
                        "category": "Prefill Stress (4K)",
                        "targetInputTokens": 2048,
                        "maxTokens": 256,
                        "temperature": 0.0,
                        "seed": 42,
                        "numCtx": 4096,
                        "modelMatrixId": "LLM-MoE-Primary",
                        "modelName": "gemma-4-26b-a4b-moe",
                        "quantLabel": "UD-Q4_K_XL",
                        "endpointType": "openai",
                        "prompt": "Summarize key architectural trade-offs across the provided hardware telemetry specification excerpts focusing on TTFT, prefill bandwidth, and thermal equilibrium."
                    }),
                ),
                (
                    "LLM-RAG-Long",
                    "RAG Long — Context Scaling (8K)",
                    json!({
                        "category": "Context Scaling (8K)",
                        "targetInputTokens": 8192,
                        "maxTokens": 256,
                        "temperature": 0.0,
                        "seed": 42,
                        "numCtx": 8192,
                        "modelMatrixId": "LLM-MoE-Large",
                        "modelName": "qwen4-35b-a3b",
                        "quantLabel": "UD-Q4_K_XL",
                        "endpointType": "openai",
                        "prompt": "Analyze the 8K-token benchmark trace excerpt and identify any KV-cache eviction events, PCIe spillover penalties, or clock throttling anomalies."
                    }),
                ),
                (
                    "LLM-Reasoning",
                    "Reasoning — Power/Thermal Soak",
                    json!({
                        "category": "Power/Thermal Soak",
                        "targetInputTokens": 300,
                        "maxTokens": 1024,
                        "temperature": 0.0,
                        "seed": 42,
                        "numCtx": 4096,
                        "modelMatrixId": "LLM-Dense-Ceiling",
                        "modelName": "qwen-3.8-27b-dense",
                        "quantLabel": "UD-Q4_K_M",
                        "endpointType": "ollama",
                        "prompt": "Derive the electro-thermal energy budget of sustained decode loops comparing GDDR6 vs GDDR6X memory subsystems under 16 GB VRAM saturation and partial DDR5 spillover."
                    }),
                ),
            ];

            for (id, name, cfg) in llm_presets {
                conn.execute(
                    "INSERT INTO suite_presets (id, module_type, preset_name, config_json, is_locked, schema_version) VALUES (?1, 'llm', ?2, ?3, 0, 1)",
                    params![id, name, cfg.to_string()],
                )
                .map_err(|e| e.to_string())?;
            }

            let comfy_presets = vec![
                (
                    "IMG-ZImage-Turbo-Speed",
                    "Z-Image Turbo (6B INT8)",
                    json!({
                        "baseModel": "Z-Image Turbo (6B, Apache 2.0)",
                        "precision": "INT8",
                        "vramEstimateGb": 6.2,
                        "resolution": "1024x1024",
                        "steps": 8,
                        "cfg": 1.0,
                        "sampler": "Euler",
                        "scheduler": "Normal",
                        "seed": 104729,
                        "batchSize": 1,
                        "intent": "High-speed low-step latency and images/minute baseline.",
                        "workflow": { "prompt": { "3": { "class_type": "KSampler", "inputs": { "seed": 104729, "steps": 8, "cfg": 1.0, "sampler_name": "euler" } } } }
                    }),
                ),
                (
                    "IMG-FLUX3-Klein-Gen",
                    "FLUX 3 Image Klein (5.6B INT8)",
                    json!({
                        "baseModel": "FLUX 3 Image Klein (5.6B, Oct 2026)",
                        "precision": "INT8",
                        "vramEstimateGb": 8.0,
                        "resolution": "1024x1024",
                        "steps": 16,
                        "cfg": 3.5,
                        "sampler": "FlowMatchEuler",
                        "scheduler": "Simple",
                        "seed": 208391,
                        "batchSize": 1,
                        "intent": "Modern unified text-to-image + editing architecture parity.",
                        "workflow": { "prompt": { "3": { "class_type": "KSampler", "inputs": { "seed": 208391, "steps": 16, "cfg": 3.5, "sampler_name": "flow_match_euler" } } } }
                    }),
                ),
                (
                    "IMG-Krea2-Turbo-Photo",
                    "Krea 2 Turbo (12B DiT FP8)",
                    json!({
                        "baseModel": "Krea 2 Turbo (12B DiT)",
                        "precision": "FP8",
                        "vramEstimateGb": 12.6,
                        "resolution": "1024x1024",
                        "steps": 8,
                        "cfg": 2.0,
                        "sampler": "DPM++ 2M",
                        "scheduler": "Normal",
                        "seed": 309142,
                        "batchSize": 1,
                        "intent": "Near-ceiling 16 GB VRAM capacity stress; RDNA 2 lacks native FP8.",
                        "workflow": { "prompt": { "3": { "class_type": "KSampler", "inputs": { "seed": 309142, "steps": 8, "cfg": 2.0, "sampler_name": "dpmpp_2m" } } } }
                    }),
                ),
                (
                    "IMG-QwenImage21-Text",
                    "Qwen-Image-2.1 (7B+8B INT8)",
                    json!({
                        "baseModel": "Qwen-Image-2.1 / Turbo",
                        "precision": "INT8",
                        "vramEstimateGb": 11.5,
                        "resolution": "1024x1024",
                        "steps": 25,
                        "cfg": 4.0,
                        "sampler": "DPM++ 2M Karras",
                        "scheduler": "Karras",
                        "seed": 412887,
                        "batchSize": 1,
                        "intent": "Multimodal text-encoder overhead and signage/typography clarity.",
                        "workflow": { "prompt": { "3": { "class_type": "KSampler", "inputs": { "seed": 412887, "steps": 25, "cfg": 4.0, "sampler_name": "dpmpp_2m_karras" } } } }
                    }),
                ),
                (
                    "IMG-HiRes-Batch-Stress",
                    "HiRes Batch Stress (B4)",
                    json!({
                        "baseModel": "Z-Image Turbo (6B INT8) / HiDream-O1-Image",
                        "precision": "INT8",
                        "vramEstimateGb": 14.2,
                        "resolution": "1024x1024",
                        "steps": 8,
                        "cfg": 1.0,
                        "sampler": "Euler",
                        "scheduler": "Normal",
                        "seed": 104729,
                        "batchSize": 4,
                        "intent": "Parallel tensor throughput, batch memory pressure, and thermal saturation.",
                        "workflow": { "prompt": { "3": { "class_type": "KSampler", "inputs": { "seed": 104729, "steps": 8, "batch_size": 4 } } } }
                    }),
                ),
                (
                    "IMG-Custom-JSON",
                    "Custom ComfyUI API Workflow",
                    json!({
                        "baseModel": "User-Defined (e.g. SDXL reference or custom DiT)",
                        "precision": "Configurable",
                        "vramEstimateGb": 0,
                        "resolution": "1024x1024",
                        "steps": 20,
                        "cfg": 5.0,
                        "sampler": "Euler",
                        "scheduler": "Normal",
                        "seed": 42,
                        "batchSize": 1,
                        "intent": "Import custom ComfyUI API JSON workflow with pinned model hash.",
                        "workflow": {}
                    }),
                ),
            ];

            for (id, name, cfg) in comfy_presets {
                conn.execute(
                    "INSERT INTO suite_presets (id, module_type, preset_name, config_json, is_locked, schema_version) VALUES (?1, 'comfyui', ?2, ?3, 0, 1)",
                    params![id, name, cfg.to_string()],
                )
                .map_err(|e| e.to_string())?;
            }

            let gaming_presets = vec![
                (
                    "GAME-POE2-4K",
                    "Path of Exile 2 — 4K Native",
                    json!({
                        "gameTitle": "Path of Exile 2",
                        "api": "DX12 / Vulkan",
                        "resolution": "3840x2160",
                        "presetLabel": "High",
                        "upscalerMode": "Native (100%)",
                        "rtEnabled": false,
                        "captureMode": "hotkey",
                        "focus": "High particle load, compute & geometry stress loop."
                    }),
                ),
                (
                    "GAME-CP2077-4K",
                    "Cyberpunk 2077 — 4K RT Ultra",
                    json!({
                        "gameTitle": "Cyberpunk 2077",
                        "api": "DirectX 12",
                        "resolution": "3840x2160",
                        "presetLabel": "Ultra",
                        "upscalerMode": "Native (isolated from FSR/DLSS)",
                        "rtEnabled": true,
                        "captureMode": "automated",
                        "focus": "AAA raster baseline vs heavy hardware BVH ray tracing."
                    }),
                ),
                (
                    "GAME-BMW-1440P",
                    "Black Myth: Wukong — 1440p UE5",
                    json!({
                        "gameTitle": "Black Myth: Wukong",
                        "api": "DirectX 12",
                        "resolution": "2560x1440",
                        "presetLabel": "Cinematic",
                        "upscalerMode": "Fixed 75%",
                        "rtEnabled": true,
                        "captureMode": "automated",
                        "focus": "UE5 Nanite geometry and Lumen hardware traversal."
                    }),
                ),
                (
                    "GAME-CS2-1440P",
                    "Counter-Strike 2 — 1440p Native",
                    json!({
                        "gameTitle": "Counter-Strike 2",
                        "api": "Vulkan / DX11",
                        "resolution": "2560x1440",
                        "presetLabel": "High",
                        "upscalerMode": "Native (100%)",
                        "rtEnabled": false,
                        "captureMode": "hotkey",
                        "focus": "High frame rate, CPU-GPU balance, frame-time latency."
                    }),
                ),
            ];

            for (id, name, cfg) in gaming_presets {
                conn.execute(
                    "INSERT INTO suite_presets (id, module_type, preset_name, config_json, is_locked, schema_version) VALUES (?1, 'gaming', ?2, ?3, 0, 1)",
                    params![id, name, cfg.to_string()],
                )
                .map_err(|e| e.to_string())?;
            }
        }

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
                (1, "Execute Baseline Runs", "Run full suite on XFX Radeon RX 6950 XT ensuring CV ≤ 3.0% across measured iterations."),
                (2, "Export and Back Up Data", "Generate HTML, CSV, and SQLite backup (benchmark_studio.db) to secondary storage."),
                (3, "Power Delivery Inspection", "Confirm dedicated 8-pin PCIe leads or ATX 3.0 native 12V-2x6 / 12VHPWR 600W cable."),
                (4, "Clean Driver Uninstallation", "Boot Windows 11 Safe Mode and run DDU ('Clean and shutdown for new graphics card')."),
                (5, "Physical Hardware Swap", "Seat Zotac RTX 4080 Super in PCIe 4.0 x16 slot and verify power connector seating."),
                (6, "Platform Verification", "Confirm Resizable BAR enabled in BIOS, install NVIDIA driver, verify 4K@144Hz HDR + 1440p@144Hz."),
                (7, "Run Challenger Validation", "Record ambient temp, select Card B — RTX 4080 Super, run locked suite, export A/B report."),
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
                "SELECT id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb, rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at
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
            "INSERT INTO hardware_profiles (id, label, gpu_vendor, gpu_name, vram_mb, driver_version, vbios, cpu_name, ram_gb, rebar_enabled, hags_enabled, monitor_config_json, ambient_temp_c, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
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
                created_at
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(HardwareProfile {
            id,
            label: input.label,
            gpu_vendor: input.gpu_vendor,
            gpu_name: input.gpu_name,
            vram_mb: input.vram_mb,
            driver_version: input.driver_version,
            vbios: input.vbios,
            cpu_name: input.cpu_name,
            ram_gb: input.ram_gb,
            rebar_enabled: input.rebar_enabled,
            hags_enabled: input.hags_enabled,
            monitor_config_json: input.monitor_config_json,
            ambient_temp_c: input.ambient_temp_c,
            notes: input.notes,
            created_at,
        })
    }

    pub fn list_presets(&self) -> Result<Vec<SuitePreset>, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        let mut stmt = conn
            .prepare(
                "SELECT id, module_type, preset_name, config_json, is_locked, schema_version
                 FROM suite_presets ORDER BY module_type ASC, id ASC",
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
                    schema_version: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_preset(&self, id: &str) -> Result<SuitePreset, String> {
        let conn = self.conn.lock().map_err(|_| "Database lock poisoned")?;
        conn.query_row(
            "SELECT id, module_type, preset_name, config_json, is_locked, schema_version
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
                    schema_version: r.get(5)?,
                })
            },
        )
        .map_err(|e| format!("Preset '{id}' not found: {e}"))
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
            "INSERT INTO gaming_captures (run_id, game_title, api, resolution, preset_label, upscaler_mode, rt_enabled, capture_mode, duration_s, frame_count, avg_fps, low_1pct_fps, low_01pct_fps, p50_ms, p95_ms, p99_ms, p999_ms, gpu_busy_pct, stutter_count, avg_power_w, fps_per_watt, raw_csv_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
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
                c.raw_csv_path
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
                        (SELECT fps_per_watt FROM gaming_captures WHERE run_id = r.id LIMIT 1)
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
            .prepare("SELECT id, run_id, game_title, api, resolution, preset_label, upscaler_mode, rt_enabled, capture_mode, duration_s, frame_count, avg_fps, low_1pct_fps, low_01pct_fps, p50_ms, p95_ms, p99_ms, p999_ms, gpu_busy_pct, stutter_count, avg_power_w, fps_per_watt, raw_csv_path FROM gaming_captures WHERE run_id = ?1")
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

            let (metric_label, unit, higher_is_better, eff_label, a_backend, b_backend) =
                match preset.module_type {
                    ModuleType::Llm => (
                        "Decode TPS",
                        "tok/s",
                        true,
                        "tok/s/W",
                        "ROCm / Vulkan",
                        "CUDA",
                    ),
                    ModuleType::Comfyui => (
                        "Wall Time",
                        "s",
                        false,
                        "img/Wh",
                        "ROCm (BF16 fallback)",
                        "CUDA (Native FP8)",
                    ),
                    ModuleType::Gaming => ("Average FPS", "FPS", true, "FPS/W", "DX12 / Vulkan", "DX12 / Vulkan"),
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

            rows.push(PresetComparisonRow {
                preset_id: preset.id,
                preset_name: preset.preset_name,
                module_type: preset.module_type,
                metric_label: metric_label.to_string(),
                unit: unit.to_string(),
                higher_is_better,
                baseline_median: a_stats.median,
                challenger_median: b_stats.median,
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
                baseline_backend: a_backend.to_string(),
                challenger_backend: b_backend.to_string(),
            });
        }

        let avg = |v: &[f64]| -> Option<f64> {
            if v.is_empty() {
                None
            } else {
                Some(v.iter().sum::<f64>() / v.len() as f64)
            }
        };

        let fairness_warnings = vec![
            "Backend asymmetry: Comparing AMD (ROCm / DirectML / Vulkan) vs NVIDIA (CUDA / TensorRT) reflects ecosystem reality — always cite exact backend tags.".to_string(),
            "Upscaling separation: Keep native rendering strictly isolated from FSR/DLSS/Frame Generation rows.".to_string(),
            "Dual-monitor idle normalization: Verify identical 4K@144Hz HDR + 1440p@144Hz SDR topology across Card A and Card B.".to_string(),
        ];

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
                    let ts = (now - chrono::Duration::minutes((20 - iter * 2) as i64)).to_rfc3339();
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
                                fan_rpm: Some(1550 + tick as i64 * 35),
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
            ("GAME-POE2-4K", "Path of Exile 2", "3840x2160", 78.4, 114.2, 325.0, 272.0),
            ("GAME-CP2077-4K", "Cyberpunk 2077", "3840x2160", 34.2, 68.5, 335.0, 285.0),
            ("GAME-BMW-1440P", "Black Myth: Wukong", "2560x1440", 62.1, 98.7, 322.0, 268.0),
            ("GAME-CS2-1440P", "Counter-Strike 2", "2560x1440", 242.0, 318.0, 285.0, 232.0),
        ];

        for (preset_id, title, res, a_fps, b_fps, a_w, b_w) in gaming_pairs {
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
                        api: "DirectX 12".to_string(),
                        resolution: res.to_string(),
                        preset_label: "Ultra".to_string(),
                        upscaler_mode: "Native (100%)".to_string(),
                        rt_enabled: preset_id.contains("CP2077") || preset_id.contains("BMW"),
                        capture_mode: "imported".to_string(),
                        duration_s: 60.0,
                        frame_count: (f * 60.0) as i64,
                        avg_fps: f,
                        low_1pct_fps: f * 0.72,
                        low_01pct_fps: f * 0.56,
                        p50_ms: 1000.0 / f,
                        p95_ms: 1000.0 / (f * 0.84),
                        p99_ms: 1000.0 / (f * 0.72),
                        p999_ms: 1000.0 / (f * 0.56),
                        gpu_busy_pct: 96.4,
                        stutter_count: if profile_id.contains("4080") { 1 } else { 3 },
                        avg_power_w: w,
                        fps_per_watt: f / w,
                        raw_csv_path: format!("demo/{preset_id}_{profile_id}.csv"),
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
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_wal_schema_and_defaults() {
        let db = Database::open_in_memory().unwrap();
        let profiles = db.list_profiles().unwrap();
        assert_eq!(profiles.len(), 2);
        let presets = db.list_presets().unwrap();
        assert_eq!(presets.len(), 15);
        assert_eq!(db.list_preswap_steps().unwrap().len(), 7);
    }

    #[test]
    fn enforces_preset_lock_after_completed_run() {
        let db = Database::open_in_memory().unwrap();
        let now = Utc::now().to_rfc3339();
        db.insert_run(&BenchmarkRun {
            id: "run-lock-test".into(),
            profile_id: "card-a-rx6950xt".into(),
            preset_id: "LLM-Short-QA".into(),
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

        let preset = db.get_preset("LLM-Short-QA").unwrap();
        assert!(preset.is_locked);
        assert!(db.update_preset_config("LLM-Short-QA", "{}").is_err());
    }

    #[test]
    fn seeds_and_builds_ab_comparison_report() {
        let db = Database::open_in_memory().unwrap();
        let created = db.seed_demo_ab_dataset().unwrap();
        assert!(created >= 30);

        let report = db
            .build_comparison_report("card-a-rx6950xt", "card-b-rtx4080s")
            .unwrap();
        assert!(!report.rows.is_empty());
        assert!(report.avg_llm_speedup.unwrap() > 1.5);
        assert!(report.avg_comfy_speedup.unwrap() > 1.5);
        assert!(report.avg_gaming_speedup.unwrap() > 1.2);
    }
}
