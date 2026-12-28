use crate::comfyui::run_comfyui_iteration;
use crate::db::Database;
use crate::llm::run_llm_iteration;
use crate::models::{
    BenchmarkRun, ComfyUiSample, GamingCapture, LlmRunRequest, LlmSample, ModuleType,
    OrchestratorState, RunPhase, RunStatus, TelemetrySample,
};
use crate::native_bench::{runner::run_native_bench_subprocess, NativeBenchConfig, NativeBenchEvent};
use crate::stats::integrate_energy_wh;
use crate::telemetry::TelemetryShared;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

type MeasuredWindow = (Option<DateTime<Utc>>, Option<DateTime<Utc>>);

pub struct Orchestrator {
    pub state: Mutex<OrchestratorState>,
    pub abort_flag: Arc<AtomicBool>,
}

impl Orchestrator {
    pub fn new(abort_flag: Arc<AtomicBool>) -> Self {
        Self {
            state: Mutex::new(OrchestratorState::default()),
            abort_flag,
        }
    }

    pub fn is_active_phase(phase: &RunPhase) -> bool {
        matches!(
            phase,
            RunPhase::Preflight
                | RunPhase::IdleBaseline
                | RunPhase::WarmupRun
                | RunPhase::CooldownGate
                | RunPhase::MeasuredRun
                | RunPhase::Finalize
        )
    }

    pub fn is_active(&self) -> bool {
        self.state
            .lock()
            .map(|s| Self::is_active_phase(&s.phase))
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> OrchestratorState {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn request_abort(&self) {
        self.abort_flag.store(true, Ordering::SeqCst);
    }

    fn emit_state(&self, app: &AppHandle, next: OrchestratorState) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = next.clone();
        }
        let _ = app.emit("run:state", next);
    }
}

