use crate::db::Database;
use crate::models::{TelemetrySample, ThermalAlertEvent};
use chrono::Utc;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::System;
use tauri::{AppHandle, Emitter};

const RING_CAPACITY: usize = 120;

/// Tracks consecutive thermal threshold exceedance per PRD §9.4.
pub struct ThermalGuardrail {
    overheat_started: Option<Instant>,
    triggered: bool,
}

impl ThermalGuardrail {
    pub fn new() -> Self {
        Self {
            overheat_started: None,
            triggered: false,
        }
    }

    /// Evaluates a sample at `now`. Returns `Some(elapsed_secs)` when threshold is exceeded
    /// continuously for >= `hold_seconds`.
    pub fn evaluate(
        &mut self,
        gpu_temp_c: f64,
        hotspot_temp_c: f64,
        core_limit_c: f64,
        hotspot_limit_c: f64,
        hold_seconds: u64,
        now: Instant,
    ) -> Option<f64> {
        let hot = gpu_temp_c > core_limit_c || hotspot_temp_c > hotspot_limit_c;
        if !hot {
            self.overheat_started = None;
            self.triggered = false;
            return None;
        }
        let start = *self.overheat_started.get_or_insert(now);
        let elapsed = now.duration_since(start).as_secs_f64();
        if elapsed >= hold_seconds as f64 && !self.triggered {
            self.triggered = true;
            return Some(elapsed);
        }
        None
    }
}

impl Default for ThermalGuardrail {
    fn default() -> Self {
        Self::new()
    }
}

pub struct TelemetryShared {
    pub history: Mutex<VecDeque<TelemetrySample>>,
    pub active_run_id: Mutex<Option<(String, Instant)>>,
    pub workload_active: AtomicBool,
}

