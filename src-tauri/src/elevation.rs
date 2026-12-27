use crate::models::ElevationStatus;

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