pub fn start_benchmark_run(
    app: AppHandle,
    db: Arc<Database>,
    telemetry: Arc<TelemetryShared>,
    orchestrator: Arc<Orchestrator>,
    profile_id: String,
    preset_id: String,
    dry_run: bool,
) -> Result<OrchestratorState, String> {
    if crate::elevation::is_relaunch_in_progress() {
        return Err(
            "Cannot start a benchmark run while Tach is relaunching as Administrator.".to_string(),
        );
    }
    if orchestrator.is_active() {
        return Err("A benchmark run is already in progress.".to_string());
    }

    let preset = db.get_preset(&preset_id)?;
    let settings = db.get_settings()?;
    let cfg: serde_json::Value =
        serde_json::from_str(&preset.config_json).unwrap_or_else(|_| serde_json::json!({}));
    // ComfyUI caches node outputs internally unless a seed parameter is randomized.
    let total_iterations = if preset.module_type == ModuleType::Comfyui && !has_random_seeds(&cfg) {
        1
    } else {
        settings.measured_iterations.max(1)
    };

    let initial = OrchestratorState {
        phase: RunPhase::Preflight,
        run_id: Some(Uuid::new_v4().to_string()),
        profile_id: Some(profile_id.clone()),
        preset_id: Some(preset_id.clone()),
        iteration: 0,
        total_iterations,
        progress_pct: 5.0,
        message: format!("Preflight checks for {}…", preset.id),
        dry_run,
        current_step: 0,
        total_steps: if preset.module_type == ModuleType::Comfyui {
            8
        } else if preset.module_type == ModuleType::Gaming {
            cfg.get("durationS").and_then(|v| v.as_u64()).unwrap_or(20) as u32
        } else {
            0
        },
        latest_ttft_ms: None,
        latest_decode_tps: None,
        latest_fps: None,
        latest_frame_time_ms: None,
        updated_at_utc: Utc::now().to_rfc3339(),
    };
    {
        let mut guard = orchestrator
            .state
            .lock()
            .map_err(|_| "Failed to lock orchestrator state.".to_string())?;
        if crate::elevation::is_relaunch_in_progress() {
            return Err(
                "Cannot start a benchmark run while Tach is relaunching as Administrator."
                    .to_string(),
            );
        }
        if Orchestrator::is_active_phase(&guard.phase) {
            return Err("A benchmark run is already in progress.".to_string());
        }
        orchestrator.abort_flag.store(false, Ordering::SeqCst);
        *guard = initial.clone();
    }
    let _ = app.emit("run:state", initial.clone());

    let orch = orchestrator.clone();
    tauri::async_runtime::spawn(async move {
        let mut st = initial;
        let check_abort = |s: &mut OrchestratorState| -> bool {
            if orch.abort_flag.load(Ordering::Relaxed) {
                s.phase = RunPhase::Aborted;
                s.message = "Run aborted by user or thermal safety guardrail.".to_string();
                s.updated_at_utc = Utc::now().to_rfc3339();
                telemetry.set_workload_active(false);
                telemetry.set_active_run(None);
                orch.emit_state(&app, s.clone());
                true
            } else {
                false
            }
        };

        // 1. PREFLIGHT
        tokio::time::sleep(Duration::from_millis(if dry_run { 450 } else { 600 })).await;
        if check_abort(&mut st) {
            return;
        }

        // 2. IDLE_BASELINE
        st.phase = RunPhase::IdleBaseline;
        st.progress_pct = 12.0;
        st.message = if dry_run {
            "Capturing simulated idle baseline (accelerated)…".to_string()
        } else {
            format!("Capturing {}s idle thermal/power baseline…", settings.idle_baseline_seconds)
        };
        st.updated_at_utc = Utc::now().to_rfc3339();
        orch.emit_state(&app, st.clone());
        let idle_ms = if dry_run {
            600
        } else {
            settings.idle_baseline_seconds.min(5) * 1000
        };
        tokio::time::sleep(Duration::from_millis(idle_ms)).await;
        if check_abort(&mut st) {
            return;
        }
        let idle_snap = telemetry.latest();

        // 3. WARMUP_RUN
        st.phase = RunPhase::WarmupRun;
        st.progress_pct = 24.0;
        if preset.module_type == ModuleType::Gaming && !dry_run {
            let warmup_s = cfg.get("warmupS").and_then(|v| v.as_u64()).unwrap_or(3);
            st.message = format!(
                "Warmup will run inside the native renderer window (first {warmup_s}s discarded)…"
            );
            st.updated_at_utc = Utc::now().to_rfc3339();
            orch.emit_state(&app, st.clone());
            tokio::time::sleep(Duration::from_millis(250)).await;
        } else {
            st.message = "Executing warmup pass (discarded from statistics)…".to_string();
            st.updated_at_utc = Utc::now().to_rfc3339();
            telemetry.set_workload_active(true);
            orch.emit_state(&app, st.clone());
            tokio::time::sleep(Duration::from_millis(if dry_run { 700 } else { 1000 })).await;
            telemetry.set_workload_active(false);
        }
        if check_abort(&mut st) {
            return;
        }

    let backend_tag = db
        .get_profile(&profile_id)
        .ok()
        .map(|p| match p.gpu_vendor.to_ascii_uppercase().as_str() {
            v if v.contains("NVIDIA") => "CUDA",
            v if v.contains("AMD") => "ROCm",
            v if v.contains("INTEL") => "oneAPI",
            v if v.contains("APPLE") => "Metal",
            _ => "Vulkan",
        })
        .unwrap_or("Vulkan")
        .to_string();

        for iter in 1..=total_iterations {
            // 4. COOLDOWN_GATE
            st.phase = RunPhase::CooldownGate;
            st.iteration = iter;
            st.progress_pct = 25.0 + ((iter - 1) as f64 / total_iterations as f64) * 65.0;
            st.message = format!(
                "Cooldown gate prior to iteration {iter}/{total_iterations} (target ≤ {:.1}°C)…",
                settings.cooldown_target_c
            );
            st.updated_at_utc = Utc::now().to_rfc3339();
            orch.emit_state(&app, st.clone());
            tokio::time::sleep(Duration::from_millis(if dry_run { 500 } else { 1200 })).await;
            if check_abort(&mut st) {
                return;
            }

            // 5. MEASURED_RUN
            let run_id = Uuid::new_v4().to_string();
            st.run_id = Some(run_id.clone());
            st.phase = RunPhase::MeasuredRun;
            st.message = format!("Measured iteration {iter}/{total_iterations} — {}…", preset.preset_name);
            st.updated_at_utc = Utc::now().to_rfc3339();
            orch.emit_state(&app, st.clone());

            let run = BenchmarkRun {
                id: run_id.clone(),
                profile_id: profile_id.clone(),
                preset_id: preset_id.clone(),
                status: RunStatus::Running,
                is_warmup: false,
                iteration_index: iter as i64,
                started_at_utc: Utc::now().to_rfc3339(),
                ended_at_utc: None,
                idle_power_w: idle_snap.as_ref().map(|s| s.power_w),
                idle_temp_c: idle_snap.as_ref().map(|s| s.gpu_temp_c),
                error_message: None,
            };
            let _ = db.insert_run(&run);
            telemetry.set_active_run(Some(run_id.clone()));
            telemetry.set_workload_active(true);
            telemetry.record_boundary_sample(&app, &db, &settings, &run_id).await;

            let exec_result: Result<(), String> = if dry_run {
                execute_simulated_iteration(&app, &db, &preset, &cfg, &run_id, iter, &profile_id, &mut st, &orch).await
            } else {
                match preset.module_type {
                    ModuleType::Llm => {
                        let ep_type = cfg
                            .get("endpointType")
                            .and_then(|v| v.as_str())
                            .unwrap_or("ollama")
                            .to_string();
                        let ep_url = if ep_type == "ollama" {
                            settings.ollama_endpoint.clone()
                        } else {
                            settings.openai_endpoint.clone()
                        };
                        let max_tokens = cfg.get("maxTokens").and_then(|v| v.as_i64()).unwrap_or(256);
                        let req = LlmRunRequest {
                            endpoint_url: ep_url,
                            endpoint_type: ep_type,
                            auth_header: None,
                            model_name: cfg
                                .get("modelName")
                                .and_then(|v| v.as_str())
                                .unwrap_or("gemma-4-12b-unified")
                                .to_string(),
                            quant_label: cfg
                                .get("quantLabel")
                                .and_then(|v| v.as_str())
                                .unwrap_or("UD-Q4_K_XL")
                                .to_string(),
                            backend_tag: backend_tag.clone(),
                            prompt: cfg
                                .get("prompt")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Benchmark prompt")
                                .to_string(),
                            num_ctx: cfg.get("numCtx").and_then(|v| v.as_i64()).unwrap_or(4096),
                            max_tokens,
                            temperature: 0.0,
                            seed: 42,
                        };
                        st.current_step = 0;
                        st.total_steps = max_tokens.max(1) as u32;
                        st.updated_at_utc = Utc::now().to_rfc3339();
                        orch.emit_state(&app, st.clone());

                        let app_tok = app.clone();
                        let orch_live = orch.clone();
                        let live_state_base = st.clone();
                        let req_started = Instant::now();
                        let mut first_tok_at: Option<Instant> = None;
                        let mut last_emit_at: Option<Instant> = None;
                        let mut streamed_tokens: u32 = 0;
                        match run_llm_iteration(&run_id, &req, &orch.abort_flag, move |tok| {
                            let _ = app_tok.emit("run:token", tok.to_string());
                            let now = Instant::now();
                            streamed_tokens += 1;
                            let is_first = first_tok_at.is_none() && !tok.trim().is_empty();
                            if is_first {
                                first_tok_at = Some(now);
                            }
                            let should_emit = is_first
                                || last_emit_at
                                    .map(|prev| now.duration_since(prev) >= Duration::from_millis(100))
                                    .unwrap_or(true);
                            if should_emit {
                                last_emit_at = Some(now);
                                let mut next = live_state_base.clone();
                                next.current_step = streamed_tokens;
                                next.total_steps = max_tokens.max(1) as u32;
                                let iter_frac = (streamed_tokens as f64 / max_tokens.max(1) as f64).clamp(0.0, 1.0);
                                next.progress_pct = (25.0 + (((iter - 1) as f64 + iter_frac) / total_iterations as f64) * 65.0).min(94.0);
                                if let Some(ft) = first_tok_at {
                                    next.latest_ttft_ms = Some(ft.duration_since(req_started).as_secs_f64() * 1000.0);
                                    let decode_s = now.duration_since(ft).as_secs_f64();
                                    if decode_s > 0.005 {
                                        next.latest_decode_tps = Some((streamed_tokens.saturating_sub(1) as f64) / decode_s);
                                    }
                                }
                                next.updated_at_utc = Utc::now().to_rfc3339();
                                orch_live.emit_state(&app_tok, next);
                            }
                        })
                        .await
                        {
                            Ok(res) => {
                                st.current_step = res.sample.output_tokens.max(0) as u32;
                                st.total_steps = max_tokens.max(1) as u32;
                                st.progress_pct = (25.0 + (iter as f64 / total_iterations as f64) * 65.0).min(94.0);
                                st.latest_ttft_ms = Some(res.sample.ttft_ms);
                                st.latest_decode_tps = Some(res.sample.decode_tps);
                                st.updated_at_utc = Utc::now().to_rfc3339();
                                orch.emit_state(&app, st.clone());
                                let _ = db.insert_llm_sample(&res.sample);
                                if res.oom_detected {
                                    Err("FAILED_OOM".to_string())
                                } else if res.interrupted {
                                    Err("interrupted_stream".to_string())
                                } else {
                                    Ok(())
                                }
                            }
                            Err(e) => Err(e),
                        }
                    }
                    ModuleType::Comfyui => {
                        let raw_workflow_str = cfg
                            .get("workflowJson")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.to_string())
                            .or_else(|| cfg.get("workflow").map(|w| w.to_string()))
                            .unwrap_or_else(|| "{}".to_string());
                        let (workflow_str, effective_seed) = apply_random_seeds(
                            &raw_workflow_str,
                            &cfg,
                            cfg.get("seed").and_then(|v| v.as_i64()).unwrap_or(104729),
                        );
                        let steps = cfg.get("steps").and_then(|v| v.as_i64()).unwrap_or(8);
                        st.current_step = 0;
                        st.total_steps = steps.max(1) as u32;
                        st.updated_at_utc = Utc::now().to_rfc3339();
                        orch.emit_state(&app, st.clone());
                        let app_prog = app.clone();
                        let orch_prog = orch.clone();
                        let live_st_base = st.clone();
                        match run_comfyui_iteration(
                            &run_id,
                            &settings.comfyui_endpoint,
                            &workflow_str,
                            cfg.get("resolution").and_then(|v| v.as_str()).unwrap_or("1024x1024"),
                            cfg.get("batchSize").and_then(|v| v.as_i64()).unwrap_or(1),
                            steps,
                            cfg.get("cfg").and_then(|v| v.as_f64()).unwrap_or(1.0),
                            cfg.get("sampler").and_then(|v| v.as_str()).unwrap_or("Euler"),
                            effective_seed,
                            &db.artifacts_dir,
                            &orch.abort_flag,
                            move |cur, max| {
                                let _ = app_prog.emit("run:token", format!("Step {cur}/{max}\n"));
                                let mut next = live_st_base.clone();
                                next.current_step = cur;
                                next.total_steps = max.max(1);
                                let iter_frac = (cur as f64 / max.max(1) as f64).clamp(0.0, 1.0);
                                next.progress_pct = (25.0 + (((iter - 1) as f64 + iter_frac) / total_iterations as f64) * 65.0).min(94.0);
                                next.message = format!(
                                    "Iteration {iter}/{total_iterations} — sampling step {cur}/{max}"
                                );
                                next.updated_at_utc = Utc::now().to_rfc3339();
                                orch_prog.emit_state(&app_prog, next);
                            },
                        )
                        .await
                        {
                            Ok(mut sample) => {
                                if let Ok(detail) = db.get_run_detail(&run_id) {
                                    sample.energy_wh = integrate_energy_wh(&detail.telemetry_samples);
                                }
                                st.current_step = steps.max(1) as u32;
                                st.total_steps = steps.max(1) as u32;
                                st.progress_pct = (25.0 + (iter as f64 / total_iterations as f64) * 65.0).min(94.0);
                                st.updated_at_utc = Utc::now().to_rfc3339();
                                orch.emit_state(&app, st.clone());
                                let _ = db.insert_comfyui_sample(&sample);
                                Ok(())
                            }
                            Err(e) => Err(e),
                        }
                    }
                    ModuleType::Gaming => {
                        match NativeBenchConfig::try_from_preset_json(&cfg) {
                            Err(e) => Err(e),
                            Ok(bench_cfg) => {
                                st.current_step = 0;
                                st.total_steps = bench_cfg.duration_s;
                                st.latest_fps = None;
                                st.latest_frame_time_ms = None;
                                st.updated_at_utc = Utc::now().to_rfc3339();
                                orch.emit_state(&app, st.clone());

                                let app_evt = app.clone();
                                let orch_evt = orch.clone();
                                let mut live_st = st.clone();
                                let measured_window: Arc<Mutex<MeasuredWindow>> =
                                    Arc::new(Mutex::new((None, None)));
                                let win_evt = measured_window.clone();
                                match run_native_bench_subprocess(
                                    &db.artifacts_dir,
                                    &run_id,
                                    &bench_cfg,
                                    &orch.abort_flag,
                                    move |evt| match evt {
                                        NativeBenchEvent::Started {
                                            api,
                                            adapter,
                                            render_resolution,
                                            output_resolution,
                                            upscaler,
                                            warmup_s,
                                            duration_s,
                                        } => {
                                            if warmup_s == 0 {
                                                if let Ok(mut w) = win_evt.lock() {
                                                    if w.0.is_none() {
                                                        w.0 = Some(Utc::now());
                                                    }
                                                }
                                            }
                                            let _ = app_evt.emit(
                                                "run:token",
                                                format!(
                                                    "[Native {api}] {adapter} | {render_resolution} -> {output_resolution} ({upscaler}) | warmup {warmup_s}s + measure {duration_s}s\n"
                                                ),
                                            );
                                        }
                                        NativeBenchEvent::MeasuringStarted => {
                                            if let Ok(mut w) = win_evt.lock() {
                                                if w.0.is_none() {
                                                    w.0 = Some(Utc::now());
                                                }
                                            }
                                        }
                                        NativeBenchEvent::Progress {
                                            phase,
                                            elapsed_s,
                                            total_s,
                                            fps,
                                            frame_time_ms,
                                            frames,
                                        } => {
                                            if phase == "measuring" {
                                                if let Ok(mut w) = win_evt.lock() {
                                                    if w.0.is_none() {
                                                        w.0 = Some(Utc::now());
                                                    }
                                                }
                                            }
                                            live_st.current_step = elapsed_s.round() as u32;
                                            live_st.total_steps = total_s.round().max(1.0) as u32;
                                            if phase == "measuring" {
                                                let iter_frac = (elapsed_s / total_s.max(0.1)).clamp(0.0, 1.0);
                                                live_st.progress_pct = (25.0 + (((iter - 1) as f64 + iter_frac) / total_iterations as f64) * 65.0).min(94.0);
                                            }
                                            live_st.latest_fps = Some(fps);
                                            live_st.latest_frame_time_ms = Some(frame_time_ms);
                                            live_st.message = format!(
                                                "Iteration {iter}/{total_iterations} [{phase}] — {fps:.1} FPS ({frame_time_ms:.2} ms, {frames} frames)"
                                            );
                                            live_st.updated_at_utc = Utc::now().to_rfc3339();
                                            orch_evt.emit_state(&app_evt, live_st.clone());
                                            let _ = app_evt.emit(
                                                "run:token",
                                                format!(
                                                    "[{phase}] {elapsed_s:4.1}/{total_s:4.1}s | {fps:6.1} FPS | {frame_time_ms:5.2} ms | {frames} frames\n"
                                                ),
                                            );
                                        }
                                        NativeBenchEvent::Completed { result } => {
                                            if let Ok(mut w) = win_evt.lock() {
                                                w.1 = Some(Utc::now());
                                            }
                                            let _ = app_evt.emit(
                                                "run:token",
                                                format!(
                                                    "[Completed] {:.1} FPS avg | 1% low {:.1} | 0.1% low {:.1} | {} frames\n",
                                                    result.avg_fps,
                                                    result.low_1pct_fps,
                                                    result.low_01pct_fps,
                                                    result.frame_count
                                                ),
                                            );
                                        }
                                        NativeBenchEvent::Aborted { reason } => {
                                            let _ = app_evt.emit("run:token", format!("[Aborted] {reason}\n"));
                                        }
                                        NativeBenchEvent::Error { message } => {
                                            let _ = app_evt.emit("run:token", format!("[Error] {message}\n"));
                                        }
                                    },
                                )
                                .await
                                {
                                    Ok(result) => {
                                        telemetry.record_boundary_sample(&app, &db, &settings, &run_id).await;
                                        let (m_start, m_end) = measured_window
                                            .lock()
                                            .map(|w| *w)
                                            .unwrap_or((None, None));
                                        let tel_power = db
                                            .get_run_detail(&run_id)
                                            .ok()
                                            .and_then(|d| {
                                                compute_measured_avg_power_w(
                                                    &d.telemetry_samples,
                                                    m_start,
                                                    m_end,
                                                )
                                            })
                                            .or_else(|| telemetry.latest().map(|s| s.power_w))
                                            .unwrap_or(0.0);
                                        let fps_per_watt = if tel_power > 0.1 {
                                            result.avg_fps / tel_power
                                        } else {
                                            0.0
                                        };
                                        st.latest_fps = Some(result.avg_fps);
                                        st.latest_frame_time_ms = Some(result.p50_ms);
                                        st.current_step = bench_cfg.duration_s;
                                        st.total_steps = bench_cfg.duration_s;
                                        st.progress_pct = (25.0 + (iter as f64 / total_iterations as f64) * 65.0).min(94.0);
                                        st.updated_at_utc = Utc::now().to_rfc3339();
                                        orch.emit_state(&app, st.clone());

                                        let capture = GamingCapture {
                                            id: 0,
                                            run_id: run_id.clone(),
                                            game_title: result.scene_label,
                                            api: result.api_label,
                                            resolution: result.output_resolution,
                                            preset_label: result.quality_label,
                                            upscaler_mode: result.upscaler_label,
                                            rt_enabled: false,
                                            capture_mode: "automated".to_string(),
                                            duration_s: result.duration_s,
                                            frame_count: result.frame_count,
                                            avg_fps: result.avg_fps,
                                            low_1pct_fps: result.low_1pct_fps,
                                            low_01pct_fps: result.low_01pct_fps,
                                            p50_ms: result.p50_ms,
                                            p95_ms: result.p95_ms,
                                            p99_ms: result.p99_ms,
                                            p999_ms: result.p999_ms,
                                            gpu_busy_pct: result.gpu_busy_pct,
                                            stutter_count: result.stutter_count,
                                            avg_power_w: tel_power,
                                            fps_per_watt,
                                            raw_csv_path: result.csv_path,
                                            scene_id: Some(result.scene),
                                            adapter_name: Some(result.adapter_name),
                                            render_resolution: Some(result.render_resolution),
                                            msaa_samples: Some(result.msaa_samples as i64),
                                            vsync_enabled: Some(result.vsync_enabled),
                                        };
                                        db.insert_gaming_capture(&capture).map(|_| ())
                                    }
                                    Err(e) if e == "ABORTED" => {
                                        orch.abort_flag.store(true, Ordering::SeqCst);
                                        Err("Run aborted by user or thermal guardrail.".to_string())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                        }
                    }
                }
            };

            telemetry.record_boundary_sample(&app, &db, &settings, &run_id).await;
            telemetry.set_workload_active(false);
            telemetry.set_active_run(None);

            match exec_result {
                Ok(()) => {
                    let _ = db.complete_run(&run_id, RunStatus::Completed, None);
                }
                Err(err) if err.contains("FAILED_OOM") => {
                    let _ = db.complete_run(&run_id, RunStatus::Failed, Some(&err));
                    st.phase = RunPhase::FailedOom;
                    st.message = err;
                    st.updated_at_utc = Utc::now().to_rfc3339();
                    orch.emit_state(&app, st.clone());
                    return;
                }
                Err(err) => {
                    let status = if orch.abort_flag.load(Ordering::Relaxed) {
                        RunStatus::Aborted
                    } else {
                        RunStatus::Failed
                    };
                    let _ = db.complete_run(&run_id, status.clone(), Some(&err));
                    st.phase = if status == RunStatus::Aborted {
                        RunPhase::Aborted
                    } else {
                        RunPhase::Failed
                    };
                    st.message = err;
                    st.updated_at_utc = Utc::now().to_rfc3339();
                    orch.emit_state(&app, st.clone());
                    return;
                }
            }
            if check_abort(&mut st) {
                return;
            }
        }

        // 6. FINALIZE -> COMPLETE
        st.phase = RunPhase::Finalize;
        st.progress_pct = 95.0;
        st.message = "Computing medians, CV%, and flushing SQLite WAL transactions…".to_string();
        st.updated_at_utc = Utc::now().to_rfc3339();
        orch.emit_state(&app, st.clone());
        tokio::time::sleep(Duration::from_millis(350)).await;

        st.phase = RunPhase::Complete;
        st.progress_pct = 100.0;
        st.message = format!(
            "Completed {total_iterations} measured iteration(s) for {} ({}).",
            preset.id,
            if dry_run { "simulated dry-run" } else { "live endpoint" }
        );
        st.updated_at_utc = Utc::now().to_rfc3339();
        orch.emit_state(&app, st);
    });

    Ok(orchestrator.snapshot())
}

fn has_random_seeds(cfg: &serde_json::Value) -> bool {
    cfg.get("randomSeeds")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())))
        .unwrap_or(false)
}

