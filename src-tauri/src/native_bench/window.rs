use super::renderer::{apply_gpu_timings, build_hud_lines, HudUpdate, NativeRenderer};
use super::{
    emit_event, wgpu_backend_display_name, write_frames_csv, CsvMeta, FrameSample,
    NativeBenchConfig, NativeBenchEvent, NativeBenchResult,
};
use crate::stats::compute_gaming_summary;
use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

struct BenchWindowState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: NativeRenderer,
    adapter_name: String,
    driver_info: String,
    api_name: String,
    present_mode_label: String,
    sync_interval: i32,
    effective_vsync: bool,
    start_at: Instant,
    last_frame_at: Instant,
    last_emit_at: Instant,
    samples: Vec<FrameSample>,
    frame_to_sample: HashMap<u64, usize>,
    next_frame_id: u64,
    measuring_started_emitted: bool,
    surface_interrupted: bool,
    interrupted_since: Option<Instant>,
    total_frames: u64,
    rolling_fps: f64,
    rolling_ft_ms: f64,
}

struct BenchApp {
    config: NativeBenchConfig,
    csv_path: PathBuf,
    out_path: PathBuf,
    max_frames: Option<u64>,
    abort_flag: Arc<AtomicBool>,
    state: Option<BenchWindowState>,
    outcome: Option<Result<NativeBenchResult, String>>,
    finished: bool,
}

impl BenchApp {
    fn finish_with(&mut self, event_loop: &ActiveEventLoop, res: Result<NativeBenchResult, String>) {
        if !self.finished {
            self.finished = true;
            self.outcome = Some(res);
            event_loop.exit();
        }
    }

    fn complete_run(&mut self, event_loop: &ActiveEventLoop) {
        let Some(mut st) = self.state.take() else {
            self.finish_with(event_loop, Err("Renderer state missing at completion.".to_string()));
            return;
        };

        let final_timings = st.renderer.drain_timestamps();
        apply_gpu_timings(&mut st.samples, &st.frame_to_sample, &final_timings);

        let meta = CsvMeta {
            api_name: st.api_name.clone(),
            scene_key: self.config.scene.as_key().to_string(),
            present_mode: st.present_mode_label.clone(),
            sync_interval: st.sync_interval,
            render_width: st.renderer.render_w,
            render_height: st.renderer.render_h,
            output_width: st.renderer.target_w,
            output_height: st.renderer.target_h,
            upscaler_label: self.config.upscaler_summary_label(),
        };

        let write_res = (|| -> Result<NativeBenchResult, String> {
            write_frames_csv(&self.csv_path, &meta, &st.samples)?;
            let fts: Vec<f64> = st.samples.iter().map(|s| s.frame_time_ms).collect();
            let gpu_acts: Vec<f64> = st
                .samples
                .iter()
                .map(|s| s.gpu_active_ms.unwrap_or(f64::NAN))
                .collect();
            let summary = compute_gaming_summary(&fts, &gpu_acts, 0.0);
            let result = NativeBenchResult::from_summary(
                &self.config,
                &meta,
                &st.adapter_name,
                &st.driver_info,
                st.renderer.supports_timestamps,
                st.renderer.effective_msaa,
                st.effective_vsync,
                &self.csv_path,
                &summary,
            );
            if let Some(parent) = self.out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating output directory: {e}"))?;
            }
            let json = serde_json::to_string_pretty(&result)
                .map_err(|e| format!("Failed serializing benchmark result: {e}"))?;
            std::fs::write(&self.out_path, json)
                .map_err(|e| format!("Failed writing benchmark result: {e}"))?;
            Ok(result)
        })();

