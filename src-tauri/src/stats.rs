use crate::models::{StatisticalSummary, TelemetrySample};

/// Computes descriptive statistics including Coefficient of Variation (CV%) per PRD §5.3.
pub fn compute_stats(values: &[f64]) -> StatisticalSummary {
    if values.is_empty() {
        return StatisticalSummary {
            count: 0,
            median: 0.0,
            mean: 0.0,
            min: 0.0,
            max: 0.0,
            std_dev: 0.0,
            cv_pct: 0.0,
            is_unstable: false,
            meets_repeatability_target: true,
        };
    }

    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let count = sorted.len();
    let min = sorted[0];
    let max = sorted[count - 1];
    let sum: f64 = sorted.iter().sum();
    let mean = sum / count as f64;
    let median = if count % 2 == 1 {
        sorted[count / 2]
    } else {
        (sorted[count / 2 - 1] + sorted[count / 2]) / 2.0
    };

    let variance = if count > 1 {
        sorted
            .iter()
            .map(|v| {
                let d = v - mean;
                d * d
            })
            .sum::<f64>()
            / count as f64
    } else {
        0.0
    };
    let std_dev = variance.sqrt();
    let cv_pct = if mean.abs() > f64::EPSILON {
        (std_dev / mean.abs()) * 100.0
    } else {
        0.0
    };

    StatisticalSummary {
        count,
        median,
        mean,
        min,
        max,
        std_dev,
        cv_pct,
        is_unstable: cv_pct > 5.0,
        meets_repeatability_target: cv_pct <= 3.0,
    }
}

/// Linear-interpolated percentile over a pre-sorted slice (`p` in `0.0..=100.0`).
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let clamped = p.clamp(0.0, 100.0);
    let rank = (clamped / 100.0) * (sorted.len() - 1) as f64;
    let low = rank.floor() as usize;
    let high = rank.ceil() as usize;
    if low == high {
        sorted[low]
    } else {
        let weight = rank - low as f64;
        sorted[low] * (1.0 - weight) + sorted[high] * weight
    }
}

/// Trapezoidal integration of board power (W) over elapsed milliseconds -> Watt-hours (Wh).
pub fn integrate_energy_wh(samples: &[TelemetrySample]) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut joules = 0.0;
    for pair in samples.windows(2) {
        let dt_ms = (pair[1].elapsed_ms - pair[0].elapsed_ms).max(0) as f64;
        let dt_s = dt_ms / 1000.0;
        let avg_w = (pair[0].power_w + pair[1].power_w) * 0.5;
        joules += avg_w * dt_s;
    }
    joules / 3600.0
}

#[derive(Debug, Clone, Copy)]
pub struct AbDelta {
    pub abs_delta: f64,
    pub pct_delta: f64,
    pub speedup: f64,
}

/// Computes absolute delta, relative % delta, and speedup multiplier per PRD §6.2.
/// For lower-is-better metrics (e.g. TTFT, wall time), speedup = baseline / challenger.
pub fn compute_ab_delta(baseline: f64, challenger: f64, higher_is_better: bool) -> AbDelta {
    let abs_delta = challenger - baseline;
    let pct_delta = if baseline.abs() > f64::EPSILON {
        ((challenger - baseline) / baseline) * 100.0
    } else {
        0.0
    };
    let speedup = if higher_is_better {
        if baseline.abs() > f64::EPSILON {
            challenger / baseline
        } else {
            1.0
        }
    } else if challenger.abs() > f64::EPSILON {
        baseline / challenger
    } else {
        1.0
    };
    AbDelta {
        abs_delta,
        pct_delta,
        speedup,
    }
}

#[derive(Debug, Clone)]
pub struct GamingMetricsSummary {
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
}

