use crate::models::{DetectedDisplay, DetectedSystemInfo};
use sysinfo::System;

/// Collects live hardware, OS, and connected display information from the local machine.
/// Never invents placeholder hardware values: any unavailable field is returned as `None`.
pub fn detect_system_info() -> DetectedSystemInfo {
    let mut sys = System::new();
    sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
    sys.refresh_memory();

    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty());

    let cpu_vendor = sys
        .cpus()
        .first()
        .map(|c| normalize_vendor(c.vendor_id()))
        .filter(|s| !s.is_empty());

    let cpu_cores = sys.physical_core_count().map(|n| n as i64);
    let cpu_threads = {
        let count = sys.cpus().len();
        if count > 0 {
            Some(count as i64)
        } else {
            None
        }
    };

    let ram_gb = {
        let bytes = sys.total_memory();
        if bytes > 0 {
            Some(((bytes as f64) / (1024.0 * 1024.0 * 1024.0)).round() as i64)
        } else {
            None
        }
    };

    let os_version = System::long_os_version().filter(|s| !s.trim().is_empty());

    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut info = DetectedSystemInfo {
        cpu_vendor,
        cpu_name,
        cpu_cores,
        cpu_threads,
        ram_gb,
        os_version,
        displays: detect_displays(),
        ..Default::default()
    };

    #[cfg(windows)]
    windows_impl::populate_cim_metadata(&mut info);

    info
}

