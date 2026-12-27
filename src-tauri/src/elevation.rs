use crate::models::{ElevationStatus, RelaunchResult};
use std::sync::atomic::{AtomicBool, Ordering};

static RELAUNCHING: AtomicBool = AtomicBool::new(false);

/// Outcome of launching an elevated instance, determining whether the parent should exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelaunchAction {
    ExitCurrent,
    KeepCurrentOpen,
}

/// Returns the process-wide guard preventing duplicate elevated relaunches while exiting.
pub fn relaunch_guard() -> &'static AtomicBool {
    &RELAUNCHING
}

/// Returns `true` once an Administrator relaunch has been accepted and is shutting down.
pub fn is_relaunch_in_progress() -> bool {
    RELAUNCHING.load(Ordering::SeqCst)
}

/// Coordinates preflight validation, launching an elevated instance, and exiting only when safe.
///
/// If a relaunch is already in progress, this returns `Ok(exiting: true)` without launching again.
/// If `preflight` or `launch` fails, or if the elevated instance runs under a different account,
/// the guard is reset and `exit` is not called so the current window remains usable.
pub fn relaunch_and_exit_with<P, L, E>(
    relaunching: &AtomicBool,
    preflight: P,
    launch: L,
    exit: E,
) -> Result<RelaunchResult, String>
where
    P: FnOnce() -> Result<(), String>,
    L: FnOnce() -> Result<RelaunchAction, String>,
    E: FnOnce(),
{
    if relaunching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(RelaunchResult {
            exiting: true,
            message: "Elevated instance already started. Closing this window…".to_string(),
        });
    }

    if let Err(err) = preflight() {
        relaunching.store(false, Ordering::SeqCst);
        return Err(err);
    }

    match launch() {
        Ok(RelaunchAction::ExitCurrent) => {
            exit();
            Ok(RelaunchResult {
                exiting: true,
                message: "Elevated instance started. Closing this window…".to_string(),
            })
        }
        Ok(RelaunchAction::KeepCurrentOpen) => {
            relaunching.store(false, Ordering::SeqCst);
            Ok(RelaunchResult {
                exiting: false,
                message: "Elevated instance started under the selected Administrator account. Keeping this window open so your profiles and history remain accessible.".to_string(),
            })
        }
        Err(err) => {
            relaunching.store(false, Ordering::SeqCst);
            Err(err)
        }
    }
}

/// Returns `(is_elevated, is_split_admin)` for the current Windows process token.
///
/// `TokenElevationTypeLimited` indicates a UAC split-token Administrator whose elevated relaunch
/// stays on the same Windows account and therefore shares the same `%APPDATA%` workspace.
#[cfg(windows)]
fn query_windows_elevation() -> (bool, bool) {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TokenElevationType, TokenElevationTypeLimited,
        TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut is_elevated = false;
    let mut is_split_admin = false;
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
            if !is_elevated {
                let mut elev_type: TOKEN_ELEVATION_TYPE = 0;
                let mut type_len = 0u32;
                let type_ok = GetTokenInformation(
                    token,
                    TokenElevationType,
                    (&mut elev_type as *mut TOKEN_ELEVATION_TYPE).cast(),
                    std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32,
                    &mut type_len,
                );
                if type_ok != 0 && elev_type == TokenElevationTypeLimited {
                    is_split_admin = true;
                }
            }
            CloseHandle(token);
        }
    }
    (is_elevated, is_split_admin)
}

/// Checks whether the current process holds Windows Administrator elevation
/// (required by LibreHardwareMonitorLib kernel sensors and PresentMon ETW traces).
#[cfg(windows)]
pub fn check_elevation() -> ElevationStatus {
    let (is_elevated, _) = query_windows_elevation();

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
///
/// Only same-account split-token Administrators (`TokenElevationTypeLimited`) trigger self-exit
/// so standard users approving UAC with another account keep their original workspace open.
#[cfg(windows)]
pub fn relaunch_as_admin() -> Result<RelaunchAction, String> {
    let (is_elevated, is_split_admin) = query_windows_elevation();
    if is_elevated {
        return Err("Tach is already running with Administrator privileges.".to_string());
    }

    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if (result as isize) <= 32 {
        Err(format!("UAC relaunch failed or was declined (code {}).", result as isize))
    } else if is_split_admin {
        Ok(RelaunchAction::ExitCurrent)
    } else {
        Ok(RelaunchAction::KeepCurrentOpen)
    }
}

#[cfg(not(windows))]
pub fn relaunch_as_admin() -> Result<RelaunchAction, String> {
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
                Ok(RelaunchAction::ExitCurrent)
            },
            || {
                exit_calls += 1;
            },
        )
        .unwrap();
        assert!(first.exiting);
        assert_eq!(launch_calls, 1);
        assert_eq!(exit_calls, 1);
        assert!(guard.load(Ordering::SeqCst));

        let second = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || {
                launch_calls += 1;
                Ok(RelaunchAction::ExitCurrent)
            },
            || {
                exit_calls += 1;
            },
        )
        .unwrap();
        assert!(second.exiting);
        assert_eq!(launch_calls, 1);
        assert_eq!(exit_calls, 1);
    }

    #[test]
    fn relaunch_and_exit_keeps_open_and_resets_guard_for_cross_account_uac() {
        let guard = AtomicBool::new(false);
        let mut exit_calls = 0usize;

        let result = relaunch_and_exit_with(
            &guard,
            || Ok(()),
            || Ok(RelaunchAction::KeepCurrentOpen),
            || {
                exit_calls += 1;
            },
        )
        .unwrap();
        assert!(!result.exiting);
        assert_eq!(exit_calls, 0);
        assert!(!guard.load(Ordering::SeqCst));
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
            || Ok(RelaunchAction::ExitCurrent),
            || {
                exit_calls += 1;
            },
        )
        .unwrap();
        assert!(retried.exiting);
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
                Ok(RelaunchAction::ExitCurrent)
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
}