        self.finish_with(event_loop, write_res);
    }

    fn handle_deadline_if_elapsed(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let Some(st) = self.state.as_ref() else {
            return false;
        };
        let elapsed = st.start_at.elapsed();
        let warmup_dur = Duration::from_secs(self.config.warmup_s as u64);
        let measure_dur = Duration::from_secs(self.config.duration_s as u64);
        if elapsed < warmup_dur || elapsed.saturating_sub(warmup_dur) < measure_dur {
            return false;
        }
        if st.samples.is_empty() {
            self.finish_with(
                event_loop,
                Err("Benchmark window remained minimized or occluded for the entire measurement period.".to_string()),
            );
        } else {
            self.complete_run(event_loop);
        }
        true
    }

    fn init_surface(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let (target_w, target_h) = self.config.parse_output_resolution();
        let mut attrs = Window::default_attributes()
            .with_title(format!(
                "Tach Raster Bench — {} ({} · {})",
                self.config.scene.display_name(),
                self.config.api.display_name(),
                self.config.resolution
            ))
            .with_inner_size(PhysicalSize::new(target_w, target_h))
            .with_resizable(true);
        if self.config.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .map_err(|e| format!("Failed creating native benchmark window: {e}"))?,
        );

        let mut inst_desc =
            wgpu::InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle()));
        inst_desc.backends = self.config.api.to_wgpu_backends();
        inst_desc.flags = wgpu::InstanceFlags::empty();
        let instance = wgpu::Instance::new(inst_desc);

        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("Failed creating native graphics surface: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| {
            format!(
                "No compatible native GPU adapter found for {}: {e}",
                self.config.api.display_name()
            )
        })?;

        let info = adapter.get_info();
        let supports_ts = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let required_features = if supports_ts {
            wgpu::Features::TIMESTAMP_QUERY
        } else {
            wgpu::Features::empty()
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tach_window_device"),
            required_features,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            experimental_features: wgpu::ExperimentalFeatures::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            default_queue: wgpu::QueueDescriptor::default(),
        }))
        .map_err(|e| format!("Failed creating wgpu device: {e}"))?;

        let win_size = window.inner_size();
        let swap_w = win_size.width.max(1);
        let swap_h = win_size.height.max(1);
        let mut surface_config = surface
            .get_default_config(&adapter, swap_w, swap_h)
            .ok_or_else(|| "Surface is incompatible with selected GPU adapter.".to_string())?;

        let caps = surface.get_capabilities(&adapter);
        let chosen_mode = if self.config.vsync {
            [
                wgpu::PresentMode::Fifo,
                wgpu::PresentMode::FifoRelaxed,
                wgpu::PresentMode::AutoVsync,
            ]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .or_else(|| caps.present_modes.first().copied())
            .unwrap_or(wgpu::PresentMode::Fifo)
        } else {
            [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
                .into_iter()
                .find(|m| caps.present_modes.contains(m))
                .unwrap_or(wgpu::PresentMode::Fifo)
        };
        surface_config.present_mode = chosen_mode;
        surface_config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &surface_config);

        let renderer = NativeRenderer::new(
            &adapter,
            device,
            queue,
            self.config.clone(),
            surface_config.format,
            supports_ts,
        )?;

        let api_name = wgpu_backend_display_name(info.backend).to_string();
        let upscaler_label = self.config.upscaler_summary_label();
        let (present_mode_label, sync_interval, effective_vsync) = match chosen_mode {
            wgpu::PresentMode::Immediate => ("Immediate / Unlocked".to_string(), 0, false),
            wgpu::PresentMode::Mailbox => ("Mailbox / Uncapped".to_string(), 0, false),
            wgpu::PresentMode::FifoRelaxed => ("FifoRelaxed / Adaptive VSync".to_string(), 1, true),
            _ => (
                if self.config.vsync {
                    "Fifo / VSync".to_string()
                } else {
                    "Fifo / VSync (Driver Capped)".to_string()
                },
                1,
                true,
            ),
        };

        emit_event(&NativeBenchEvent::Started {
            api: api_name.clone(),
            adapter: info.name.clone(),
            render_resolution: format!("{}x{}", renderer.render_w, renderer.render_h),
            output_resolution: format!("{}x{}", renderer.target_w, renderer.target_h),
            upscaler: upscaler_label,
            warmup_s: self.config.warmup_s,
            duration_s: self.config.duration_s,
        });

        let now = Instant::now();
        self.state = Some(BenchWindowState {
            window,
            surface,
            surface_config,
            renderer,
            adapter_name: info.name,
            driver_info: info.driver_info,
            api_name,
            present_mode_label,
            sync_interval,
            effective_vsync,
            start_at: now,
            last_frame_at: now,
            last_emit_at: now,
            samples: Vec::with_capacity(4096),
            frame_to_sample: HashMap::with_capacity(4096),
            next_frame_id: 0,
            measuring_started_emitted: false,
            surface_interrupted: false,
            interrupted_since: None,
            total_frames: 0,
            rolling_fps: 0.0,
            rolling_ft_ms: 0.0,
        });

        Ok(())
    }
}

