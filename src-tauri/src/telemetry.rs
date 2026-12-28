use crate::db::Database;
use crate::models::{AppSettings, TelemetrySample, ThermalAlertEvent};
use chrono::Utc;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::System;
use tauri::{AppHandle, Emitter};

const RING_CAPACITY: usize = 120;
const PROVIDER_RETRY_COOLDOWN: Duration = Duration::from_secs(15);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

#[derive(Debug, Clone, Default)]
pub struct RawGpuReading {
    pub provider: String,
    pub gpu_temp_c: f64,
    pub hotspot_temp_c: f64,
    pub mem_temp_c: Option<f64>,
    pub power_w: f64,
    pub core_clock_mhz: f64,
    pub mem_clock_mhz: f64,
    pub fan_rpm: Option<i64>,
    pub fan_pct: Option<f64>,
    pub gpu_util_pct: f64,
    pub vram_used_mb: f64,
    pub throttle_flags: i64,
}

#[derive(Debug, Default)]
pub struct ProviderState {
    nvidia_smi_path: Option<PathBuf>,
    nvidia_backoff_until: Option<Instant>,
    rocm_backoff_until: Option<Instant>,
    lhm_http_backoff_until: Option<Instant>,
    #[cfg_attr(not(windows), allow(dead_code))]
    lhm_backoff_until: Option<Instant>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    sysfs_backoff_until: Option<Instant>,
}

