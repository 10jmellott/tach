use crate::models::ElevationStatus;
use std::ffi::{OsStr, OsString};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static RELAUNCHING: AtomicBool = AtomicBool::new(false);

/// Returns the process-wide guard preventing duplicate elevated relaunches while exiting.
pub fn relaunch_guard() -> &'static AtomicBool {
    &RELAUNCHING
}

/// Returns `true` once an Administrator relaunch has been accepted and is shutting down.
pub fn is_relaunch_in_progress() -> bool {
    RELAUNCHING.load(Ordering::SeqCst)
}

/// Coordinates preflight validation, launching an elevated instance, and exiting once launch succeeds.
///
/// If a relaunch is already in progress, this returns `Ok(())` without launching or exiting again.
/// If `preflight` or `launch` fails, the guard is reset and `exit` is not called so the user can retry.
pub fn relaunch_and_exit_with<P, L, E>(
    relaunching: &AtomicBool,
    preflight: P,
    launch: L,
    exit: E,
) -> Result<(), String>
where
    P: FnOnce() -> Result<(), String>,
    L: FnOnce() -> Result<(), String>,
    E: FnOnce(),
{
    if relaunching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
    }

    if let Err(err) = preflight() {
        relaunching.store(false, Ordering::SeqCst);
        return Err(err);
    }

    match launch() {
        Ok(()) => {
            exit();
            Ok(())
        }
        Err(err) => {
            relaunching.store(false, Ordering::SeqCst);
            Err(err)
        }
    }
}

/// Quotes a single command-line argument following Windows `CommandLineToArgvW` rules.
pub fn quote_windows_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Formats `--data-dir "<path>"` so cross-account UAC elevation preserves the original user's workspace.
pub fn format_data_dir_parameters(data_dir: &Path) -> Result<String, String> {
    if !data_dir.is_absolute() {
        return Err("Workspace data directory must be an absolute path.".to_string());
    }
    let path_str = data_dir
        .to_str()
        .ok_or_else(|| "Workspace data directory path contains invalid UTF-8.".to_string())?;
    Ok(format!("--data-dir {}", quote_windows_arg(path_str)))
}

fn validate_data_dir_override(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }

    let dir_meta = std::fs::symlink_metadata(path).ok()?;
    if !dir_meta.is_dir() || dir_meta.file_type().is_symlink() {
        return None;
    }

    let db_meta = std::fs::symlink_metadata(path.join("benchmark_studio.db")).ok()?;
    if !db_meta.is_file() || db_meta.file_type().is_symlink() {
        return None;
    }

    match std::fs::symlink_metadata(path.join("artifacts")) {
        Ok(meta) => {
            if !meta.is_dir() || meta.file_type().is_symlink() {
                return None;
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(_) => return None,
    }

    Some(path.to_path_buf())
}

/// Parses and safely validates an optional `--data-dir <path>` or `--data-dir=<path>` CLI override.
pub fn resolve_data_dir_override<I, S>(args: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut iter = args.into_iter().skip(1).map(Into::into);
    while let Some(arg) = iter.next() {
        if arg == OsStr::new("--data-dir") {
            let value = iter.next()?;
            return validate_data_dir_override(Path::new(&value));
        }
        if let Some(value) = arg.to_str().and_then(|s| s.strip_prefix("--data-dir=")) {
            return validate_data_dir_override(Path::new(value));
        }
    }
    None
}

/// Checks whether the current process holds Windows Administrator elevation
/// (required by LibreHardwareMonitorLib kernel sensors and PresentMon ETW traces).
#[cfg(windows)]
pub fn check_elevation() -> ElevationStatus {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut is_elevated = false;
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0 {
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut ret_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                (&mut elevation as *mut TOKEN_ELEVATION).cast(),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            if ok != 0 {
                is_elevated = elevation.TokenIsElevated != 0;
            }
            CloseHandle(token);
        }
    }

    ElevationStatus {
        platform: "windows".to_string(),
        is_windows: true,
        is_elevated,
        requires_elevation: !is_elevated,
        message: if is_elevated {
            "Running with Administrator privileges — kernel sensors and ETW capture enabled."
                .to_string()
        } else {
            "Running unprivileged. LibreHardwareMonitorLib and PresentMon ETW capture require Administrator elevation."
                .to_string()
        },
    }
}

#[cfg(not(windows))]
pub fn check_elevation() -> ElevationStatus {
    ElevationStatus {
        platform: std::env::consts::OS.to_string(),
        is_windows: false,
        is_elevated: false,
        requires_elevation: false,
        message: format!(
            "Non-Windows host ({}). Windows UAC elevation is only required on Windows 11 for LibreHardwareMonitorLib and PresentMon ETW.",
            std::env::consts::OS
        ),
    }
}