impl ApplicationHandler for BenchApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() || self.finished {
            return;
        }
        if let Err(err) = self.init_surface(event_loop) {
            self.finish_with(event_loop, Err(err));
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.abort_flag.store(true, Ordering::SeqCst);
                self.finish_with(event_loop, Err("ABORTED".to_string()));
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                self.abort_flag.store(true, Ordering::SeqCst);
                self.finish_with(event_loop, Err("ABORTED".to_string()));
            }
            WindowEvent::Resized(new_size) => {
                if let Some(st) = self.state.as_mut() {
                    if new_size.width > 0 && new_size.height > 0 {
                        st.surface_config.width = new_size.width;
                        st.surface_config.height = new_size.height;
                        st.surface.configure(&st.renderer.device, &st.surface_config);
                        st.surface_interrupted = true;
                        st.interrupted_since.get_or_insert_with(Instant::now);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if self.finished {
                    return;
                }
                if self.abort_flag.load(Ordering::Relaxed) {
                    self.finish_with(event_loop, Err("ABORTED".to_string()));
                    return;
                }
                if self.handle_deadline_if_elapsed(event_loop) {
                    return;
                }

                let mut done = false;
                let mut interrupt_error: Option<String> = None;
                if let Some(st) = self.state.as_mut() {
                    let warmup_dur = Duration::from_secs(self.config.warmup_s as u64);
                    let measure_dur = Duration::from_secs(self.config.duration_s as u64);

                    let frame_tex = match st.surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(tex)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
                        wgpu::CurrentSurfaceTexture::Outdated
                        | wgpu::CurrentSurfaceTexture::Lost => {
                            st.surface.configure(&st.renderer.device, &st.surface_config);
                            st.surface_interrupted = true;
                            st.interrupted_since.get_or_insert_with(Instant::now);
                            return;
                        }
                        wgpu::CurrentSurfaceTexture::Timeout
                        | wgpu::CurrentSurfaceTexture::Occluded => {
                            st.surface_interrupted = true;
                            let since = *st.interrupted_since.get_or_insert_with(Instant::now);
                            let in_warmup = st.start_at.elapsed() < warmup_dur;
                            if !in_warmup && since.elapsed() >= Duration::from_secs(2) {
                                interrupt_error = Some(
                                    "Benchmark window was minimized or occluded during measurement; keep the window visible for an accurate run."
                                        .to_string(),
                                );
                            }
                            if let Some(err) = interrupt_error.take() {
                                self.finish_with(event_loop, Err(err));
                            }
                            return;
                        }
                        wgpu::CurrentSurfaceTexture::Validation => {
                            self.finish_with(
                                event_loop,
                                Err("Surface validation error during frame acquire.".to_string()),
                            );
                            return;
                        }
                    };

                    let recovered_from_interrupt = st.surface_interrupted;
                    if st.surface_interrupted {
                        st.surface_interrupted = false;
                        st.interrupted_since = None;
                        st.last_frame_at = Instant::now();
                    }

                    let elapsed = st.start_at.elapsed();
                    let in_warmup = elapsed < warmup_dur;
                    if !in_warmup && !st.measuring_started_emitted {
                        st.measuring_started_emitted = true;
                        emit_event(&NativeBenchEvent::MeasuringStarted);
                    }
                    let measured_elapsed = elapsed.saturating_sub(warmup_dur);
                    let phase_upper = if in_warmup { "WARMUP" } else { "MEASURING" };
                    let progress_frac = if in_warmup {
                        0.0
                    } else {
                        (measured_elapsed.as_secs_f64() / measure_dur.as_secs_f64().max(1.0))
                            .clamp(0.0, 1.0) as f32
                    };

                    let should_emit = st.last_emit_at.elapsed() >= Duration::from_millis(250);
                    let hud_update = if self.config.show_overlay && (should_emit || st.total_frames == 0) {
                        Some(HudUpdate {
                            lines: build_hud_lines(
                                &st.api_name,
                                self.config.scene.display_name(),
                                st.renderer.render_w,
                                st.renderer.render_h,
                                st.renderer.target_w,
                                st.renderer.target_h,
                                &self.config.upscaler_summary_label(),
                                phase_upper,
                                st.rolling_fps,
                                st.rolling_ft_ms,
                                measured_elapsed.as_secs_f64(),
                                self.config.duration_s as f64,
                            ),
                            progress_frac,
                        })
                    } else {
                        None
                    };

                    let view = frame_tex
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    let frame_id = st.next_frame_id;
                    st.next_frame_id += 1;
                    let timings = st.renderer.render_frame(
                        &view,
                        st.surface_config.width,
                        st.surface_config.height,
                        elapsed.as_secs_f32(),
                        hud_update.as_ref(),
                        frame_id,
                    );
                    apply_gpu_timings(&mut st.samples, &st.frame_to_sample, &timings);
                    st.renderer.queue.present(frame_tex);

                    let now = Instant::now();
                    let dt_ms = now.duration_since(st.last_frame_at).as_secs_f64() * 1000.0;
                    st.last_frame_at = now;
                    st.total_frames += 1;

                    if !recovered_from_interrupt
                        && st.total_frames > 1
                        && dt_ms.is_finite()
                        && dt_ms > 0.0
                    {
                        st.rolling_ft_ms = if st.rolling_ft_ms > 0.0 {
                            st.rolling_ft_ms * 0.85 + dt_ms * 0.15
                        } else {
                            dt_ms
                        };
                        st.rolling_fps = 1000.0 / st.rolling_ft_ms.max(0.01);
                        if !in_warmup {
                            let sample_idx = st.samples.len();
                            st.samples.push(FrameSample {
                                frame_time_ms: dt_ms,
                                gpu_active_ms: None,
                            });
                            st.frame_to_sample.insert(frame_id, sample_idx);
                        }
                    }

                    if should_emit {
                        st.last_emit_at = now;
                        emit_event(&NativeBenchEvent::Progress {
                            phase: if in_warmup {
                                "warmup".to_string()
                            } else {
                                "measuring".to_string()
                            },
                            elapsed_s: measured_elapsed.as_secs_f64(),
                            total_s: self.config.duration_s as f64,
                            fps: st.rolling_fps,
                            frame_time_ms: st.rolling_ft_ms,
                            frames: st.samples.len() as u64,
                        });
                    }

                    let hit_limit = self
                        .max_frames
                        .map(|max| st.total_frames >= max)
                        .unwrap_or(false);
                    if hit_limit || (!in_warmup && measured_elapsed >= measure_dur) {
                        done = true;
                    }
                }

                if done {
                    self.complete_run(event_loop);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.finished {
            return;
        }
        if self.abort_flag.load(Ordering::Relaxed) {
            self.finish_with(event_loop, Err("ABORTED".to_string()));
            return;
        }
        if self.handle_deadline_if_elapsed(event_loop) {
            return;
        }
        if let Some(st) = self.state.as_ref() {
            if st.surface_interrupted {
                if let Some(since) = st.interrupted_since {
                    let in_warmup = st.start_at.elapsed() < Duration::from_secs(self.config.warmup_s as u64);
                    if !in_warmup && since.elapsed() >= Duration::from_secs(2) {
                        self.finish_with(
                            event_loop,
                            Err("Benchmark window was minimized or occluded during measurement; keep the window visible for an accurate run.".to_string()),
                        );
                        return;
                    }
                }
            }
            st.window.request_redraw();
        }
    }
}

/// Launches the dedicated native OS window via `winit 0.30` and runs the uncapped `wgpu` benchmark loop.
pub fn run_windowed_worker(
    config: NativeBenchConfig,
    csv_path: &Path,
    out_path: &Path,
    max_frames: Option<u64>,
) -> Result<NativeBenchResult, String> {
    let abort_flag = Arc::new(AtomicBool::new(false));
    let stdin_abort = abort_flag.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut reader = std::io::BufReader::new(stdin.lock());
        let mut buf = String::new();
        loop {
            buf.clear();
            match reader.read_line(&mut buf) {
                Ok(0) => {
                    // Parent process closed stdin pipe -> stop benchmark cleanly
                    stdin_abort.store(true, Ordering::SeqCst);
                    break;
                }
                Ok(_) => {
                    if buf.trim().eq_ignore_ascii_case("abort") {
                        stdin_abort.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let event_loop = EventLoop::new().map_err(|e| format!("Failed creating winit event loop: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = BenchApp {
        config,
        csv_path: csv_path.to_path_buf(),
        out_path: out_path.to_path_buf(),
        max_frames,
        abort_flag,
        state: None,
        outcome: None,
        finished: false,
    };

    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("Native window event loop error: {e}"))?;

    app.outcome
        .unwrap_or_else(|| Err("Native benchmark exited without producing a result.".to_string()))
}
