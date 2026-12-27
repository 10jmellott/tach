use crate::models::ElevationStatus;
use std::sync::atomic::{AtomicBool, Ordering};

static RELAUNCHING: AtomicBool = AtomicBool::new(false);

/// Returns the process-wide guard preventing duplicate elevated relaunches while exiting.
pub fn relaunch_guard() -> &'static AtomicBool {
    &RELAUNCHING
}

/// Coordinates launching an elevated instance and exiting the current process once launch succeeds.
///
/// If a relaunch is already in progress, this returns `Ok(())` without launching or exiting again.
/// If `launch` fails, the guard is reset and `exit` is not called so the user can retry.
pub fn relaunch_and_exit_with<L, E>(relaunching: &AtomicBool, launch: L, exit: E) -> Result<(), String>
where
    L: FnOnce() -> Result<(), String>,
    E: FnOnce(),
{
    if relaunching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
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
pub fn relaunch_as_admin() -> Result<(), String> {
    if check_elevation().is_elevated {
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
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn relaunch_as_admin() -> Result<(), String> {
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
            || {
                exit_calls += 1;
            },
        );
        assert_eq!(retried, Ok(()));
        assert_eq!(exit_calls, 1);
        assert!(guard.load(Ordering::SeqCst));
    }
}
