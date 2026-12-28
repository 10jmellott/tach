use crate::models::{ComparisonReport, ExportFormat};

/// Exports a paired A/B ComparisonReport in one of the four PRD §6.4 formats.
pub fn export_comparison(report: &ComparisonReport, format: &ExportFormat) -> Result<String, String> {
    match format {
        ExportFormat::Json => serde_json::to_string_pretty(report)
            .map_err(|e| format!("Failed to serialize JSON report: {e}")),
        ExportFormat::Csv => Ok(export_csv(report)),
        ExportFormat::Markdown => Ok(export_markdown(report)),
        ExportFormat::Html => Ok(export_html(report)),
    }
}

fn csv_escape(val: &str) -> String {
    if val.contains([',', '"', '\n']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

fn html_escape(val: &str) -> String {
    val.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn opt_str(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("—")
}

fn format_ram(p: &crate::models::HardwareProfile) -> String {
    let mut parts = vec![format!("{} GB", p.ram_gb)];
    if let Some(ref rt) = p.ram_type {
        parts.push(rt.clone());
    }
    if let Some(mts) = p.ram_speed_mts {
        parts.push(format!("{mts} MT/s"));
    }
    if let Some(ref tim) = p.ram_timings {
        parts.push(format!("({tim})"));
    }
    if let Some(ref ch) = p.ram_channels {
        parts.push(ch.clone());
    }
    if p.ram_ecc {
        parts.push("ECC".to_string());
    }
    parts.join(" ")
}

fn format_gpu(p: &crate::models::HardwareProfile) -> String {
    let arch = p.gpu_architecture.as_deref().unwrap_or("—");
    let mem = p.gpu_memory_type.as_deref().unwrap_or("—");
    let bus = p.gpu_memory_bus_bit.map(|b| format!("{b}-bit")).unwrap_or_else(|| "—".into());
    let bw = p.gpu_memory_bandwidth_gbps.map(|b| format!("{b:.0} GB/s")).unwrap_or_else(|| "—".into());
    let tdp = p.gpu_tdp_w.map(|w| format!("{w}W")).unwrap_or_else(|| "—".into());
    let fp8 = if p.gpu_fp8_native { "Native FP8" } else { "No Native FP8" };
    format!(
        "{} ({arch}, {} MB {mem}, {bus}, {bw}, {}, {tdp}, {fp8})",
        p.gpu_name,
        p.vram_mb,
        opt_str(&p.gpu_pcie_interface)
    )
}

fn export_csv(report: &ComparisonReport) -> String {
    let a = &report.baseline_profile;
    let b = &report.challenger_profile;
    let mut out = String::from(
        "preset_id,preset_name,module,metric,unit,baseline_card,baseline_gpu_arch,baseline_cpu,baseline_chipset,baseline_ram,baseline_os,baseline_median,challenger_card,challenger_gpu_arch,challenger_cpu,challenger_chipset,challenger_ram,challenger_os,challenger_median,abs_delta,pct_delta,speedup,baseline_efficiency,challenger_efficiency,efficiency_label,efficiency_delta_pct,baseline_cv_pct,challenger_cv_pct,unstable_flag,baseline_backend,challenger_backend,baseline_low_1pct_fps,challenger_low_1pct_fps\n",
    );
    let a_ram = format_ram(a);
    let b_ram = format_ram(b);
    for row in &report.rows {
        let fields = [
            csv_escape(&row.preset_id),
            csv_escape(&row.preset_name),
            row.module_type.as_str().to_string(),
            csv_escape(&row.metric_label),
            csv_escape(&row.unit),
            csv_escape(&a.label),
            csv_escape(opt_str(&a.gpu_architecture)),
            csv_escape(&a.cpu_name),
            csv_escape(opt_str(&a.chipset_name)),
            csv_escape(&a_ram),
            csv_escape(opt_str(&a.os_version)),
            format!("{:.3}", row.baseline_median),
            csv_escape(&b.label),
            csv_escape(opt_str(&b.gpu_architecture)),
            csv_escape(&b.cpu_name),
            csv_escape(opt_str(&b.chipset_name)),
            csv_escape(&b_ram),
            csv_escape(opt_str(&b.os_version)),
            format!("{:.3}", row.challenger_median),
            format!("{:.3}", row.abs_delta),
            format!("{:.2}", row.pct_delta),
            format!("{:.3}", row.speedup),
            format!("{:.4}", row.baseline_efficiency),
            format!("{:.4}", row.challenger_efficiency),
            csv_escape(&row.efficiency_label),
            format!("{:.2}", row.efficiency_delta_pct),
            format!("{:.2}", row.baseline_cv_pct),
            format!("{:.2}", row.challenger_cv_pct),
            row.unstable_flag.to_string(),
            csv_escape(&row.baseline_backend),
            csv_escape(&row.challenger_backend),
            row.baseline_low_1pct_fps
                .map(|v| format!("{v:.3}"))
                .unwrap_or_default(),
            row.challenger_low_1pct_fps
                .map(|v| format!("{v:.3}"))
                .unwrap_or_default(),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

fn export_markdown(report: &ComparisonReport) -> String {
    let a = &report.baseline_profile;
    let b = &report.challenger_profile;
    let mut md = format!(
        "# Tach — Profile Comparison Report\n\n\
         - **Baseline:** {} (`{}`)\n\
         - **Comparison:** {} (`{}`)\n\
         - **Generated (UTC):** `{}`\n\n\
         ## Hardware & Platform Record\n\n\
         | Attribute | {} | {} |\n\
         | --- | --- | --- |\n\
         | GPU | {} | {} |\n\
         | Driver / VBIOS | `{}` / `{}` | `{}` / `{}` |\n\
         | CPU | {} ({}C/{}T, {}) | {} ({}C/{}T, {}) |\n\
         | Chipset / Board / BIOS | {} / {} / `{}` | {} / {} / `{}` |\n\
         | System Memory | {} | {} |\n\
         | Storage | {} | {} |\n\
         | PSU | {} | {} |\n\
         | OS / Power Plan | {} / {} | {} / {} |\n\
         | Cooling / Ambient | {} / {} | {} / {} |\n\
         | ReBAR / HAGS | {} / {} | {} / {} |\n\n",
        a.label,
        a.gpu_name,
        b.label,
        b.gpu_name,
        report.generated_at_utc,
        a.label,
        b.label,
        format_gpu(a),
        format_gpu(b),
        a.driver_version,
        opt_str(&a.vbios),
        b.driver_version,
        opt_str(&b.vbios),
        a.cpu_name,
        a.cpu_cores.unwrap_or(0),
        a.cpu_threads.unwrap_or(0),
        opt_str(&a.cpu_socket),
        b.cpu_name,
        b.cpu_cores.unwrap_or(0),
        b.cpu_threads.unwrap_or(0),
        opt_str(&b.cpu_socket),
        opt_str(&a.chipset_name),
        opt_str(&a.motherboard_model),
        opt_str(&a.bios_version),
        opt_str(&b.chipset_name),
        opt_str(&b.motherboard_model),
        opt_str(&b.bios_version),
        format_ram(a),
        format_ram(b),
        opt_str(&a.storage_spec),
        opt_str(&b.storage_spec),
        opt_str(&a.psu_spec),
        opt_str(&b.psu_spec),
        opt_str(&a.os_version),
        opt_str(&a.power_plan),
        opt_str(&b.os_version),
        opt_str(&b.power_plan),
        opt_str(&a.chassis_cooling),
        a.ambient_temp_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| "—".into()),
        opt_str(&b.chassis_cooling),
        b.ambient_temp_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| "—".into()),
        if a.rebar_enabled { "Enabled" } else { "Off" },
        if a.hags_enabled { "On" } else { "Off" },
        if b.rebar_enabled { "Enabled" } else { "Off" },
        if b.hags_enabled { "On" } else { "Off" },
    );

    if let Some(s) = report.avg_llm_speedup {
        md.push_str(&format!("- **Avg LLM Speedup:** `{s:.2}x`\n"));
    }
    if let Some(s) = report.avg_comfy_speedup {
        md.push_str(&format!("- **Avg ComfyUI Speedup:** `{s:.2}x`\n"));
    }
    if let Some(s) = report.avg_gaming_speedup {
        md.push_str(&format!("- **Avg Gaming Speedup:** `{s:.2}x`\n"));
    }
    if let Some(e) = report.avg_efficiency_delta_pct {
        md.push_str(&format!("- **Avg Efficiency Delta:** `{e:+.1}%`\n"));
    }

    md.push_str(
        "\n| Preset | Module | Metric | Baseline | Comparison | Δ% | Speedup | Eff Δ% | Stability |\n\
         | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |\n",
    );
    for row in &report.rows {
        let stability = if row.unstable_flag {
            format!("⚠️ CV {:.1}% / {:.1}%", row.baseline_cv_pct, row.challenger_cv_pct)
        } else {
            format!("✓ CV {:.1}% / {:.1}%", row.baseline_cv_pct, row.challenger_cv_pct)
        };
        let base_cell = match row.baseline_low_1pct_fps {
            Some(low) => format!("{:.2} {} (1% low {:.1})", row.baseline_median, row.unit, low),
            None => format!("{:.2} {}", row.baseline_median, row.unit),
        };
        let chal_cell = match row.challenger_low_1pct_fps {
            Some(low) => format!("{:.2} {} (1% low {:.1})", row.challenger_median, row.unit, low),
            None => format!("{:.2} {}", row.challenger_median, row.unit),
        };
        md.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {:+.1}% | **{:.2}x** | {:+.1}% | {} |\n",
            row.preset_id,
            row.module_type.as_str(),
            row.metric_label,
            base_cell,
            chal_cell,
            row.pct_delta,
            row.speedup,
            row.efficiency_delta_pct,
            stability
        ));
    }

    if !report.fairness_warnings.is_empty() {
        md.push_str("\n## Methodological Fairness & Platform Parity\n\n");
        for w in &report.fairness_warnings {
            md.push_str(&format!("- {w}\n"));
        }
    }
    md
}

fn export_html(report: &ComparisonReport) -> String {
    let a = &report.baseline_profile;
    let b = &report.challenger_profile;
    let mut rows_html = String::new();
    let mut bars_html = String::new();
    for (idx, row) in report.rows.iter().enumerate() {
        let max_val = row.baseline_median.max(row.challenger_median).max(0.001);
        let a_w = (row.baseline_median / max_val * 240.0).clamp(4.0, 240.0);
        let b_w = (row.challenger_median / max_val * 240.0).clamp(4.0, 240.0);
        let y = idx * 46 + 16;
        bars_html.push_str(&format!(
            r##"<text x="0" y="{ty}" fill="#EAE8E1" font-size="11">{label}</text>
               <rect x="190" y="{ya}" width="{a_w:.1}" height="12" rx="3" fill="#73D0FF"/>
               <rect x="190" y="{yb}" width="{b_w:.1}" height="12" rx="3" fill="#FFCC66"/>
               <text x="440" y="{ty}" fill="#D5FF80" font-size="11">{spd:.2}x</text>"##,
            ty = y + 12,
            ya = y,
            yb = y + 15,
            label = html_escape(&row.preset_id),
            spd = row.speedup
        ));

        let badge = if row.unstable_flag {
            format!(
                r#"<span class="badge warn">CV {:.1}% / {:.1}%</span>"#,
                row.baseline_cv_pct, row.challenger_cv_pct
            )
        } else {
            format!(
                r#"<span class="badge ok">CV {:.1}% / {:.1}%</span>"#,
                row.baseline_cv_pct, row.challenger_cv_pct
            )
        };
        let base_html = match row.baseline_low_1pct_fps {
            Some(low) => format!(
                "{:.2} {} (1% low {:.1})",
                row.baseline_median,
                html_escape(&row.unit),
                low
            ),
            None => format!("{:.2} {}", row.baseline_median, html_escape(&row.unit)),
        };
        let chal_html = match row.challenger_low_1pct_fps {
            Some(low) => format!(
                "{:.2} {} (1% low {:.1})",
                row.challenger_median,
                html_escape(&row.unit),
                low
            ),
            None => format!("{:.2} {}", row.challenger_median, html_escape(&row.unit)),
        };

        rows_html.push_str(&format!(
            r#"<tr>
                <td><code>{}</code></td>
                <td>{}</td>
                <td>{}</td>
                <td class="num">{}</td>
                <td class="num">{}</td>
                <td class="num">{:+.1}%</td>
                <td class="num"><strong>{:.2}x</strong></td>
                <td class="num">{:+.1}%</td>
                <td>{}</td>
              </tr>"#,
            html_escape(&row.preset_id),
            html_escape(row.module_type.as_str()),
            html_escape(&row.metric_label),
            base_html,
            chal_html,
            row.pct_delta,
            row.speedup,
            row.efficiency_delta_pct,
            badge
        ));
    }

    let parity_rows = format!(
        r#"<tr><td>GPU</td><td>{}</td><td>{}</td></tr>
           <tr><td>CPU</td><td>{}</td><td>{}</td></tr>
           <tr><td>Chipset / Board</td><td>{} / {}</td><td>{} / {}</td></tr>
           <tr><td>Memory</td><td>{}</td><td>{}</td></tr>
           <tr><td>Storage / PSU</td><td>{} · {}</td><td>{} · {}</td></tr>
           <tr><td>OS / Power Plan</td><td>{} ({})</td><td>{} ({})</td></tr>
           <tr><td>Cooling / Ambient</td><td>{} · {}</td><td>{} · {}</td></tr>"#,
        html_escape(&format_gpu(a)),
        html_escape(&format_gpu(b)),
        html_escape(&a.cpu_name),
        html_escape(&b.cpu_name),
        html_escape(opt_str(&a.chipset_name)),
        html_escape(opt_str(&a.motherboard_model)),
        html_escape(opt_str(&b.chipset_name)),
        html_escape(opt_str(&b.motherboard_model)),
        html_escape(&format_ram(a)),
        html_escape(&format_ram(b)),
        html_escape(opt_str(&a.storage_spec)),
        html_escape(opt_str(&a.psu_spec)),
        html_escape(opt_str(&b.storage_spec)),
        html_escape(opt_str(&b.psu_spec)),
        html_escape(opt_str(&a.os_version)),
        html_escape(opt_str(&a.power_plan)),
        html_escape(opt_str(&b.os_version)),
        html_escape(opt_str(&b.power_plan)),
        html_escape(opt_str(&a.chassis_cooling)),
        html_escape(&a.ambient_temp_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| "—".into())),
        html_escape(opt_str(&b.chassis_cooling)),
        html_escape(&b.ambient_temp_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| "—".into())),
    );

    let svg_height = (report.rows.len() * 46 + 32).max(120);
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Tach — Profile Comparison Report</title>
<style>
  :root {{ color-scheme: dark; }}
  body {{ margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #1F2430; color: #CCCAC2; line-height: 1.5; }}
  main {{ max-width: 1180px; margin: 0 auto; padding: 32px 24px; }}
  h1, h2 {{ color: #EAE8E1; margin: 0 0 8px; }}
  .meta {{ color: #A9B1C2; margin-bottom: 24px; font-size: 14px; }}
  .kpis {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 16px; margin-bottom: 24px; }}
  .card {{ background: #242936; border: 1px solid #2B3242; border-radius: 8px; padding: 16px; margin-bottom: 24px; }}
  .kpi-val {{ font-size: 26px; font-weight: 700; color: #FFCC66; margin-top: 6px; font-variant-numeric: tabular-nums; }}
  table {{ width: 100%; border-collapse: collapse; background: #242936; border: 1px solid #2B3242; border-radius: 8px; overflow: hidden; }}
  th, td {{ padding: 10px 12px; border-bottom: 1px solid #2B3242; text-align: left; font-size: 13px; }}
  th {{ background: #1C212B; color: #EAE8E1; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  .badge {{ display: inline-block; padding: 2px 8px; border-radius: 4px; font-size: 12px; }}
  .badge.ok {{ background: rgba(213,255,128,.15); color: #D5FF80; }}
  .badge.warn {{ background: rgba(255,173,102,.18); color: #FFAD66; }}
  .legend {{ display: flex; gap: 16px; font-size: 12px; margin-bottom: 12px; }}
  .swatch {{ display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 6px; }}
</style>
</head>
<body>
<main>
  <h1>Tach — Profile Comparison Report</h1>
  <p class="meta">Baseline: <strong>{a_label}</strong> ({a_gpu}) vs Comparison: <strong>{b_label}</strong> ({b_gpu}) · Generated {ts}</p>
  <section class="kpis">
    <div class="card"><div>LLM Speedup</div><div class="kpi-val">{llm}</div></div>
    <div class="card"><div>ComfyUI Speedup</div><div class="kpi-val">{comfy}</div></div>
    <div class="card"><div>Gaming Speedup</div><div class="kpi-val">{gaming}</div></div>
    <div class="card"><div>Avg Efficiency Δ</div><div class="kpi-val">{eff}</div></div>
  </section>
  <section class="card">
    <h2>Hardware &amp; Platform Record</h2>
    <table>
      <thead><tr><th>Component</th><th>{a_label}</th><th>{b_label}</th></tr></thead>
      <tbody>{parity_rows}</tbody>
    </table>
  </section>
  <section class="card">
    <h2>Relative Throughput Comparison</h2>
    <div class="legend">
      <span><span class="swatch" style="background:#73D0FF"></span>{a_label}</span>
      <span><span class="swatch" style="background:#FFCC66"></span>{b_label}</span>
    </div>
    <svg width="100%" viewBox="0 0 540 {svg_height}" role="img" aria-label="Paired preset comparison bar chart">
      {bars_html}
    </svg>
  </section>
  <section>
    <h2>Paired Results</h2>
    <table>
      <thead><tr><th>Preset</th><th>Module</th><th>Metric</th><th class="num">Card A</th><th class="num">Card B</th><th class="num">Δ%</th><th class="num">Speedup</th><th class="num">Eff Δ%</th><th>Stability</th></tr></thead>
      <tbody>{rows_html}</tbody>
    </table>
  </section>
</main>
</body>
</html>"##,
        a_label = html_escape(&a.label),
        a_gpu = html_escape(&a.gpu_name),
        b_label = html_escape(&b.label),
        b_gpu = html_escape(&b.gpu_name),
        ts = html_escape(&report.generated_at_utc),
        llm = report.avg_llm_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        comfy = report.avg_comfy_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        gaming = report.avg_gaming_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        eff = report.avg_efficiency_delta_pct.map(|v| format!("{v:+.1}%")).unwrap_or_else(|| "—".into()),
        parity_rows = parity_rows,
        svg_height = svg_height,
        bars_html = bars_html,
        rows_html = rows_html,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HardwareProfile, ModuleType, PresetComparisonRow};

    fn sample_report() -> ComparisonReport {
        let mk_profile = |id: &str, label: &str, gpu: &str, arch: &str, fp8: bool| HardwareProfile {
            id: id.into(),
            label: label.into(),
            gpu_vendor: if fp8 { "NVIDIA" } else { "AMD" }.into(),
            gpu_name: gpu.into(),
            vram_mb: 16384,
            driver_version: if fp8 { "572.16" } else { "24.9.1" }.into(),
            vbios: None,
            cpu_name: "AMD Ryzen 7 9800X3D".into(),
            ram_gb: 32,
            rebar_enabled: true,
            hags_enabled: true,
            monitor_config_json: "{}".into(),
            ambient_temp_c: Some(22.0),
            notes: None,
            created_at: "2026-12-26T00:00:00Z".into(),
            gpu_catalog_id: None,
            gpu_architecture: Some(arch.into()),
            gpu_memory_type: Some(if fp8 { "GDDR6X" } else { "GDDR6" }.into()),
            gpu_memory_bus_bit: Some(256),
            gpu_memory_bandwidth_gbps: Some(if fp8 { 736.0 } else { 576.0 }),
            gpu_pcie_interface: Some("PCIe 4.0 x16".into()),
            gpu_tdp_w: Some(if fp8 { 320 } else { 335 }),
            gpu_fp8_native: fp8,
            cpu_catalog_id: Some("amd-r7-9800x3d".into()),
            cpu_vendor: Some("AMD".into()),
            cpu_architecture: Some("Zen 5".into()),
            cpu_socket: Some("AM5".into()),
            cpu_cores: Some(8),
            cpu_threads: Some(16),
            chipset_id: Some("amd-x670e".into()),
            chipset_name: Some("AMD X670E".into()),
            motherboard_model: Some("ASUS ROG Crosshair X670E".into()),
            bios_version: Some("2604".into()),
            ram_catalog_id: Some("ddr5-6000-cl30".into()),
            ram_type: Some("DDR5".into()),
            ram_speed_mts: Some(6000),
            ram_timings: Some("30-36-36-76".into()),
            ram_channels: Some("Dual Channel (2 DIMMs)".into()),
            ram_ecc: false,
            storage_spec: Some("PCIe 4.0 x4 NVMe SSD".into()),
            psu_spec: Some("ATX 3.0 1000W".into()),
            os_version: Some("Windows 11 Pro 24H2".into()),
            power_plan: Some("High Performance".into()),
            chassis_cooling: Some("Closed Mid-Tower (360mm AIO)".into()),
        };
        ComparisonReport {
            generated_at_utc: "2026-12-26T12:00:00Z".into(),
            baseline_profile: mk_profile("a", "Card A", "RX 6950 XT", "RDNA 2", false),
            challenger_profile: mk_profile("b", "Card B", "RTX 4080 Super", "Ada Lovelace", true),
            rows: vec![
                PresetComparisonRow {
                    preset_id: "LLM-Code-Gen".into(),
                    preset_name: "LLM Code Gen".into(),
                    module_type: ModuleType::Llm,
                    metric_label: "Decode TPS".into(),
                    unit: "tok/s".into(),
                    higher_is_better: true,
                    baseline_median: 42.5,
                    challenger_median: 76.4,
                    baseline_low_1pct_fps: None,
                    challenger_low_1pct_fps: None,
                    abs_delta: 33.9,
                    pct_delta: 79.8,
                    speedup: 1.8,
                    baseline_efficiency: 0.14,
                    challenger_efficiency: 0.28,
                    efficiency_label: "tok/s/W".into(),
                    efficiency_delta_pct: 100.0,
                    baseline_cv_pct: 1.4,
                    challenger_cv_pct: 1.1,
                    unstable_flag: false,
                    baseline_backend: "ROCm".into(),
                    challenger_backend: "CUDA".into(),
                },
                PresetComparisonRow {
                    preset_id: "RASTER-FUR-1440P-VK".into(),
                    preset_name: "Fur Torus 1440p".into(),
                    module_type: ModuleType::Gaming,
                    metric_label: "Average FPS".into(),
                    unit: "FPS".into(),
                    higher_is_better: true,
                    baseline_median: 100.0,
                    challenger_median: 140.0,
                    baseline_low_1pct_fps: Some(78.4),
                    challenger_low_1pct_fps: Some(112.2),
                    abs_delta: 40.0,
                    pct_delta: 40.0,
                    speedup: 1.4,
                    baseline_efficiency: 0.35,
                    challenger_efficiency: 0.55,
                    efficiency_label: "FPS/W".into(),
                    efficiency_delta_pct: 57.1,
                    baseline_cv_pct: 1.2,
                    challenger_cv_pct: 1.0,
                    unstable_flag: false,
                    baseline_backend: "Vulkan".into(),
                    challenger_backend: "Vulkan".into(),
                },
            ],
            avg_llm_speedup: Some(1.8),
            avg_comfy_speedup: None,
            avg_gaming_speedup: Some(1.4),
            avg_efficiency_delta_pct: Some(100.0),
            fairness_warnings: vec!["Backend asymmetry: ROCm vs CUDA".into()],
        }
    }

    #[test]
    fn exports_all_four_formats() {
        let r = sample_report();
        let html = export_comparison(&r, &ExportFormat::Html).unwrap();
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("LLM-Code-Gen"));
        assert!(html.contains("AMD X670E"));
        assert!(html.contains("DDR5 6000 MT/s"));
        assert!(html.contains("1% low 78.4"));

        let csv = export_comparison(&r, &ExportFormat::Csv).unwrap();
        assert!(csv.starts_with("preset_id,"));
        assert!(csv.contains("baseline_chipset"));
        assert!(csv.contains("AMD X670E"));
        assert!(csv.contains("baseline_low_1pct_fps,challenger_low_1pct_fps"));
        assert!(csv.contains("78.400,112.200"));

        let json = export_comparison(&r, &ExportFormat::Json).unwrap();
        assert!(json.contains("\"avgLlmSpeedup\""));
        assert!(json.contains("\"ramTimings\""));
        assert!(json.contains("\"baselineLow1pctFps\""));

        let md = export_comparison(&r, &ExportFormat::Markdown).unwrap();
        assert!(md.contains("| `LLM-Code-Gen` |"));
        assert!(md.contains("Hardware & Platform Record"));
        assert!(md.contains("30-36-36-76"));
        assert!(md.contains("1% low 112.2"));
    }
}
