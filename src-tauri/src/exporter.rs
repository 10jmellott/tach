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

fn export_csv(report: &ComparisonReport) -> String {
    let mut out = String::from(
        "preset_id,preset_name,module,metric,unit,baseline_card,baseline_median,challenger_card,challenger_median,abs_delta,pct_delta,speedup,baseline_efficiency,challenger_efficiency,efficiency_label,efficiency_delta_pct,baseline_cv_pct,challenger_cv_pct,unstable_flag,baseline_backend,challenger_backend\n",
    );
    for row in &report.rows {
        let fields = [
            csv_escape(&row.preset_id),
            csv_escape(&row.preset_name),
            row.module_type.as_str().to_string(),
            csv_escape(&row.metric_label),
            csv_escape(&row.unit),
            csv_escape(&report.baseline_profile.label),
            format!("{:.3}", row.baseline_median),
            csv_escape(&report.challenger_profile.label),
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
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

fn export_markdown(report: &ComparisonReport) -> String {
    let mut md = format!(
        "# GPU Bench Studio — A/B Comparison Report\n\n\
         - **Baseline (Card A):** {} (`{}`)\n\
         - **Challenger (Card B):** {} (`{}`)\n\
         - **Generated (UTC):** `{}`\n\n",
        report.baseline_profile.label,
        report.baseline_profile.gpu_name,
        report.challenger_profile.label,
        report.challenger_profile.gpu_name,
        report.generated_at_utc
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
        "\n| Preset | Module | Metric | Card A | Card B | Δ% | Speedup | Eff Δ% | Stability |\n\
         | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |\n",
    );
    for row in &report.rows {
        let stability = if row.unstable_flag {
            format!("⚠️ CV {:.1}% / {:.1}%", row.baseline_cv_pct, row.challenger_cv_pct)
        } else {
            format!("✓ CV {:.1}% / {:.1}%", row.baseline_cv_pct, row.challenger_cv_pct)
        };
        md.push_str(&format!(
            "| `{}` | {} | {} | {:.2} {} | {:.2} {} | {:+.1}% | **{:.2}x** | {:+.1}% | {} |\n",
            row.preset_id,
            row.module_type.as_str(),
            row.metric_label,
            row.baseline_median,
            row.unit,
            row.challenger_median,
            row.unit,
            row.pct_delta,
            row.speedup,
            row.efficiency_delta_pct,
            stability
        ));
    }

    if !report.fairness_warnings.is_empty() {
        md.push_str("\n## Methodological Fairness Controls\n\n");
        for w in &report.fairness_warnings {
            md.push_str(&format!("- {w}\n"));
        }
    }
    md
}

fn export_html(report: &ComparisonReport) -> String {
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

        rows_html.push_str(&format!(
            r#"<tr>
                <td><code>{}</code></td>
                <td>{}</td>
                <td>{}</td>
                <td class="num">{:.2} {}</td>
                <td class="num">{:.2} {}</td>
                <td class="num">{:+.1}%</td>
                <td class="num"><strong>{:.2}x</strong></td>
                <td class="num">{:+.1}%</td>
                <td>{}</td>
              </tr>"#,
            html_escape(&row.preset_id),
            html_escape(row.module_type.as_str()),
            html_escape(&row.metric_label),
            row.baseline_median,
            html_escape(&row.unit),
            row.challenger_median,
            html_escape(&row.unit),
            row.pct_delta,
            row.speedup,
            row.efficiency_delta_pct,
            badge
        ));
    }

    let svg_height = (report.rows.len() * 46 + 32).max(120);
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>GPU Bench Studio — A/B Upgrade Report</title>
<style>
  :root {{ color-scheme: dark; }}
  body {{ margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #1F2430; color: #CCCAC2; line-height: 1.5; }}
  main {{ max-width: 1120px; margin: 0 auto; padding: 32px 24px; }}
  h1, h2 {{ color: #EAE8E1; margin: 0 0 8px; }}
  .meta {{ color: #A9B1C2; margin-bottom: 24px; font-size: 14px; }}
  .kpis {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 16px; margin-bottom: 24px; }}
  .card {{ background: #242936; border: 1px solid #2B3242; border-radius: 8px; padding: 16px; }}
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
  <h1>GPU Bench Studio — A/B Upgrade Report</h1>
  <p class="meta">Baseline: <strong>{a_label}</strong> ({a_gpu}) vs Challenger: <strong>{b_label}</strong> ({b_gpu}) · Generated {ts}</p>
  <section class="kpis">
    <div class="card"><div>LLM Speedup</div><div class="kpi-val">{llm}</div></div>
    <div class="card"><div>ComfyUI Speedup</div><div class="kpi-val">{comfy}</div></div>
    <div class="card"><div>Gaming Speedup</div><div class="kpi-val">{gaming}</div></div>
    <div class="card"><div>Avg Efficiency Δ</div><div class="kpi-val">{eff}</div></div>
  </section>
  <section class="card" style="margin-bottom:24px;">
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
        a_label = html_escape(&report.baseline_profile.label),
        a_gpu = html_escape(&report.baseline_profile.gpu_name),
        b_label = html_escape(&report.challenger_profile.label),
        b_gpu = html_escape(&report.challenger_profile.gpu_name),
        ts = html_escape(&report.generated_at_utc),
        llm = report.avg_llm_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        comfy = report.avg_comfy_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        gaming = report.avg_gaming_speedup.map(|v| format!("{v:.2}x")).unwrap_or_else(|| "—".into()),
        eff = report.avg_efficiency_delta_pct.map(|v| format!("{v:+.1}%")).unwrap_or_else(|| "—".into()),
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
        let mk_profile = |id: &str, label: &str, gpu: &str| HardwareProfile {
            id: id.into(),
            label: label.into(),
            gpu_vendor: "AMD".into(),
            gpu_name: gpu.into(),
            vram_mb: 16384,
            driver_version: "24.9.1".into(),
            vbios: None,
            cpu_name: "Ryzen 9 5900X".into(),
            ram_gb: 32,
            rebar_enabled: true,
            hags_enabled: true,
            monitor_config_json: "{}".into(),
            ambient_temp_c: Some(22.0),
            notes: None,
            created_at: "2026-12-26T00:00:00Z".into(),
        };
        ComparisonReport {
            generated_at_utc: "2026-12-26T12:00:00Z".into(),
            baseline_profile: mk_profile("a", "Card A", "RX 6950 XT"),
            challenger_profile: mk_profile("b", "Card B", "RTX 4080 Super"),
            rows: vec![PresetComparisonRow {
                preset_id: "LLM-Code-Gen".into(),
                preset_name: "LLM Code Gen".into(),
                module_type: ModuleType::Llm,
                metric_label: "Decode TPS".into(),
                unit: "tok/s".into(),
                higher_is_better: true,
                baseline_median: 42.5,
                challenger_median: 76.4,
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
            }],
            avg_llm_speedup: Some(1.8),
            avg_comfy_speedup: None,
            avg_gaming_speedup: None,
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

        let csv = export_comparison(&r, &ExportFormat::Csv).unwrap();
        assert!(csv.starts_with("preset_id,"));
        assert!(csv.contains("LLM-Code-Gen"));

        let json = export_comparison(&r, &ExportFormat::Json).unwrap();
        assert!(json.contains("\"avgLlmSpeedup\""));

        let md = export_comparison(&r, &ExportFormat::Markdown).unwrap();
        assert!(md.contains("| `LLM-Code-Gen` |"));
    }
}
