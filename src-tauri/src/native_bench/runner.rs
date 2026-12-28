use super::{
    probe, NativeBenchConfig, NativeBenchEvent, NativeBenchProbeReport, NativeBenchResult,
};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn current_exe_path() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("Failed resolving current executable path: {e}"))
}

/// Probes native GPU backends by spawning a short-lived `--bench-probe` subprocess so driver
/// quirks cannot stall or crash the main Tach GUI process.
pub async fn probe_backends_via_subprocess() -> Result<NativeBenchProbeReport, String> {
    let exe = current_exe_path()?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg("--bench-probe")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output_res = tokio::time::timeout(Duration::from_secs(10), cmd.output()).await;
    match output_res {
        Ok(Ok(out)) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Ok(report) = serde_json::from_str::<NativeBenchProbeReport>(stdout.trim()) {
                return Ok(report);
            }
            // Fallback in case debug build printed extraneous lines before JSON
            if let Some(line) = stdout.lines().rev().find(|l| l.trim_start().starts_with('{')) {
                return serde_json::from_str::<NativeBenchProbeReport>(line.trim())
                    .map_err(|e| format!("Failed parsing graphics probe JSON: {e}"));
            }
            Err("Graphics probe returned empty output.".to_string())
        }
        Ok(Ok(out)) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            Err(format!("Graphics probe exited with {}: {}", out.status, stderr.trim()))
        }
        Ok(Err(_)) => {
            // Fallback for unit-test harnesses where current_exe is not the Tach binary
            tokio::task::spawn_blocking(probe::probe_native_backends)
                .await
                .map_err(|e| format!("In-process graphics probe failed: {e}"))
        }
        Err(_) => Err("Timed out probing native graphics backends (10s).".to_string()),
    }
}

/// Runs the native Rust rasterization benchmark in an isolated child process (`--bench-worker`),
/// streaming NDJSON progress events and cleanly aborting on Cancel or thermal guardrail triggers.
pub async fn run_native_bench_subprocess<F>(
    artifacts_dir: &Path,
    run_id: &str,
    config: &NativeBenchConfig,
    abort_flag: &Arc<AtomicBool>,
    mut on_event: F,
) -> Result<NativeBenchResult, String>
where
    F: FnMut(NativeBenchEvent) + Send,
{
    let run_dir = artifacts_dir.join(run_id);
    std::fs::create_dir_all(&run_dir)
        .map_err(|e| format!("Failed creating run artifact directory: {e}"))?;

    let cfg_path = run_dir.join("native_bench_config.json");
    let csv_path = run_dir.join("presentmon_capture.csv");
    let out_path = run_dir.join("native_bench_result.json");

    let cfg_json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed serializing native benchmark config: {e}"))?;
    std::fs::write(&cfg_path, cfg_json)
        .map_err(|e| format!("Failed writing native benchmark config: {e}"))?;

    let exe = current_exe_path()?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args([
        "--bench-worker",
        "--config",
        &cfg_path.to_string_lossy(),
        "--csv",
        &csv_path.to_string_lossy(),
        "--output",
        &out_path.to_string_lossy(),
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching native benchmark window process: {e}"))?;

    let mut child_stdin = child.stdin.take();
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed capturing native benchmark stdout.".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(err_stream) = stderr {
            let mut lines = BufReader::new(err_stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if collected.len() < 4096 {
                    if !collected.is_empty() {
                        collected.push('\n');
                    }
                    collected.push_str(&line);
                }
            }
        }
        collected
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut completed_result: Option<NativeBenchResult> = None;
    let mut aborted = false;
    let mut worker_error: Option<String> = None;
    let mut sent_abort_cmd = false;
    let mut abort_sent_at: Option<tokio::time::Instant> = None;
    let mut tick = tokio::time::interval(Duration::from_millis(100));

    loop {
        tokio::select! {
            line_res = lines.next_line() => {
                match line_res {
                    Ok(Some(line)) => {
                        if let Ok(evt) = serde_json::from_str::<NativeBenchEvent>(line.trim()) {
                            match &evt {
                                NativeBenchEvent::Completed { result } => {
                                    completed_result = Some(result.clone());
                                }
                                NativeBenchEvent::Aborted { .. } => {
                                    aborted = true;
                                }
                                NativeBenchEvent::Error { message } => {
                                    worker_error = Some(message.clone());
                                }
                                _ => {}
                            }
                            on_event(evt);
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        worker_error = Some(format!("Failed reading worker stdout: {e}"));
                        break;
                    }
                }
            }
            _ = tick.tick() => {
                if abort_flag.load(Ordering::Relaxed) {
                    if !sent_abort_cmd {
                        sent_abort_cmd = true;
                        abort_sent_at = Some(tokio::time::Instant::now());
                        if let Some(stdin) = child_stdin.as_mut() {
                            let _ = stdin.write_all(b"abort\n").await;
                            let _ = stdin.flush().await;
                        }
                        aborted = true;
                    } else if let Some(at) = abort_sent_at {
                        if at.elapsed() >= Duration::from_millis(1500) {
                            let _ = child.kill().await;
                            break;
                        }
                    }
                }
            }
        }
    }

    drop(child_stdin);
    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for native benchmark worker: {e}"))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if aborted || abort_flag.load(Ordering::Relaxed) || status.code() == Some(2) {
        return Err("ABORTED".to_string());
    }
    if let Some(result) = completed_result {
        return Ok(result);
    }
    if out_path.exists() && status.success() {
        let raw = std::fs::read_to_string(&out_path)
            .map_err(|e| format!("Failed reading benchmark result JSON: {e}"))?;
        return serde_json::from_str(&raw)
            .map_err(|e| format!("Failed parsing benchmark result JSON: {e}"));
    }
    if let Some(err) = worker_error {
        return Err(err);
    }
    if !stderr_text.trim().is_empty() {
        return Err(format!("Native benchmark failed ({status}): {}", stderr_text.trim()));
    }
    Err(format!("Native benchmark exited unexpectedly ({status})."))
}