/// Derives PresentMon frame-time percentiles, low FPS, hitch counts, GPU Busy %, and FPS/W.
pub fn compute_gaming_summary(
    frame_times_ms: &[f64],
    gpu_active_ms: &[f64],
    avg_power_w: f64,
) -> GamingMetricsSummary {
    let valid: Vec<f64> = frame_times_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();

    if valid.is_empty() {
        return GamingMetricsSummary {
            duration_s: 0.0,
            frame_count: 0,
            avg_fps: 0.0,
            low_1pct_fps: 0.0,
            low_01pct_fps: 0.0,
            p50_ms: 0.0,
            p95_ms: 0.0,
            p99_ms: 0.0,
            p999_ms: 0.0,
            gpu_busy_pct: 0.0,
            stutter_count: 0,
            avg_power_w,
            fps_per_watt: 0.0,
        };
    }

    let total_ms: f64 = valid.iter().sum();
    let duration_s = total_ms / 1000.0;
    let avg_fps = valid.len() as f64 / duration_s;

    let mut sorted = valid.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let p50_ms = percentile(&sorted, 50.0);
    let p95_ms = percentile(&sorted, 95.0);
    let p99_ms = percentile(&sorted, 99.0);
    let p999_ms = percentile(&sorted, 99.9);

    let low_1pct_fps = if p99_ms > 0.0 { 1000.0 / p99_ms } else { 0.0 };
    let low_01pct_fps = if p999_ms > 0.0 { 1000.0 / p999_ms } else { 0.0 };

    // Hitch threshold: > 2x median frame time or > 33.3ms (PRD §4.3)
    let stutter_count = valid
        .iter()
        .filter(|&&ft| ft > (p50_ms * 2.0) || ft > 33.3)
        .count() as i64;

    let gpu_busy_pct = if !gpu_active_ms.is_empty() {
        let ratios: Vec<f64> = frame_times_ms
            .iter()
            .zip(gpu_active_ms.iter())
            .filter(|(ft, act)| ft.is_finite() && **ft > 0.0 && act.is_finite() && **act >= 0.0)
            .map(|(ft, act)| (*act / *ft * 100.0).clamp(0.0, 100.0))
            .collect();
        if ratios.is_empty() {
            0.0
        } else {
            ratios.iter().sum::<f64>() / ratios.len() as f64
        }
    } else {
        0.0
    };

    let fps_per_watt = if avg_power_w > f64::EPSILON {
        avg_fps / avg_power_w
    } else {
        0.0
    };

    GamingMetricsSummary {
        duration_s,
        frame_count: valid.len() as i64,
        avg_fps,
        low_1pct_fps,
        low_01pct_fps,
        p50_ms,
        p95_ms,
        p99_ms,
        p999_ms,
        gpu_busy_pct,
        stutter_count,
        avg_power_w,
        fps_per_watt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_calculates_median_and_cv() {
        let s = compute_stats(&[100.0, 102.0, 98.0]);
        assert_eq!(s.count, 3);
        assert!((s.median - 100.0).abs() < 1e-6);
        assert!((s.mean - 100.0).abs() < 1e-6);
        assert!(s.cv_pct < 3.0);
        assert!(s.meets_repeatability_target);
        assert!(!s.is_unstable);

        let noisy = compute_stats(&[100.0, 120.0, 80.0]);
        assert!(noisy.is_unstable);
        assert!(!noisy.meets_repeatability_target);
    }

    #[test]
    fn energy_integration_matches_trapezoid() {
        let mk = |elapsed_ms: i64, power_w: f64| TelemetrySample {
            id: 0,
            run_id: None,
            elapsed_ms,
            timestamp_utc: String::new(),
            provider: "sim".into(),
            gpu_temp_c: 50.0,
            hotspot_temp_c: 60.0,
            mem_temp_c: None,
            power_w,
            core_clock_mhz: 2000.0,
            mem_clock_mhz: 2000.0,
            fan_rpm: None,
            fan_pct: None,
            gpu_util_pct: 100.0,
            vram_used_mb: 8000.0,
            cpu_temp_c: None,
            cpu_power_w: None,
            cpu_util_pct: None,
            ram_used_gb: None,
            throttle_flags: 0,
        };
        // 3600 seconds at 100W = 100 Wh
        let wh = integrate_energy_wh(&[mk(0, 100.0), mk(3_600_000, 100.0)]);
        assert!((wh - 100.0).abs() < 1e-6);
    }

    #[test]
    fn gaming_summary_flags_stutters_and_lows() {
        let mut frames = vec![10.0; 98];
        frames.push(20.0);
        frames.push(40.0); // > 2x p50 and > 33.3ms
        let gpu_active = vec![9.0; 100];
        let summary = compute_gaming_summary(&frames, &gpu_active, 250.0);
        assert_eq!(summary.frame_count, 100);
        assert!(summary.avg_fps > 90.0 && summary.avg_fps < 100.0);
        assert_eq!(summary.stutter_count, 1);
        assert!(summary.gpu_busy_pct > 85.0 && summary.gpu_busy_pct < 92.0);
        assert!(summary.low_1pct_fps < summary.avg_fps);
        assert!(summary.fps_per_watt > 0.3);
    }

    #[test]
    fn ab_delta_handles_higher_and_lower_better() {
        let up = compute_ab_delta(50.0, 100.0, true);
        assert!((up.abs_delta - 50.0).abs() < 1e-6);
        assert!((up.pct_delta - 100.0).abs() < 1e-6);
        assert!((up.speedup - 2.0).abs() < 1e-6);

        let down = compute_ab_delta(40.0, 20.0, false);
        assert!((down.abs_delta - -20.0).abs() < 1e-6);
        assert!((down.pct_delta - -50.0).abs() < 1e-6);
        assert!((down.speedup - 2.0).abs() < 1e-6);
    }
}