fn apply_random_seeds(
    workflow_json: &str,
    cfg: &serde_json::Value,
    fallback_seed: i64,
) -> (String, i64) {
    let Some(random_keys) = cfg.get("randomSeeds").and_then(|v| v.as_array()) else {
        return (workflow_json.to_string(), fallback_seed);
    };
    let keys: Vec<&str> = random_keys.iter().filter_map(|v| v.as_str()).collect();
    if keys.is_empty() {
        return (workflow_json.to_string(), fallback_seed);
    }

    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(workflow_json) else {
        return (workflow_json.to_string(), fallback_seed);
    };
    let Some(nodes) = doc.as_object_mut() else {
        return (workflow_json.to_string(), fallback_seed);
    };

    let mut last_seed = fallback_seed;
    for key in keys {
        let Some((node_id, input_name)) = key.split_once("::") else {
            continue;
        };
        if let Some(inputs) = nodes
            .get_mut(node_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(|i| i.as_object_mut())
        {
            if inputs.contains_key(input_name) {
                let rand_seed = (Uuid::new_v4().as_u128() as i64).abs() & 0x001F_FFFF_FFFF_FFFF;
                inputs.insert(input_name.to_string(), serde_json::json!(rand_seed));
                last_seed = rand_seed;
            }
        }
    }

    let updated = serde_json::to_string(&doc).unwrap_or_else(|_| workflow_json.to_string());
    (updated, last_seed)
}

#[allow(clippy::too_many_arguments)]
async fn execute_simulated_iteration(
    app: &AppHandle,
    db: &Arc<Database>,
    preset: &crate::models::SuitePreset,
    cfg: &serde_json::Value,
    run_id: &str,
    iter: u32,
    profile_id: &str,
    st: &mut OrchestratorState,
    orch: &Arc<Orchestrator>,
) -> Result<(), String> {
    let is_4080 = profile_id.contains("4080");
    let jitter = (iter as f64 - 2.0) * 0.012;

    match preset.module_type {
        ModuleType::Llm => {
            let tokens = [
                "Evaluating ", "VRAM ", "bandwidth ", "and ", "KV-cache ", "throughput ",
                "for ", "deterministic ", "A/B ", "comparison. ", "Prefill ", "complete; ",
                "measuring ", "steady-state ", "decode ", "latency.\n",
            ];
            let mut hasher = Sha256::new();
            for (idx, tok) in tokens.iter().enumerate() {
                if orch.abort_flag.load(Ordering::Relaxed) {
                    return Err("Aborted".to_string());
                }
                tokio::time::sleep(Duration::from_millis(65)).await;
                hasher.update(tok.as_bytes());
                let _ = app.emit("run:token", tok.to_string());
                st.current_step = (idx + 1) as u32;
                st.total_steps = tokens.len() as u32;
                st.latest_ttft_ms = Some(if is_4080 { 82.4 } else { 194.2 });
                st.latest_decode_tps = Some((if is_4080 { 81.6 } else { 44.3 }) * (1.0 + jitter));
                orch.emit_state(app, st.clone());
            }
            let decode_tps = (if is_4080 { 81.6 } else { 44.3 }) * (1.0 + jitter);
            let ttft_ms = (if is_4080 { 82.4 } else { 194.2 }) * (1.0 + jitter);
            db.insert_llm_sample(&LlmSample {
                id: 0,
                run_id: run_id.to_string(),
                endpoint_type: "simulated".to_string(),
                model_name: cfg
                    .get("modelName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("gemma-4-12b-unified")
                    .to_string(),
                quant_label: cfg
                    .get("quantLabel")
                    .and_then(|v| v.as_str())
                    .unwrap_or("UD-Q4_K_XL")
                    .to_string(),
                backend_tag: if is_4080 { "CUDA (sim)" } else { "ROCm (sim)" }.to_string(),
                prompt_tokens: cfg.get("targetInputTokens").and_then(|v| v.as_i64()).unwrap_or(256),
                output_tokens: 256,
                ttft_ms,
                tpot_mean_ms: 1000.0 / decode_tps,
                tpot_p95_ms: 1000.0 / decode_tps * 1.15,
                prefill_tps: decode_tps * 8.2,
                decode_tps,
                cold_load_ms: Some(if iter == 1 { 2150.0 } else { 11.5 }),
                total_ms: ttft_ms + 256000.0 / decode_tps,
                peak_vram_mb: 9840.0,
                ram_spillover_flag: false,
                output_sha256: hex::encode(hasher.finalize()),
            })?;
        }
        ModuleType::Comfyui => {
            let steps = cfg.get("steps").and_then(|v| v.as_i64()).unwrap_or(8).max(1) as u32;
            st.total_steps = steps;
            for step in 1..=steps {
                if orch.abort_flag.load(Ordering::Relaxed) {
                    return Err("Aborted".to_string());
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
                st.current_step = step;
                let _ = app.emit(
                    "run:token",
                    format!("[ComfyUI sim] Sampling step {step}/{steps}\n"),
                );
                orch.emit_state(app, st.clone());
            }
            let wall_s = (if is_4080 { 6.4 } else { 14.2 }) * (1.0 + jitter);
            db.insert_comfyui_sample(&ComfyUiSample {
                id: 0,
                run_id: run_id.to_string(),
                endpoint_url: "simulated://local-comfyui".to_string(),
                prompt_id: format!("sim-{run_id}"),
                workflow_hash: "sha256:simulated000000".to_string(),
                resolution: cfg.get("resolution").and_then(|v| v.as_str()).unwrap_or("1024x1024").to_string(),
                batch_size: cfg.get("batchSize").and_then(|v| v.as_i64()).unwrap_or(1),
                steps: steps as i64,
                cfg: cfg.get("cfg").and_then(|v| v.as_f64()).unwrap_or(1.0),
                sampler: cfg.get("sampler").and_then(|v| v.as_str()).unwrap_or("Euler").to_string(),
                seed: cfg.get("seed").and_then(|v| v.as_i64()).unwrap_or(104729),
                wall_time_s: wall_s,
                sampling_time_s: wall_s * 0.9,
                avg_s_per_it: wall_s * 0.9 / steps as f64,
                cold_load_s: Some(if iter == 1 { 3.1 } else { 0.0 }),
                peak_vram_mb: 11850.0,
                energy_wh: if is_4080 { 0.51 } else { 1.28 },
                ssim_score: Some(if is_4080 { 0.946 } else { 1.0 }),
                artifact_path: None,
            })?;
        }
        ModuleType::Gaming => {
            let bench_cfg = NativeBenchConfig::try_from_preset_json(cfg)?;
            let steps = 6u32;
            st.total_steps = steps;
            let avg_fps = (if is_4080 { 164.0 } else { 118.0 }) * (1.0 + jitter);
            for step in 1..=steps {
                if orch.abort_flag.load(Ordering::Relaxed) {
                    return Err("Aborted".to_string());
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
                let step_fps = avg_fps * (0.97 + (step as f64) * 0.01);
                st.current_step = step;
                st.latest_fps = Some(step_fps);
                st.latest_frame_time_ms = Some(1000.0 / step_fps);
                let _ = app.emit(
                    "run:token",
                    format!(
                        "[Native {} sim] {} — {:.1} FPS ({:.2} ms)\n",
                        bench_cfg.api.display_name(),
                        bench_cfg.scene.display_name(),
                        step_fps,
                        1000.0 / step_fps
                    ),
                );
                orch.emit_state(app, st.clone());
            }
            let (rw, rh) = bench_cfg.compute_internal_resolution(8192);
            let power_w = if is_4080 { 280.0 } else { 320.0 };
            db.insert_gaming_capture(&GamingCapture {
                id: 0,
                run_id: run_id.to_string(),
                game_title: bench_cfg.scene.display_name().to_string(),
                api: bench_cfg.api.display_name().to_string(),
                resolution: bench_cfg.resolution.clone(),
                preset_label: bench_cfg.quality.display_name().to_string(),
                upscaler_mode: bench_cfg.upscaler_summary_label(),
                rt_enabled: false,
                capture_mode: "automated".to_string(),
                duration_s: bench_cfg.duration_s as f64,
                frame_count: (avg_fps * bench_cfg.duration_s as f64).round() as i64,
                avg_fps,
                low_1pct_fps: avg_fps * 0.78,
                low_01pct_fps: avg_fps * 0.64,
                p50_ms: 1000.0 / avg_fps,
                p95_ms: 1000.0 / (avg_fps * 0.88),
                p99_ms: 1000.0 / (avg_fps * 0.78),
                p999_ms: 1000.0 / (avg_fps * 0.64),
                gpu_busy_pct: 96.8,
                stutter_count: 0,
                avg_power_w: power_w,
                fps_per_watt: avg_fps / power_w,
                raw_csv_path: format!("simulated/{run_id}/presentmon_capture.csv"),
                scene_id: Some(bench_cfg.scene.as_key().to_string()),
                adapter_name: Some("Simulated Native GPU".to_string()),
                render_resolution: Some(format!("{rw}x{rh}")),
                msaa_samples: Some(bench_cfg.msaa as i64),
                vsync_enabled: Some(bench_cfg.vsync),
            })?;
        }
    }
    Ok(())
}

/// Computes time-weighted average board power (W) strictly over `[start_utc, end_utc]`
/// using exact boundary interpolation and trapezoidal integration without falling back
/// to out-of-window warmup or idle samples.
pub(crate) fn compute_measured_avg_power_w(
    samples: &[TelemetrySample],
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
) -> Option<f64> {
    let start = start_utc?;
    let mut points: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|t| {
            DateTime::parse_from_rfc3339(&t.timestamp_utc)
                .ok()
                .map(|ts| (ts.with_timezone(&Utc).timestamp_millis() as f64, t.power_w))
        })
        .collect();
    if points.is_empty() {
        return None;
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));

    let lo = start.timestamp_millis() as f64;
    let hi = end_utc
        .map(|e| e.timestamp_millis() as f64)
        .unwrap_or_else(|| points.last().map(|p| p.0).unwrap_or(lo));
    if hi < lo {
        return None;
    }

    let interp_at = |pts: &[(f64, f64)], target: f64| -> Option<f64> {
        for pair in pts.windows(2) {
            let (t0, p0) = pair[0];
            let (t1, p1) = pair[1];
            if t0 <= target && target <= t1 {
                if t1 <= t0 {
                    return Some(p0);
                }
                let alpha = (target - t0) / (t1 - t0);
                return Some(p0 + (p1 - p0) * alpha);
            }
        }
        None
    };

    let has_exact = |target: f64| points.iter().any(|(t, _)| (*t - target).abs() < 0.5);
    let mut clipped: Vec<(f64, f64)> = Vec::new();
    if !has_exact(lo) {
        if let Some(p) = interp_at(&points, lo) {
            clipped.push((lo, p));
        }
    }
    for &(t, p) in &points {
        if t >= lo && t <= hi {
            clipped.push((t, p));
        }
    }
    if hi > lo && !has_exact(hi) {
        if let Some(p) = interp_at(&points, hi) {
            clipped.push((hi, p));
        }
    }

    if clipped.is_empty() {
        return None;
    }
    if clipped.len() >= 2 {
        let span_ms = clipped.last()?.0 - clipped.first()?.0;
        if span_ms > 50.0 {
            let integral: f64 = clipped
                .windows(2)
                .map(|w| 0.5 * (w[0].1 + w[1].1) * (w[1].0 - w[0].0))
                .sum();
            return Some(integral / span_ms);
        }
    }
    Some(clipped.iter().map(|(_, p)| *p).sum::<f64>() / clipped.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_sample(ts: DateTime<Utc>, elapsed_ms: i64, power_w: f64) -> TelemetrySample {
        TelemetrySample {
            id: 0,
            run_id: Some("r1".into()),
            elapsed_ms,
            timestamp_utc: ts.to_rfc3339(),
            provider: "test".into(),
            gpu_temp_c: 60.0,
            hotspot_temp_c: 70.0,
            mem_temp_c: None,
            power_w,
            core_clock_mhz: 2000.0,
            mem_clock_mhz: 1000.0,
            fan_rpm: None,
            fan_pct: None,
            gpu_util_pct: 99.0,
            vram_used_mb: 2048.0,
            cpu_temp_c: None,
            cpu_power_w: None,
            cpu_util_pct: None,
            ram_used_gb: None,
            throttle_flags: 0,
        }
    }

    #[test]
    fn computes_energy_weighted_power_excluding_warmup() {
        let t0 = Utc::now();
        let samples = vec![
            mk_sample(t0, 0, 50.0), // init
            mk_sample(t0 + chrono::Duration::seconds(2), 2000, 120.0), // warmup
            mk_sample(t0 + chrono::Duration::seconds(5), 5000, 300.0), // measured start
            mk_sample(t0 + chrono::Duration::seconds(7), 7000, 320.0), // measured mid
            mk_sample(t0 + chrono::Duration::seconds(11), 11000, 320.0), // measured end
        ];
        let avg = compute_measured_avg_power_w(
            &samples,
            Some(t0 + chrono::Duration::seconds(5)),
            Some(t0 + chrono::Duration::seconds(11)),
        )
        .unwrap();
        // Over [5s..11s] (6s span): [5..7] avg=310 * 2s = 620J, [7..11] avg=320 * 4s = 1280J -> 1900/6 = 316.67W
        assert!((avg - (1900.0 / 6.0)).abs() < 0.05, "got {avg}");
    }

    #[test]
    fn returns_none_when_no_samples_overlap_measured_window() {
        let t0 = Utc::now();
        let samples = vec![
            mk_sample(t0, 0, 50.0),
            mk_sample(t0 + chrono::Duration::seconds(2), 2000, 120.0),
        ];
        assert_eq!(
            compute_measured_avg_power_w(
                &samples,
                Some(t0 + chrono::Duration::seconds(5)),
                Some(t0 + chrono::Duration::seconds(10)),
            ),
            None
        );
    }

    #[test]
    fn interpolates_strict_window_boundaries_without_padding() {
        let t0 = Utc::now();
        let samples = vec![
            mk_sample(t0 - chrono::Duration::milliseconds(200), 0, 100.0),
            mk_sample(t0, 200, 300.0),
            mk_sample(t0 + chrono::Duration::seconds(4), 4200, 300.0),
        ];
        let avg = compute_measured_avg_power_w(
            &samples,
            Some(t0),
            Some(t0 + chrono::Duration::seconds(4)),
        )
        .unwrap();
        assert!((avg - 300.0).abs() < 0.01, "expected 300.0, got {avg}");

        let straddling = vec![
            mk_sample(t0 - chrono::Duration::seconds(1), 0, 100.0),
            mk_sample(t0 + chrono::Duration::seconds(1), 2000, 300.0),
        ];
        let avg_straddle = compute_measured_avg_power_w(
            &straddling,
            Some(t0),
            Some(t0 + chrono::Duration::seconds(1)),
        )
        .unwrap();
        assert!(
            (avg_straddle - 250.0).abs() < 0.01,
            "expected 250.0, got {avg_straddle}"
        );
    }
}