/// Relaunches the current executable requesting Windows UAC elevation (`runas`).
#[cfg(windows)]
pub fn relaunch_as_admin(data_dir: Option<&Path>) -> Result<(), String> {
    if check_elevation().is_elevated {
        return Err("Tach is already running with Administrator privileges.".to_string());
    }

    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let params_wide: Option<Vec<u16>> = match data_dir {
        Some(dir) => {
            let formatted = format_data_dir_parameters(dir)?;
            Some(OsStr::new(&formatted).encode_wide().chain(Some(0)).collect())
        }
        None => None,
    };
    let params_ptr = params_wide.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if (result as isize) <= 32 {
        Err(format!("UAC relaunch failed or was declined (code {}).", result as isize))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn relaunch_as_admin(_data_dir: Option<&Path>) -> Result<(), String> {
    Err("UAC elevation relaunch is only supported on Windows 11.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunch_and_exit_calls_exit_once_and_prevents_duplicate_relaunch() {
        let guard = AtomicBool::new(false);
        let mut launch_calls = 0usize;
        let mut exit_calls = 0usize;

        let first = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || {
                launch_calls += 1;
                Ok(())
            },
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(first, Ok(()));
        assert_eq!(launch_calls, 1);
        assert_eq!(exit_calls, 1);
        assert!(guard.load(Ordering::SeqCst));

        let second = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || {
                launch_calls += 1;
                Ok(())
            },
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(second, Ok(()));
        assert_eq!(launch_calls, 1);
        assert_eq!(exit_calls, 1);
    }

    #[test]
    fn relaunch_and_exit_skips_exit_and_resets_guard_on_failure() {
        let guard = AtomicBool::new(false);
        let mut exit_calls = 0usize;

        let failed = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || Err("UAC declined".to_string()),
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(failed, Err("UAC declined".to_string()));
        assert_eq!(exit_calls, 0);
        assert!(!guard.load(Ordering::SeqCst));

        let retried = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || Ok(()),
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(retried, Ok(()));
        assert_eq!(exit_calls, 1);
        assert!(guard.load(Ordering::SeqCst));
    }

    #[test]
    fn relaunch_and_exit_rejects_and_resets_guard_when_preflight_blocks() {
        let guard = AtomicBool::new(false);
        let mut launch_calls = 0usize;
        let mut exit_calls = 0usize;

        let blocked = relaunch_and_exit_with(
            &guard,
            || Err("Run active".to_string()),
            || {
                launch_calls += 1;
                Ok(())
            },
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(blocked, Err("Run active".to_string()));
        assert_eq!(launch_calls, 0);
        assert_eq!(exit_calls, 0);
        assert!(!guard.load(Ordering::SeqCst));
    }

    #[test]
    fn quote_windows_arg_handles_spaces_quotes_and_trailing_backslashes() {
        assert_eq!(
            quote_windows_arg(r"C:\Users\Jane Doe\AppData\Roaming\app.tach.bench\"),
            r#""C:\Users\Jane Doe\AppData\Roaming\app.tach.bench\\""#
        );
        assert_eq!(quote_windows_arg(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(
            format_data_dir_parameters(Path::new("/tmp/tach data")).unwrap(),
            r#"--data-dir "/tmp/tach data""#
        );
        assert!(format_data_dir_parameters(Path::new("relative/path")).is_err());
    }

    #[test]
    fn resolve_data_dir_override_validates_existing_workspace_and_rejects_invalid_paths() {
        let base = std::env::temp_dir().join(format!("tach-elev-test-{}", uuid::Uuid::new_v4()));
        let workspace = base.join("workspace");
        let empty_dir = base.join("empty");
        std::fs::create_dir_all(workspace.join("artifacts")).unwrap();
        std::fs::write(workspace.join("benchmark_studio.db"), b"sqlite").unwrap();
        std::fs::create_dir_all(&empty_dir).unwrap();

        let ws_str = workspace.to_str().unwrap().to_string();
        assert_eq!(
            resolve_data_dir_override(["tach", "--data-dir", &ws_str]),
            Some(workspace.clone())
        );
        assert_eq!(
            resolve_data_dir_override(["tach", &format!("--data-dir={ws_str}")]),
            Some(workspace.clone())
        );
        assert_eq!(
            resolve_data_dir_override(["tach", "--data-dir", "relative/workspace"]),
            None
        );
        assert_eq!(
            resolve_data_dir_override(["tach", "--data-dir", empty_dir.to_str().unwrap()]),
            None
        );

        #[cfg(unix)]
        {
            let link_dir = base.join("symlink-workspace");
            std::os::unix::fs::symlink(&workspace, &link_dir).unwrap();
            assert_eq!(
                resolve_data_dir_override(["tach", "--data-dir", link_dir.to_str().unwrap()]),
                None
            );
        }

        let _ = std::fs::remove_dir_all(&base);
    }
}