impl TelemetryShared {
    pub fn new() -> Self {
        Self {
            history: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)),
            active_run_id: Mutex::new(None),
            workload_active: AtomicBool::new(false),
        }
    }

    pub fn latest(&self) -> Option<TelemetrySample> {
        self.history.lock().ok()?.back().cloned()
    }

    pub fn snapshot(&self) -> Vec<TelemetrySample> {
        self.history
            .lock()
            .map(|h| h.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_active_run(&self, run_id: Option<String>) {
        if let Ok(mut guard) = self.active_run_id.lock() {
            *guard = run_id.map(|id| (id, Instant::now()));
        }
    }

    pub fn set_workload_active(&self, active: bool) {
        self.workload_active.store(active, Ordering::Relaxed);
    }
}

impl Default for TelemetryShared {
    fn default() -> Self {
        Self::new()
    }
}

pub fn spawn_telemetry_loop(
    app: AppHandle,
    db: Arc<Database>,
    shared: Arc<TelemetryShared>,
    abort_flag: Arc<AtomicBool>,
) {
    tauri::async_runtime::spawn(async move {
        let mut sys = System::new();
        let mut guardrail = ThermalGuardrail::new();
        let mut heat_factor: f64 = 0.0;
        let mut seq: i64 = 0;

        loop {
            let settings = db.get_settings().unwrap_or_default();
            let interval_ms = settings.polling_interval_ms.clamp(250, 2000);
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;

            // Only emit synthetic GPU telemetry when simulation mode is explicitly enabled.
            if settings.sensor_provider != "simulated" {
                continue;
            }

            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let cpu_util = sys.global_cpu_usage() as f64;
            let ram_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

            let loaded = shared.workload_active.load(Ordering::Relaxed);
            if loaded {
                heat_factor = (heat_factor + 0.08).min(1.0);
            } else {
                heat_factor = (heat_factor - 0.05).max(0.0);
            }

            seq += 1;
            let wave = (seq as f64 * 0.35).sin();
            let gpu_temp_c = 41.5 + heat_factor * 31.0 + wave * 0.9;
            let hotspot_temp_c = gpu_temp_c + 8.5 + heat_factor * 9.5 + wave * 0.6;
            let power_w = 34.0 + heat_factor * 265.0 + wave * 4.5;
            let gpu_util_pct = if loaded {
                (94.0 + wave * 3.0).clamp(0.0, 100.0)
            } else {
                (3.0 + wave.abs() * 2.5).clamp(0.0, 100.0)
            };

            let active_run = shared
                .active_run_id
                .lock()
                .ok()
                .and_then(|g| g.clone());

            let (run_id, elapsed_ms) = match active_run {
                Some((id, started)) => (Some(id), started.elapsed().as_millis() as i64),
                None => (None, seq * interval_ms as i64),
            };

            let sample = TelemetrySample {
                id: seq,
                run_id: run_id.clone(),
                elapsed_ms,
                timestamp_utc: Utc::now().to_rfc3339(),
                provider: if settings.sensor_provider == "auto" {
                    "simulated".to_string()
                } else {
                    settings.sensor_provider.clone()
                },
                gpu_temp_c: (gpu_temp_c * 10.0).round() / 10.0,
                hotspot_temp_c: (hotspot_temp_c * 10.0).round() / 10.0,
                mem_temp_c: Some(((gpu_temp_c + 11.0) * 10.0).round() / 10.0),
                power_w: (power_w * 10.0).round() / 10.0,
                core_clock_mhz: (420.0 + heat_factor * 2120.0 + wave * 18.0).round(),
                mem_clock_mhz: if loaded { 2250.0 } else { 909.0 },
                fan_rpm: Some(if heat_factor < 0.12 {
                    0
                } else {
                    (920.0 + heat_factor * 1150.0).round() as i64
                }),
                fan_pct: Some(((heat_factor * 68.0).max(0.0) * 10.0).round() / 10.0),
                gpu_util_pct: (gpu_util_pct * 10.0).round() / 10.0,
                vram_used_mb: (1480.0 + heat_factor * 8340.0).round(),
                cpu_temp_c: Some((45.0 + heat_factor * 19.0).round()),
                cpu_power_w: Some((28.0 + heat_factor * 38.0).round()),
                cpu_util_pct: Some((cpu_util * 10.0).round() / 10.0),
                ram_used_gb: Some((ram_gb * 10.0).round() / 10.0),
                throttle_flags: 0,
            };

            if let Ok(mut hist) = shared.history.lock() {
                if hist.len() >= RING_CAPACITY {
                    hist.pop_front();
                }
                hist.push_back(sample.clone());
            }

            if let Some(ref rid) = run_id {
                let _ = db.insert_telemetry_sample(rid, &sample);
            }

            if let Some(duration_s) = guardrail.evaluate(
                sample.gpu_temp_c,
                sample.hotspot_temp_c,
                settings.thermal_core_limit_c,
                settings.thermal_hotspot_limit_c,
                settings.thermal_hold_seconds,
                Instant::now(),
            ) {
                abort_flag.store(true, Ordering::SeqCst);
                let alert = ThermalAlertEvent {
                    gpu_temp_c: sample.gpu_temp_c,
                    hotspot_temp_c: sample.hotspot_temp_c,
                    limit_core_c: settings.thermal_core_limit_c,
                    limit_hotspot_c: settings.thermal_hotspot_limit_c,
                    duration_s,
                    timestamp_utc: Utc::now().to_rfc3339(),
                    message: format!(
                        "Thermal safety shutoff triggered: Core {:.1}°C / Hotspot {:.1}°C exceeded limit for {:.1}s.",
                        sample.gpu_temp_c, sample.hotspot_temp_c, duration_s
                    ),
                };
                let _ = app.emit("run:thermal_alert", alert);
            }

            let _ = app.emit("telemetry:sample", sample);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermal_guardrail_requires_consecutive_3s_exceedance() {
        let mut g = ThermalGuardrail::new();
        let t0 = Instant::now();
        // Transient spike at 97C for 2s does NOT trigger
        assert!(g.evaluate(97.0, 102.0, 95.0, 110.0, 3, t0).is_none());
        assert!(g.evaluate(97.0, 102.0, 95.0, 110.0, 3, t0 + Duration::from_secs(2)).is_none());
        // Cooldown resets timer
        assert!(g.evaluate(88.0, 96.0, 95.0, 110.0, 3, t0 + Duration::from_secs(3)).is_none());
        // New sustained exceedance triggers after 3s
        let t1 = t0 + Duration::from_secs(4);
        assert!(g.evaluate(96.0, 112.0, 95.0, 110.0, 3, t1).is_none());
        assert!(g.evaluate(96.0, 112.0, 95.0, 110.0, 3, t1 + Duration::from_secs(3)).is_some());
    }
}