impl ProviderState {
    fn can_try(backoff: &Option<Instant>, now: Instant) -> bool {
        backoff.map(|t| now >= t).unwrap_or(true)
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn parse_opt_f64(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty()
        || s.eq_ignore_ascii_case("n/a")
        || s.eq_ignore_ascii_case("[n/a]")
        || s.to_ascii_lowercase().contains("not supported")
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Parses a single CSV line from:
/// `nvidia-smi --query-gpu=temperature.gpu,power.draw,clocks.current.graphics,clocks.current.memory,fan.speed,utilization.gpu,memory.used --format=csv,noheader,nounits`
pub fn parse_nvidia_smi_csv(output: &str) -> Option<RawGpuReading> {
    let line = output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?;
    let cols: Vec<&str> = line.split(',').collect();
    if cols.len() < 7 {
        return None;
    }

    let gpu_temp_c = parse_opt_f64(cols[0]);
    let power_w = parse_opt_f64(cols[1]);
    let core_clock_mhz = parse_opt_f64(cols[2]);
    let mem_clock_mhz = parse_opt_f64(cols[3]);
    let fan_pct = parse_opt_f64(cols[4]);
    let gpu_util_pct = parse_opt_f64(cols[5]);
    let vram_used_mb = parse_opt_f64(cols[6]);

    // Require at least temperature or core clock to consider the reading valid.
    if gpu_temp_c.is_none() && core_clock_mhz.is_none() {
        return None;
    }

    let temp = round1(gpu_temp_c.unwrap_or(0.0));
    Some(RawGpuReading {
        provider: "nvml".to_string(),
        gpu_temp_c: temp,
        // nvidia-smi does not expose a separate hotspot sensor on most GPUs; mirror measured core temp.
        hotspot_temp_c: temp,
        mem_temp_c: None,
        power_w: round1(power_w.unwrap_or(0.0)),
        core_clock_mhz: core_clock_mhz.unwrap_or(0.0).round(),
        mem_clock_mhz: mem_clock_mhz.unwrap_or(0.0).round(),
        fan_rpm: None,
        fan_pct: fan_pct.map(round1),
        gpu_util_pct: round1(gpu_util_pct.unwrap_or(0.0).clamp(0.0, 100.0)),
        vram_used_mb: vram_used_mb.unwrap_or(0.0).round(),
        throttle_flags: 0,
    })
}

fn find_nvidia_smi_path(cached: &mut Option<PathBuf>) -> PathBuf {
    if let Some(ref path) = cached {
        return path.clone();
    }
    #[cfg(windows)]
    {
        for candidate in [
            r"C:\Windows\System32\nvidia-smi.exe",
            r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe",
        ] {
            let p = PathBuf::from(candidate);
            if p.exists() {
                *cached = Some(p.clone());
                return p;
            }
        }
    }
    PathBuf::from("nvidia-smi")
}

fn make_command(program: &PathBuf) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn poll_nvidia_smi(state: &mut ProviderState, now: Instant) -> Option<RawGpuReading> {
    if !ProviderState::can_try(&state.nvidia_backoff_until, now) {
        return None;
    }
    let path = find_nvidia_smi_path(&mut state.nvidia_smi_path);
    let output = make_command(&path)
        .args([
            "--query-gpu=temperature.gpu,power.draw,clocks.current.graphics,clocks.current.memory,fan.speed,utilization.gpu,memory.used",
            "--format=csv,noheader,nounits",
        ])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(reading) = parse_nvidia_smi_csv(&stdout) {
                state.nvidia_backoff_until = None;
                return Some(reading);
            }
            state.nvidia_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
        _ => {
            state.nvidia_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
    }
}

/// Parses JSON output from `rocm-smi --showtemp --showpower --showclocks --showuse --showmemuse --showfan --json`.
pub fn parse_rocm_smi_json(stdout: &str) -> Option<RawGpuReading> {
    let root: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let obj = root.as_object()?;
    let card = obj
        .iter()
        .find(|(k, v)| k.to_ascii_lowercase().starts_with("card") && v.is_object())
        .and_then(|(_, v)| v.as_object())?;

    let read_num = |needles: &[&str]| -> Option<f64> {
        for (k, v) in card {
            let kl = k.to_ascii_lowercase();
            if needles.iter().all(|n| kl.contains(n)) {
                let s = match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                // Strip units like "MHz" or parentheses like "(1850Mhz)"
                let cleaned = s
                    .trim()
                    .trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-');
                if let Some(val) = parse_opt_f64(cleaned) {
                    return Some(val);
                }
            }
        }
        None
    };

    let parse_clock_mhz = |needles: &[&str]| -> Option<f64> {
        for (k, v) in card {
            let kl = k.to_ascii_lowercase();
            if needles.iter().all(|n| kl.contains(n)) {
                let s = v.as_str()?;
                let source = match (s.find('('), s.rfind(')')) {
                    (Some(open), Some(close)) if close > open + 1 => &s[open + 1..close],
                    _ => s,
                };
                let digits: String = source
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Some(val) = parse_opt_f64(&digits) {
                    return Some(val);
                }
            }
        }
        None
    };

    let edge_temp = read_num(&["temperature", "edge"])
        .or_else(|| read_num(&["temp", "edge"]));
    let hotspot_temp = read_num(&["temperature", "junction"])
        .or_else(|| read_num(&["temperature", "hotspot"]))
        .or(edge_temp);
    let mem_temp = read_num(&["temperature", "memory"]);
    let power_w = read_num(&["power"]);
    let core_clock = parse_clock_mhz(&["sclk"]).or_else(|| read_num(&["sclk"]));
    let mem_clock = parse_clock_mhz(&["mclk"]).or_else(|| read_num(&["mclk"]));
    let gpu_util = read_num(&["gpu use"]);
    let fan_pct = read_num(&["fan speed", "%"]).or_else(|| read_num(&["fan", "pct"]));

    if edge_temp.is_none() && core_clock.is_none() {
        return None;
    }

    let core_t = round1(edge_temp.unwrap_or(0.0));
    Some(RawGpuReading {
        provider: "rocm".to_string(),
        gpu_temp_c: core_t,
        hotspot_temp_c: round1(hotspot_temp.unwrap_or(core_t)),
        mem_temp_c: mem_temp.map(round1),
        power_w: round1(power_w.unwrap_or(0.0)),
        core_clock_mhz: core_clock.unwrap_or(0.0).round(),
        mem_clock_mhz: mem_clock.unwrap_or(0.0).round(),
        fan_rpm: None,
        fan_pct: fan_pct.map(round1),
        gpu_util_pct: round1(gpu_util.unwrap_or(0.0).clamp(0.0, 100.0)),
        vram_used_mb: 0.0,
        throttle_flags: 0,
    })
}

fn poll_rocm_smi(state: &mut ProviderState, now: Instant) -> Option<RawGpuReading> {
    if !ProviderState::can_try(&state.rocm_backoff_until, now) {
        return None;
    }
    let program = PathBuf::from("rocm-smi");
    let output = make_command(&program)
        .args([
            "--showtemp",
            "--showpower",
            "--showclocks",
            "--showuse",
            "--showfan",
            "--json",
        ])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(reading) = parse_rocm_smi_json(&stdout) {
                state.rocm_backoff_until = None;
                return Some(reading);
            }
            state.rocm_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
        _ => {
            state.rocm_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
    }
}

/// Parses JSON array of GPU sensors emitted from LibreHardwareMonitor / OpenHardwareMonitor WMI.
#[allow(dead_code)]
pub fn parse_lhm_sensors_json(stdout: &str) -> Option<RawGpuReading> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let items: Vec<&serde_json::Value> = match &val {
        serde_json::Value::Array(arr) => arr.iter().collect(),
        serde_json::Value::Object(_) => vec![&val],
        _ => return None,
    };

    let mut gpu_temp: Option<f64> = None;
    let mut hotspot_temp: Option<f64> = None;
    let mut mem_temp: Option<f64> = None;
    let mut power_w: Option<f64> = None;
    let mut core_clock: Option<f64> = None;
    let mut mem_clock: Option<f64> = None;
    let mut fan_rpm: Option<i64> = None;
    let mut fan_pct: Option<f64> = None;
    let mut gpu_util: Option<f64> = None;
    let mut vram_used_mb: Option<f64> = None;

    for item in items {
        let sensor_type = item.get("SensorType").and_then(|v| v.as_str()).unwrap_or("");
        let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        let value = match item.get("Value").and_then(|v| v.as_f64()) {
            Some(v) if v.is_finite() => v,
            _ => continue,
        };

        match sensor_type {
            "Temperature" => {
                if name.contains("hot spot") || name.contains("hotspot") || name.contains("junction") {
                    hotspot_temp = Some(value);
                } else if name.contains("memory") {
                    mem_temp = Some(value);
                } else if name.contains("gpu core") || name == "gpu" || gpu_temp.is_none() {
                    gpu_temp = Some(value);
                }
            }
            "Clock" => {
                if name.contains("gpu core") {
                    core_clock = Some(value);
                } else if name.contains("gpu memory") {
                    mem_clock = Some(value);
                }
            }
            "Power" => {
                if name.contains("gpu package") || name.contains("gpu total") || name.contains("gpu core") || power_w.is_none() {
                    power_w = Some(value);
                }
            }
            "Load" => {
                if name.contains("gpu core") {
                    gpu_util = Some(value);
                }
            }
            "Fan" => {
                if name.contains("gpu") {
                    fan_rpm = Some(value.round() as i64);
                }
            }
            "Control" => {
                if name.contains("gpu fan") {
                    fan_pct = Some(value);
                }
            }
            "SmallData" if name.contains("gpu memory used") => {
                vram_used_mb = Some(value);
            }
            _ => {}
        }
    }

    if gpu_temp.is_none() && core_clock.is_none() {
        return None;
    }

    let core_t = round1(gpu_temp.unwrap_or(0.0));
    Some(RawGpuReading {
        provider: "lhm".to_string(),
        gpu_temp_c: core_t,
        hotspot_temp_c: round1(hotspot_temp.unwrap_or(core_t)),
        mem_temp_c: mem_temp.map(round1),
        power_w: round1(power_w.unwrap_or(0.0)),
        core_clock_mhz: core_clock.unwrap_or(0.0).round(),
        mem_clock_mhz: mem_clock.unwrap_or(0.0).round(),
        fan_rpm,
        fan_pct: fan_pct.map(round1),
        gpu_util_pct: round1(gpu_util.unwrap_or(0.0).clamp(0.0, 100.0)),
        vram_used_mb: vram_used_mb.unwrap_or(0.0).round(),
        throttle_flags: 0,
    })
}

#[cfg(windows)]
fn poll_lhm_wmi(state: &mut ProviderState, now: Instant) -> Option<RawGpuReading> {
    if !ProviderState::can_try(&state.lhm_backoff_until, now) {
        return None;
    }
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$s = Get-CimInstance -Namespace root\LibreHardwareMonitor -ClassName Sensor | Where-Object { $_.Parent -match 'gpu|radeon|geforce|nvidia|intelarc' }
if (-not $s) {
  $s = Get-CimInstance -Namespace root\OpenHardwareMonitor -ClassName Sensor | Where-Object { $_.Parent -match 'gpu|radeon|geforce|nvidia|intelarc' }
}
if ($s) {
  @($s) | ForEach-Object {
    [pscustomobject]@{
      Name = [string]$_.Name
      SensorType = [string]$_.SensorType
      Value = [double]$_.Value
    }
  } | ConvertTo-Json -Compress
}
"#;
    let output = make_command(&PathBuf::from("powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(reading) = parse_lhm_sensors_json(&stdout) {
                state.lhm_backoff_until = None;
                return Some(reading);
            }
            state.lhm_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
        _ => {
            state.lhm_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            None
        }
    }
}

#[cfg(not(windows))]
fn poll_lhm_wmi(_state: &mut ProviderState, _now: Instant) -> Option<RawGpuReading> {
    None
}

#[cfg(target_os = "linux")]
fn poll_sysfs_gpu(state: &mut ProviderState, now: Instant) -> Option<RawGpuReading> {
    if !ProviderState::can_try(&state.sysfs_backoff_until, now) {
        return None;
    }
    let drm = std::path::Path::new("/sys/class/drm");
    let entries = std::fs::read_dir(drm).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev_dir = entry.path().join("device");
        let hwmon_dir = dev_dir.join("hwmon");
        let Ok(hwmons) = std::fs::read_dir(&hwmon_dir) else {
            continue;
        };
        let Some(hwmon) = hwmons.flatten().next().map(|e| e.path()) else {
            continue;
        };
        let read_i64 = |p: PathBuf| -> Option<i64> {
            std::fs::read_to_string(p).ok()?.trim().parse::<i64>().ok()
        };
        let edge_temp = read_i64(hwmon.join("temp1_input")).map(|v| v as f64 / 1000.0);
        let hotspot_temp = read_i64(hwmon.join("temp2_input")).map(|v| v as f64 / 1000.0);
        let mem_temp = read_i64(hwmon.join("temp3_input")).map(|v| v as f64 / 1000.0);
        let power_w = read_i64(hwmon.join("power1_average"))
            .or_else(|| read_i64(hwmon.join("power1_input")))
            .map(|v| v as f64 / 1_000_000.0);
        let core_clock = read_i64(hwmon.join("freq1_input")).map(|v| v as f64 / 1_000_000.0);
        let mem_clock = read_i64(hwmon.join("freq2_input")).map(|v| v as f64 / 1_000_000.0);
        let fan_rpm = read_i64(hwmon.join("fan1_input"));
        let gpu_util = read_i64(dev_dir.join("gpu_busy_percent")).map(|v| v as f64);
        let vram_used_mb =
            read_i64(dev_dir.join("mem_info_vram_used")).map(|v| v as f64 / (1024.0 * 1024.0));

        if edge_temp.is_some() || core_clock.is_some() {
            state.sysfs_backoff_until = None;
            let core_t = round1(edge_temp.unwrap_or(0.0));
            return Some(RawGpuReading {
                provider: "sysfs".to_string(),
                gpu_temp_c: core_t,
                hotspot_temp_c: round1(hotspot_temp.unwrap_or(core_t)),
                mem_temp_c: mem_temp.map(round1),
                power_w: round1(power_w.unwrap_or(0.0)),
                core_clock_mhz: core_clock.unwrap_or(0.0).round(),
                mem_clock_mhz: mem_clock.unwrap_or(0.0).round(),
                fan_rpm,
                fan_pct: None,
                gpu_util_pct: round1(gpu_util.unwrap_or(0.0).clamp(0.0, 100.0)),
                vram_used_mb: vram_used_mb.unwrap_or(0.0).round(),
                throttle_flags: 0,
            });
        }
    }
    state.sysfs_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
    None
}

#[cfg(not(target_os = "linux"))]
fn poll_sysfs_gpu(_state: &mut ProviderState, _now: Instant) -> Option<RawGpuReading> {
    None
}

/// Parses a numeric prefix from an LHM formatted sensor string like `"58.0 °C"` or `"2450.0 MHz"`.
fn parse_leading_f64(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace(',', ".");
    let token: String = normalized
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '-')
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    token.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Parses the recursive JSON tree returned by LibreHardwareMonitor's Remote Web Server
/// (`http://127.0.0.1:8085/data.json`).
pub fn parse_lhm_http_json(stdout: &str) -> Option<RawGpuReading> {
    let root: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
    let mut gpu_temp: Option<f64> = None;
    let mut hotspot_temp: Option<f64> = None;
    let mut mem_temp: Option<f64> = None;
    let mut power_w: Option<f64> = None;
    let mut core_clock: Option<f64> = None;
    let mut mem_clock: Option<f64> = None;
    let mut fan_rpm: Option<i64> = None;
    let mut fan_pct: Option<f64> = None;
    let mut gpu_util: Option<f64> = None;
    let mut vram_used_mb: Option<f64> = None;

    #[allow(clippy::too_many_arguments)]
    fn walk(
        node: &serde_json::Value,
        in_gpu: bool,
        gpu_temp: &mut Option<f64>,
        hotspot_temp: &mut Option<f64>,
        mem_temp: &mut Option<f64>,
        power_w: &mut Option<f64>,
        core_clock: &mut Option<f64>,
        mem_clock: &mut Option<f64>,
        fan_rpm: &mut Option<i64>,
        fan_pct: &mut Option<f64>,
        gpu_util: &mut Option<f64>,
        vram_used_mb: &mut Option<f64>,
    ) {
        let sensor_id = node
            .get("SensorId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let text = node
            .get("Text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let node_is_gpu = in_gpu
            || sensor_id.contains("gpu")
            || text.contains("radeon")
            || text.contains("geforce")
            || text.contains("rtx")
            || text.contains("gtx")
            || text.contains("intel arc");

        if node_is_gpu {
            if let (Some(stype), Some(val_str)) = (
                node.get("Type").and_then(|v| v.as_str()),
                node.get("Value").and_then(|v| v.as_str()),
            ) {
                if let Some(value) = parse_leading_f64(val_str) {
                    match stype {
                        "Temperature" => {
                            if text.contains("hot spot") || text.contains("hotspot") || text.contains("junction") {
                                *hotspot_temp = Some(value);
                            } else if text.contains("memory") {
                                *mem_temp = Some(value);
                            } else if text.contains("gpu core") || text == "gpu" || gpu_temp.is_none() {
                                *gpu_temp = Some(value);
                            }
                        }
                        "Clock" => {
                            if text.contains("gpu core") {
                                *core_clock = Some(value);
                            } else if text.contains("gpu memory") {
                                *mem_clock = Some(value);
                            }
                        }
                        "Power" => {
                            if text.contains("gpu package") || text.contains("gpu total") || text.contains("gpu core") || power_w.is_none() {
                                *power_w = Some(value);
                            }
                        }
                        "Load" => {
                            if text.contains("gpu core") {
                                *gpu_util = Some(value);
                            }
                        }
                        "Fan" => {
                            if text.contains("gpu") {
                                *fan_rpm = Some(value.round() as i64);
                            }
                        }
                        "Control" => {
                            if text.contains("gpu fan") {
                                *fan_pct = Some(value);
                            }
                        }
                        "SmallData" if text.contains("gpu memory used") => {
                            *vram_used_mb = Some(value);
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(children) = node.get("Children").and_then(|v| v.as_array()) {
            for child in children {
                walk(
                    child,
                    node_is_gpu,
                    gpu_temp,
                    hotspot_temp,
                    mem_temp,
                    power_w,
                    core_clock,
                    mem_clock,
                    fan_rpm,
                    fan_pct,
                    gpu_util,
                    vram_used_mb,
                );
            }
        }
    }

    walk(
        &root,
        false,
        &mut gpu_temp,
        &mut hotspot_temp,
        &mut mem_temp,
        &mut power_w,
        &mut core_clock,
        &mut mem_clock,
        &mut fan_rpm,
        &mut fan_pct,
        &mut gpu_util,
        &mut vram_used_mb,
    );

    if gpu_temp.is_none() && core_clock.is_none() {
        return None;
    }

    let core_t = round1(gpu_temp.unwrap_or(0.0));
    Some(RawGpuReading {
        provider: "lhm-http".to_string(),
        gpu_temp_c: core_t,
        hotspot_temp_c: round1(hotspot_temp.unwrap_or(core_t)),
        mem_temp_c: mem_temp.map(round1),
        power_w: round1(power_w.unwrap_or(0.0)),
        core_clock_mhz: core_clock.unwrap_or(0.0).round(),
        mem_clock_mhz: mem_clock.unwrap_or(0.0).round(),
        fan_rpm,
        fan_pct: fan_pct.map(round1),
        gpu_util_pct: round1(gpu_util.unwrap_or(0.0).clamp(0.0, 100.0)),
        vram_used_mb: vram_used_mb.unwrap_or(0.0).round(),
        throttle_flags: 0,
    })
}

fn poll_lhm_http(state: &mut ProviderState, now: Instant) -> Option<RawGpuReading> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};

    if !ProviderState::can_try(&state.lhm_http_backoff_until, now) {
        return None;
    }

    let addr: SocketAddr = "127.0.0.1:8085".parse().ok()?;
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(350)) {
        Ok(s) => s,
        Err(_) => {
            state.lhm_http_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
            return None;
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    if stream
        .write_all(b"GET /data.json HTTP/1.1\r\nHost: 127.0.0.1:8085\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        state.lhm_http_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
        return None;
    }

    let mut raw = String::new();
    if stream.read_to_string(&mut raw).is_err() {
        state.lhm_http_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
        return None;
    }

    let body = raw
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(raw.as_str());

    if let Some(reading) = parse_lhm_http_json(body) {
        state.lhm_http_backoff_until = None;
        return Some(reading);
    }
    state.lhm_http_backoff_until = Some(now + PROVIDER_RETRY_COOLDOWN);
    None
}

pub fn poll_real_gpu(sensor_provider: &str, state: &mut ProviderState) -> Option<RawGpuReading> {
    let now = Instant::now();
    match sensor_provider {
        "nvml" => poll_nvidia_smi(state, now),
        "lhm" => poll_lhm_http(state, now).or_else(|| poll_lhm_wmi(state, now)),
        "adlx" => poll_rocm_smi(state, now)
            .or_else(|| poll_lhm_http(state, now))
            .or_else(|| poll_lhm_wmi(state, now))
            .or_else(|| poll_sysfs_gpu(state, now)),
        "auto" => poll_nvidia_smi(state, now)
            .or_else(|| poll_rocm_smi(state, now))
            .or_else(|| poll_lhm_http(state, now))
            .or_else(|| poll_lhm_wmi(state, now))
            .or_else(|| poll_sysfs_gpu(state, now)),
        _ => None,
    }
}

pub struct TelemetryShared {
    pub history: Mutex<VecDeque<TelemetrySample>>,
    pub active_run_id: Mutex<Option<(String, Instant)>>,
    pub workload_active: AtomicBool,
    seq: AtomicI64,
    provider_state: Mutex<ProviderState>,
}

impl TelemetryShared {
    pub fn new() -> Self {
        Self {
            history: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)),
            active_run_id: Mutex::new(None),
            workload_active: AtomicBool::new(false),
            seq: AtomicI64::new(0),
            provider_state: Mutex::new(ProviderState::default()),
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

    pub fn reset_provider_backoffs(&self) {
        if let Ok(mut pstate) = self.provider_state.lock() {
            pstate.nvidia_backoff_until = None;
            pstate.rocm_backoff_until = None;
            pstate.lhm_http_backoff_until = None;
            pstate.lhm_backoff_until = None;
            pstate.sysfs_backoff_until = None;
        }
    }

    /// Clears provider retry cooldowns and immediately polls GPU telemetry once.
    pub async fn poll_now(
        self: &Arc<Self>,
        app: &AppHandle,
        db: &Arc<Database>,
        settings: &AppSettings,
    ) -> Option<TelemetrySample> {
        if settings.sensor_provider == "simulated" {
            return self.latest();
        }
        self.reset_provider_backoffs();
        let shared = self.clone();
        let provider = settings.sensor_provider.clone();
        let reading = tokio::task::spawn_blocking(move || {
            let mut pstate = shared.provider_state.lock().ok()?;
            poll_real_gpu(&provider, &mut pstate)
        })
        .await
        .ok()
        .flatten()?;

        let active_run = self.active_run_id.lock().ok().and_then(|g| g.clone());
        let (run_id, elapsed_ms) = match active_run {
            Some((id, started)) => (Some(id), started.elapsed().as_millis() as i64),
            None => (None, 0),
        };

        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let cpu_util = sys.global_cpu_usage() as f64;
        let ram_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

        let sample = TelemetrySample {
            id: self.next_seq(),
            run_id,
            elapsed_ms,
            timestamp_utc: Utc::now().to_rfc3339(),
            provider: reading.provider,
            gpu_temp_c: reading.gpu_temp_c,
            hotspot_temp_c: reading.hotspot_temp_c,
            mem_temp_c: reading.mem_temp_c,
            power_w: reading.power_w,
            core_clock_mhz: reading.core_clock_mhz,
            mem_clock_mhz: reading.mem_clock_mhz,
            fan_rpm: reading.fan_rpm,
            fan_pct: reading.fan_pct,
            gpu_util_pct: reading.gpu_util_pct,
            vram_used_mb: reading.vram_used_mb,
            cpu_temp_c: None,
            cpu_power_w: None,
            cpu_util_pct: Some(round1(cpu_util)),
            ram_used_gb: Some(round1(ram_gb)),
            throttle_flags: reading.throttle_flags,
        };

        self.push_and_persist(app, db, sample.clone());
        Some(sample)
    }

    fn next_seq(&self) -> i64 {
        self.seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn push_and_persist(
        &self,
        app: &AppHandle,
        db: &Database,
        sample: TelemetrySample,
    ) {
        if let Ok(mut hist) = self.history.lock() {
            if hist.len() >= RING_CAPACITY {
                hist.pop_front();
            }
            hist.push_back(sample.clone());
        }

        if let Some(ref rid) = sample.run_id {
            let _ = db.insert_telemetry_sample(rid, &sample);
        }

        let _ = app.emit("telemetry:sample", sample);
    }

    /// Captures a single real GPU telemetry sample immediately (used at benchmark run boundaries
    /// so even very fast runs always record measured clock speeds and temperatures).
    pub async fn record_boundary_sample(
        self: &Arc<Self>,
        app: &AppHandle,
        db: &Arc<Database>,
        settings: &AppSettings,
        run_id: &str,
    ) {
        if settings.sensor_provider == "simulated" {
            return;
        }
        let shared = self.clone();
        let provider = settings.sensor_provider.clone();
        let reading = tokio::task::spawn_blocking(move || {
            let mut pstate = shared.provider_state.lock().ok()?;
            poll_real_gpu(&provider, &mut pstate)
        })
        .await
        .ok()
        .flatten();

        let Some(raw) = reading else { return };

        let elapsed_ms = self
            .active_run_id
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(_, started)| started.elapsed().as_millis() as i64))
            .unwrap_or(0);

        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let cpu_util = sys.global_cpu_usage() as f64;
        let ram_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

        let sample = TelemetrySample {
            id: self.next_seq(),
            run_id: Some(run_id.to_string()),
            elapsed_ms,
            timestamp_utc: Utc::now().to_rfc3339(),
            provider: raw.provider,
            gpu_temp_c: raw.gpu_temp_c,
            hotspot_temp_c: raw.hotspot_temp_c,
            mem_temp_c: raw.mem_temp_c,
            power_w: raw.power_w,
            core_clock_mhz: raw.core_clock_mhz,
            mem_clock_mhz: raw.mem_clock_mhz,
            fan_rpm: raw.fan_rpm,
            fan_pct: raw.fan_pct,
            gpu_util_pct: raw.gpu_util_pct,
            vram_used_mb: raw.vram_used_mb,
            cpu_temp_c: None,
            cpu_power_w: None,
            cpu_util_pct: Some(round1(cpu_util)),
            ram_used_gb: Some(round1(ram_gb)),
            throttle_flags: raw.throttle_flags,
        };

        self.push_and_persist(app, db, sample);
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

        loop {
            let settings = db.get_settings().unwrap_or_default();
            let interval_ms = settings.polling_interval_ms.clamp(250, 2000);
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;

            let active_run = shared
                .active_run_id
                .lock()
                .ok()
                .and_then(|g| g.clone());

            let sample = if settings.sensor_provider == "simulated" {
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

                let seq = shared.next_seq();
                let wave = (seq as f64 * 0.35).sin();
                let gpu_temp_c = 41.5 + heat_factor * 31.0 + wave * 0.9;
                let hotspot_temp_c = gpu_temp_c + 8.5 + heat_factor * 9.5 + wave * 0.6;
                let power_w = 34.0 + heat_factor * 265.0 + wave * 4.5;
                let gpu_util_pct = if loaded {
                    (94.0 + wave * 3.0).clamp(0.0, 100.0)
                } else {
                    (3.0 + wave.abs() * 2.5).clamp(0.0, 100.0)
                };

                let (run_id, elapsed_ms) = match active_run {
                    Some((id, started)) => (Some(id), started.elapsed().as_millis() as i64),
                    None => (None, seq * interval_ms as i64),
                };

                TelemetrySample {
                    id: seq,
                    run_id,
                    elapsed_ms,
                    timestamp_utc: Utc::now().to_rfc3339(),
                    provider: "simulated".to_string(),
                    gpu_temp_c: round1(gpu_temp_c),
                    hotspot_temp_c: round1(hotspot_temp_c),
                    mem_temp_c: Some(round1(gpu_temp_c + 11.0)),
                    power_w: round1(power_w),
                    core_clock_mhz: (420.0 + heat_factor * 2120.0 + wave * 18.0).round(),
                    mem_clock_mhz: if loaded { 2250.0 } else { 909.0 },
                    fan_rpm: Some(if heat_factor < 0.12 {
                        0
                    } else {
                        (920.0 + heat_factor * 1150.0).round() as i64
                    }),
                    fan_pct: Some(round1((heat_factor * 68.0).max(0.0))),
                    gpu_util_pct: round1(gpu_util_pct),
                    vram_used_mb: (1480.0 + heat_factor * 8340.0).round(),
                    cpu_temp_c: Some((45.0 + heat_factor * 19.0).round()),
                    cpu_power_w: Some((28.0 + heat_factor * 38.0).round()),
                    cpu_util_pct: Some(round1(cpu_util)),
                    ram_used_gb: Some(round1(ram_gb)),
                    throttle_flags: 0,
                }
            } else {
                let shared_for_poll = shared.clone();
                let provider = settings.sensor_provider.clone();
                let reading = tokio::task::spawn_blocking(move || {
                    let mut pstate = shared_for_poll.provider_state.lock().ok()?;
                    poll_real_gpu(&provider, &mut pstate)
                })
                .await
                .ok()
                .flatten();

                let Some(raw) = reading else {
                    continue;
                };

                sys.refresh_cpu_usage();
                sys.refresh_memory();
                let cpu_util = sys.global_cpu_usage() as f64;
                let ram_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

                let seq = shared.next_seq();
                let (run_id, elapsed_ms) = match active_run {
                    Some((id, started)) => (Some(id), started.elapsed().as_millis() as i64),
                    None => (None, seq * interval_ms as i64),
                };

                TelemetrySample {
                    id: seq,
                    run_id,
                    elapsed_ms,
                    timestamp_utc: Utc::now().to_rfc3339(),
                    provider: raw.provider,
                    gpu_temp_c: raw.gpu_temp_c,
                    hotspot_temp_c: raw.hotspot_temp_c,
                    mem_temp_c: raw.mem_temp_c,
                    power_w: raw.power_w,
                    core_clock_mhz: raw.core_clock_mhz,
                    mem_clock_mhz: raw.mem_clock_mhz,
                    fan_rpm: raw.fan_rpm,
                    fan_pct: raw.fan_pct,
                    gpu_util_pct: raw.gpu_util_pct,
                    vram_used_mb: raw.vram_used_mb,
                    cpu_temp_c: None,
                    cpu_power_w: None,
                    cpu_util_pct: Some(round1(cpu_util)),
                    ram_used_gb: Some(round1(ram_gb)),
                    throttle_flags: raw.throttle_flags,
                }
            };

            let eval_temp = sample.gpu_temp_c;
            let eval_hotspot = sample.hotspot_temp_c;
            shared.push_and_persist(&app, &db, sample);

            if let Some(duration_s) = guardrail.evaluate(
                eval_temp,
                eval_hotspot,
                settings.thermal_core_limit_c,
                settings.thermal_hotspot_limit_c,
                settings.thermal_hold_seconds,
                Instant::now(),
            ) {
                abort_flag.store(true, Ordering::SeqCst);
                let alert = ThermalAlertEvent {
                    gpu_temp_c: eval_temp,
                    hotspot_temp_c: eval_hotspot,
                    limit_core_c: settings.thermal_core_limit_c,
                    limit_hotspot_c: settings.thermal_hotspot_limit_c,
                    duration_s,
                    timestamp_utc: Utc::now().to_rfc3339(),
                    message: format!(
                        "Thermal safety shutoff triggered: Core {:.1}°C / Hotspot {:.1}°C exceeded limit for {:.1}s.",
                        eval_temp, eval_hotspot, duration_s
                    ),
                };
                let _ = app.emit("run:thermal_alert", alert);
            }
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

    #[test]
    fn parses_nvidia_smi_csv_with_values_and_na_fields() {
        let sample = parse_nvidia_smi_csv("64, 248.35, 2580, 10501, 42, 98, 11240\n").unwrap();
        assert_eq!(sample.provider, "nvml");
        assert_eq!(sample.gpu_temp_c, 64.0);
        assert_eq!(sample.hotspot_temp_c, 64.0);
        assert_eq!(sample.power_w, 248.4);
        assert_eq!(sample.core_clock_mhz, 2580.0);
        assert_eq!(sample.mem_clock_mhz, 10501.0);
        assert_eq!(sample.fan_pct, Some(42.0));
        assert_eq!(sample.gpu_util_pct, 98.0);
        assert_eq!(sample.vram_used_mb, 11240.0);

        let partial = parse_nvidia_smi_csv("52, [N/A], 1890, 9001, [Not Supported], 45, 2048").unwrap();
        assert_eq!(partial.gpu_temp_c, 52.0);
        assert_eq!(partial.core_clock_mhz, 1890.0);
        assert_eq!(partial.fan_pct, None);
    }

    #[test]
    fn parses_rocm_smi_json() {
        let json = r#"{
            "card0": {
                "Temperature (Sensor edge) (C)": "58.0",
                "Temperature (Sensor junction) (C)": "72.0",
                "Temperature (Sensor memory) (C)": "66.0",
                "Average Graphics Package Power (W)": "245.5",
                "sclk clock level:": "2: (2420Mhz)",
                "mclk clock level:": "1: (1124Mhz)",
                "GPU use (%)": "99",
                "Fan speed (%)": "55"
            }
        }"#;
        let sample = parse_rocm_smi_json(json).unwrap();
        assert_eq!(sample.provider, "rocm");
        assert_eq!(sample.gpu_temp_c, 58.0);
        assert_eq!(sample.hotspot_temp_c, 72.0);
        assert_eq!(sample.mem_temp_c, Some(66.0));
        assert_eq!(sample.power_w, 245.5);
        assert_eq!(sample.core_clock_mhz, 2420.0);
        assert_eq!(sample.mem_clock_mhz, 1124.0);
        assert_eq!(sample.gpu_util_pct, 99.0);
        assert_eq!(sample.fan_pct, Some(55.0));
    }

    #[test]
    fn parses_lhm_sensors_json() {
        let json = r#"[
            {"Name": "GPU Core", "SensorType": "Temperature", "Value": 61.5},
            {"Name": "GPU Hot Spot", "SensorType": "Temperature", "Value": 74.2},
            {"Name": "GPU Core", "SensorType": "Clock", "Value": 2510.4},
            {"Name": "GPU Memory", "SensorType": "Clock", "Value": 2250.0},
            {"Name": "GPU Package", "SensorType": "Power", "Value": 288.7},
            {"Name": "GPU Core", "SensorType": "Load", "Value": 97.0},
            {"Name": "GPU Fan", "SensorType": "Control", "Value": 62.5},
            {"Name": "GPU Memory Used", "SensorType": "SmallData", "Value": 9820.2}
        ]"#;
        let sample = parse_lhm_sensors_json(json).unwrap();
        assert_eq!(sample.provider, "lhm");
        assert_eq!(sample.gpu_temp_c, 61.5);
        assert_eq!(sample.hotspot_temp_c, 74.2);
        assert_eq!(sample.core_clock_mhz, 2510.0);
        assert_eq!(sample.mem_clock_mhz, 2250.0);
        assert_eq!(sample.power_w, 288.7);
        assert_eq!(sample.gpu_util_pct, 97.0);
        assert_eq!(sample.fan_pct, Some(62.5));
        assert_eq!(sample.vram_used_mb, 9820.0);
    }

    #[test]
    fn parses_lhm_http_data_json() {
        let json = r#"{
            "Text": "Computer",
            "Children": [
                {
                    "Text": "AMD Radeon RX 6950 XT",
                    "Children": [
                        {
                            "Text": "Temperatures",
                            "Children": [
                                {"Text": "GPU Core", "Value": "54.5 °C", "SensorId": "/gpu-amd/0/temperature/0", "Type": "Temperature"},
                                {"Text": "GPU Hot Spot", "Value": "67.2 °C", "SensorId": "/gpu-amd/0/temperature/2", "Type": "Temperature"}
                            ]
                        },
                        {
                            "Text": "Clocks",
                            "Children": [
                                {"Text": "GPU Core", "Value": "2450.0 MHz", "SensorId": "/gpu-amd/0/clock/0", "Type": "Clock"},
                                {"Text": "GPU Memory", "Value": "2250.0 MHz", "SensorId": "/gpu-amd/0/clock/1", "Type": "Clock"}
                            ]
                        },
                        {
                            "Text": "Powers",
                            "Children": [
                                {"Text": "GPU Package", "Value": "282.4 W", "SensorId": "/gpu-amd/0/power/0", "Type": "Power"}
                            ]
                        }
                    ]
                }
            ]
        }"#;
        let sample = parse_lhm_http_json(json).unwrap();
        assert_eq!(sample.provider, "lhm-http");
        assert_eq!(sample.gpu_temp_c, 54.5);
        assert_eq!(sample.hotspot_temp_c, 67.2);
        assert_eq!(sample.core_clock_mhz, 2450.0);
        assert_eq!(sample.mem_clock_mhz, 2250.0);
        assert_eq!(sample.power_w, 282.4);
    }
}