/// Enumerates active connected displays with exact resolution, refresh rate, primary flag,
/// and HDR state (when supported by the OS).
pub fn detect_displays() -> Vec<DetectedDisplay> {
    #[cfg(windows)]
    {
        windows_impl::detect_displays_win32()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn normalize_vendor(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("nvidia") {
        "NVIDIA".to_string()
    } else if lower.contains("amd") || lower.contains("advanced micro devices") || lower.contains("authenticamd") {
        "AMD".to_string()
    } else if lower.contains("intel") || lower.contains("genuineintel") {
        "Intel".to_string()
    } else {
        raw.trim().to_string()
    }
}

pub fn format_display_spec(width: u32, height: u32, refresh_hz: u32, hdr_enabled: Option<bool>) -> String {
    let hdr_suffix = match hdr_enabled {
        Some(true) => " HDR",
        Some(false) => " SDR",
        None => "",
    };
    if refresh_hz > 0 {
        format!("{width}x{height}@{refresh_hz}Hz{hdr_suffix}")
    } else {
        format!("{width}x{height}{hdr_suffix}")
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::{format_display_spec, normalize_vendor};
    use crate::models::{DetectedDisplay, DetectedSystemInfo};
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW,
        DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_PRIMARY_DEVICE, ENUM_CURRENT_SETTINGS,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn utf16_to_string(slice: &[u16]) -> String {
        let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        String::from_utf16_lossy(&slice[..len])
    }

    /// Queries Windows Display Configuration (CCD) API for per-source HDR (Advanced Color) state.
    fn query_hdr_by_gdi_device() -> HashMap<String, bool> {
        let mut map = HashMap::new();
        unsafe {
            let mut path_count: u32 = 0;
            let mut mode_count: u32 = 0;
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != 0 {
                return map;
            }
            let mut paths = vec![std::mem::zeroed::<DISPLAYCONFIG_PATH_INFO>(); path_count as usize];
            let mut modes = vec![std::mem::zeroed::<DISPLAYCONFIG_MODE_INFO>(); mode_count as usize];
            if QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            ) != 0
            {
                return map;
            }
            paths.truncate(path_count as usize);

            for path in &paths {
                let mut source_name = std::mem::zeroed::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>();
                source_name.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                };
                if DisplayConfigGetDeviceInfo(&mut source_name.header) != 0 {
                    continue;
                }
                let gdi_name = utf16_to_string(&source_name.viewGdiDeviceName);
                if gdi_name.is_empty() {
                    continue;
                }

                let mut color_info = std::mem::zeroed::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>();
                color_info.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                    size: std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                };
                if DisplayConfigGetDeviceInfo(&mut color_info.header) == 0 {
                    // Bit 0: advancedColorSupported, Bit 1: advancedColorEnabled
                    let raw = color_info.Anonymous.value;
                    let hdr_enabled = (raw & 0x2) != 0;
                    map.insert(gdi_name.to_ascii_lowercase(), hdr_enabled);
                }
            }
        }
        map
    }

    pub fn detect_displays_win32() -> Vec<DetectedDisplay> {
        let hdr_map = query_hdr_by_gdi_device();
        let mut displays = Vec::new();
        let mut idx: u32 = 0;

        loop {
            let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let ok = unsafe { EnumDisplayDevicesW(std::ptr::null(), idx, &mut dd, 0) };
            idx += 1;
            if ok == 0 {
                break;
            }

            if (dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
                continue;
            }

            let device_name = utf16_to_string(&dd.DeviceName);
            if device_name.is_empty() {
                continue;
            }
            let is_primary = (dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;

            let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            let dm_ok = unsafe {
                EnumDisplaySettingsW(dd.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm)
            };
            if dm_ok == 0 || dm.dmPelsWidth == 0 || dm.dmPelsHeight == 0 {
                continue;
            }

            let width = dm.dmPelsWidth;
            let height = dm.dmPelsHeight;
            let refresh_hz = dm.dmDisplayFrequency;
            let hdr_enabled = hdr_map.get(&device_name.to_ascii_lowercase()).copied();
            let spec = format_display_spec(width, height, refresh_hz, hdr_enabled);

            displays.push(DetectedDisplay {
                device_name,
                width,
                height,
                refresh_hz,
                is_primary,
                hdr_enabled,
                spec,
            });
        }

        displays.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then_with(|| a.device_name.cmp(&b.device_name)));
        displays
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CimProbe {
        gpu_name: Option<String>,
        gpu_vendor: Option<String>,
        vram_mb: Option<i64>,
        driver_version: Option<String>,
        motherboard_model: Option<String>,
        bios_version: Option<String>,
        ram_type: Option<String>,
        ram_speed_mts: Option<i64>,
        ram_channels: Option<String>,
        ram_ecc: Option<bool>,
        storage_spec: Option<String>,
        os_version: Option<String>,
        power_plan: Option<String>,
        hags_enabled: Option<bool>,
    }

    pub fn populate_cim_metadata(info: &mut DetectedSystemInfo) {
        let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$out = [ordered]@{}

$gpus = Get-CimInstance Win32_VideoController | Where-Object {
  $_.Name -and $_.Name -notmatch 'Microsoft Basic Display|Indirect Display|Virtual'
}
$gpu = $gpus | Sort-Object -Property @{Expression={ if ($_.AdapterCompatibility -match 'NVIDIA|AMD|Advanced Micro Devices') { 0 } else { 1 } }} | Select-Object -First 1
if (-not $gpu) { $gpu = Get-CimInstance Win32_VideoController | Select-Object -First 1 }
if ($gpu) {
  $out.gpuName = [string]$gpu.Name
  $out.gpuVendor = [string]$gpu.AdapterCompatibility
  $out.driverVersion = [string]$gpu.DriverVersion
  $qw = $null
  Get-ChildItem 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' -ErrorAction SilentlyContinue | ForEach-Object {
    $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
    if ($p.DriverDesc -and $p.DriverDesc -eq $gpu.Name -and $p.'HardwareInformation.qwMemorySize') {
      $val = $p.'HardwareInformation.qwMemorySize'
      if ($val -is [byte[]]) { $qw = [BitConverter]::ToUInt64($val, 0) }
      else { $qw = [uint64]$val }
    }
  }
  if ($qw -and $qw -gt 0) { $out.vramMb = [int64][math]::Round($qw / 1MB) }
  elseif ($gpu.AdapterRAM -and $gpu.AdapterRAM -gt 0) { $out.vramMb = [int64][math]::Round($gpu.AdapterRAM / 1MB) }
}

$bb = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
if ($bb) {
  $m = (@($bb.Manufacturer, $bb.Product) | Where-Object { $_ -and $_.Trim() -ne '' }) -join ' '
  if ($m) { $out.motherboardModel = $m.Trim() }
}

$bios = Get-CimInstance Win32_BIOS | Select-Object -First 1
if ($bios -and $bios.SMBIOSBIOSVersion) { $out.biosVersion = ([string]$bios.SMBIOSBIOSVersion).Trim() }

$mems = @(Get-CimInstance Win32_PhysicalMemory)
if ($mems.Count -gt 0) {
  $smbiosType = $mems[0].SMBIOSMemoryType
  $ramType = switch ($smbiosType) {
    26 { 'DDR4' }
    34 { 'DDR5' }
    24 { 'DDR3' }
    35 { 'LPDDR5' }
    default { $null }
  }
  if ($ramType) { $out.ramType = $ramType }
  $speed = $mems[0].ConfiguredClockSpeed
  if (-not $speed -or $speed -eq 0) { $speed = $mems[0].Speed }
  if ($speed -and $speed -gt 0) { $out.ramSpeedMts = [int64]$speed }
  $out.ramChannels = if ($mems.Count -eq 1) { 'Single Channel (1 DIMM)' }
    elseif ($mems.Count -eq 2) { 'Dual Channel (2 DIMMs)' }
    elseif ($mems.Count -eq 4) { 'Dual Channel (4 DIMMs)' }
    else { "$($mems.Count) DIMMs" }
}

$memArr = Get-CimInstance Win32_PhysicalMemoryArray | Select-Object -First 1
if ($memArr -and $memArr.MemoryErrorCorrection) {
  $out.ramEcc = ($memArr.MemoryErrorCorrection -eq 5 -or $memArr.MemoryErrorCorrection -eq 6)
}

$disk = Get-PhysicalDisk | Sort-Object -Property @{Expression={ if ($_.MediaType -eq 'SSD') { 0 } else { 1 } }}, @{Expression={ $_.Size }} -Descending | Select-Object -First 1
if ($disk) {
  $gb = [int64][math]::Round($disk.Size / 1GB)
  $out.storageSpec = ("$($disk.FriendlyName) ($($disk.BusType) $($disk.MediaType), $gb GB)").Trim()
}

$os = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
if ($os -and $os.Caption) {
  $out.osVersion = ("$($os.Caption) $($os.Version)").Trim()
}

$pp = powercfg /getactivescheme 2>$null
if ($pp -match '\(([^)]+)\)\s*$') { $out.powerPlan = $matches[1].Trim() }

$hags = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name 'HwSchMode' -ErrorAction SilentlyContinue).HwSchMode
if ($hags -eq 2) { $out.hagsEnabled = $true }
elseif ($hags -eq 1) { $out.hagsEnabled = $false }

$out | ConvertTo-Json -Compress
"#;

        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let Ok(out) = output else { return };
        if !out.status.success() {
            return;
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let trimmed = stdout.trim();
        if trimmed.is_empty() {
            return;
        }
        let Ok(probe) = serde_json::from_str::<CimProbe>(trimmed) else {
            return;
        };

        if let Some(name) = probe.gpu_name.filter(|s| !s.trim().is_empty()) {
            info.gpu_name = Some(name.trim().to_string());
        }
        if let Some(vendor) = probe.gpu_vendor.filter(|s| !s.trim().is_empty()) {
            info.gpu_vendor = Some(normalize_vendor(&vendor));
        } else if let Some(ref gname) = info.gpu_name {
            let norm = normalize_vendor(gname);
            if matches!(norm.as_str(), "NVIDIA" | "AMD" | "Intel") {
                info.gpu_vendor = Some(norm);
            }
        }
        if let Some(vram) = probe.vram_mb.filter(|&v| v > 0) {
            info.vram_mb = Some(vram);
        }
        if let Some(driver) = probe.driver_version.filter(|s| !s.trim().is_empty()) {
            info.driver_version = Some(driver.trim().to_string());
        }
        if let Some(mb) = probe.motherboard_model.filter(|s| !s.trim().is_empty()) {
            info.motherboard_model = Some(mb.trim().to_string());
        }
        if let Some(bios) = probe.bios_version.filter(|s| !s.trim().is_empty()) {
            info.bios_version = Some(bios.trim().to_string());
        }
        if let Some(rt) = probe.ram_type.filter(|s| !s.trim().is_empty()) {
            info.ram_type = Some(rt);
        }
        if let Some(rs) = probe.ram_speed_mts.filter(|&s| s > 0) {
            info.ram_speed_mts = Some(rs);
        }
        if let Some(rc) = probe.ram_channels.filter(|s| !s.trim().is_empty()) {
            info.ram_channels = Some(rc);
        }
        if let Some(ecc) = probe.ram_ecc {
            info.ram_ecc = Some(ecc);
        }
        if let Some(st) = probe.storage_spec.filter(|s| !s.trim().is_empty()) {
            info.storage_spec = Some(st);
        }
        if let Some(osv) = probe.os_version.filter(|s| !s.trim().is_empty()) {
            info.os_version = Some(osv);
        }
        if let Some(pp) = probe.power_plan.filter(|s| !s.trim().is_empty()) {
            info.power_plan = Some(pp);
        }
        if let Some(hags) = probe.hags_enabled {
            info.hags_enabled = Some(hags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_display_spec_with_hdr_sdr_or_unknown() {
        assert_eq!(format_display_spec(2560, 1440, 240, Some(true)), "2560x1440@240Hz HDR");
        assert_eq!(format_display_spec(1920, 1080, 144, Some(false)), "1920x1080@144Hz SDR");
        assert_eq!(format_display_spec(2560, 1440, 240, None), "2560x1440@240Hz");
        assert_eq!(format_display_spec(1920, 1080, 0, None), "1920x1080");
    }

    #[test]
    fn normalizes_vendor_names() {
        assert_eq!(normalize_vendor("NVIDIA"), "NVIDIA");
        assert_eq!(normalize_vendor("Advanced Micro Devices, Inc."), "AMD");
        assert_eq!(normalize_vendor("AuthenticAMD"), "AMD");
        assert_eq!(normalize_vendor("GenuineIntel"), "Intel");
    }
}
