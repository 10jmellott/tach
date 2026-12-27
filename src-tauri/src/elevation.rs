use crate::models::{ElevationStatus, RelaunchResult};
use std::ffi::OsString;
#[cfg(any(windows, test))]
use std::io::{BufRead, BufReader, Read};
use std::io::Write;
#[cfg(any(windows, test))]
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
#[cfg(any(windows, test))]
use std::time::Instant;

static RELAUNCHING: AtomicBool = AtomicBool::new(false);

const RELAUNCH_PORT_ARG: &str = "--relaunch-port";
const RELAUNCH_TOKEN_ARG: &str = "--relaunch-token";
#[cfg(windows)]
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const HANDSHAKE_IO_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(any(windows, test))]
const HANDSHAKE_MAX_BYTES: usize = 512;

/// Outcome of launching an elevated instance, determining whether the parent should exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelaunchAction {
    ExitCurrent,
    KeepCurrentOpen,
}

/// Loopback handshake target passed to the elevated child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelaunchSignalTarget {
    pub port: u16,
    pub token: String,
}

impl RelaunchSignalTarget {
    /// Extracts `--relaunch-port <port> --relaunch-token <token>` from command-line arguments.
    pub fn from_args<I>(args: I) -> Option<Self>
    where
        I: IntoIterator<Item = OsString>,
    {
        let mut iter = args.into_iter();
        let mut port: Option<u16> = None;
        let mut token: Option<String> = None;

        while let Some(arg) = iter.next() {
            if arg == RELAUNCH_PORT_ARG {
                let raw = iter.next()?.into_string().ok()?;
                let parsed = raw.parse::<u16>().ok()?;
                if parsed == 0 {
                    return None;
                }
                port = Some(parsed);
            } else if arg == RELAUNCH_TOKEN_ARG {
                let raw = iter.next()?.into_string().ok()?;
                if raw.is_empty() || raw.len() > 128 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                token = Some(raw);
            }
        }

        Some(Self {
            port: port?,
            token: token?,
        })
    }

    /// Formats the command-line parameters passed to `ShellExecuteW`.
    pub fn to_windows_params(&self) -> String {
        format!("{RELAUNCH_PORT_ARG} {} {RELAUNCH_TOKEN_ARG} {}", self.port, self.token)
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum HandshakeSignal {
    Ready { sid_hex: Option<String> },
    Failed { error: String },
}

fn sanitize_handshake_value(input: &str, max_len: usize) -> String {
    input
        .replace(['\r', '\n'], " ")
        .chars()
        .take(max_len)
        .collect()
}

fn format_ready_message(token: &str, sid_hex: Option<&str>) -> String {
    let sid = sid_hex.unwrap_or("");
    format!("token={token} status=ready sid={sid}\n")
}

fn format_failed_message(token: &str, error: &str) -> String {
    let clean = sanitize_handshake_value(error, 240);
    format!("token={token} status=failed error={clean}\n")
}

#[cfg(any(windows, test))]
fn parse_handshake_message(line: &str, expected_token: &str) -> Option<HandshakeSignal> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let rest = trimmed.strip_prefix("token=")?;
    let (token, rest) = rest.split_once(' ')?;
    if token != expected_token {
        return None;
    }

    if let Some(after_status) = rest.strip_prefix("status=ready") {
        let sid_hex = after_status
            .strip_prefix(" sid=")
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_string);
        return Some(HandshakeSignal::Ready { sid_hex });
    }

    if let Some(err) = rest.strip_prefix("status=failed error=") {
        return Some(HandshakeSignal::Failed {
            error: err.to_string(),
        });
    }

    None
}

#[cfg(any(windows, test))]
fn evaluate_handshake(
    parent_sid_hex: Option<&str>,
    is_split_admin: bool,
    signal: HandshakeSignal,
) -> Result<RelaunchAction, String> {
    match signal {
        HandshakeSignal::Failed { error } => {
            Err(format!("Elevated instance failed to initialize: {error}"))
        }
        HandshakeSignal::Ready { sid_hex: child_sid } => {
            let same_user = matches!(
                (parent_sid_hex, child_sid.as_deref()),
                (Some(parent), Some(child)) if !parent.is_empty() && parent.eq_ignore_ascii_case(child)
            );
            if is_split_admin && same_user {
                Ok(RelaunchAction::ExitCurrent)
            } else {
                Ok(RelaunchAction::KeepCurrentOpen)
            }
        }
    }
}

fn send_handshake_message(port: u16, message: &str) {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, HANDSHAKE_IO_TIMEOUT) {
        let _ = stream.set_write_timeout(Some(HANDSHAKE_IO_TIMEOUT));
        let _ = stream.write_all(message.as_bytes());
        let _ = stream.flush();
    }
}

/// Signals to the launching parent process that this elevated instance opened its database.
pub fn notify_parent_ready(target: &RelaunchSignalTarget) {
    let sid_hex = query_current_user_sid_hex();
    let msg = format_ready_message(&target.token, sid_hex.as_deref());
    send_handshake_message(target.port, &msg);
}

/// Signals to the launching parent process that this elevated instance failed to initialize.
pub fn notify_parent_failed(target: &RelaunchSignalTarget, error: &str) {
    let msg = format_failed_message(&target.token, error);
    send_handshake_message(target.port, &msg);
}

#[cfg(any(windows, test))]
fn read_bounded_line(stream: TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_IO_TIMEOUT));
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::with_capacity(128);
    let mut limited = (&mut reader).take(HANDSHAKE_MAX_BYTES as u64);
    let bytes = limited.read_until(b'\n', &mut buf).ok()?;
    if bytes == 0 {
        return None;
    }
    String::from_utf8(buf).ok()
}

#[cfg(any(windows, test))]
fn wait_for_child_handshake(
    listener: &TcpListener,
    expected_token: &str,
    parent_sid_hex: Option<&str>,
    is_split_admin: bool,
    timeout: Duration,
) -> Result<RelaunchAction, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to configure relaunch listener: {e}"))?;
    let deadline = Instant::now() + timeout;

    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(line) = read_bounded_line(stream) {
                    if let Some(signal) = parse_handshake_message(&line, expected_token) {
                        return evaluate_handshake(parent_sid_hex, is_split_admin, signal);
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err("Timed out waiting for the elevated instance to finish initializing. Keeping this window open.".to_string());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(err) => {
                return Err(format!("Failed while waiting for elevated instance startup: {err}"));
            }
        }
    }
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

/// Returns the hex-encoded raw `TokenUser` SID bytes for the current Windows process.
#[cfg(windows)]
fn query_current_user_sid_hex() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }

        let mut needed = 0u32;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            CloseHandle(token);
            return None;
        }

        let mut buffer = vec![0u8; needed as usize];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }

        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        if user.User.Sid.is_null() {
            return None;
        }
        let sid_len = GetLengthSid(user.User.Sid) as usize;
        if sid_len == 0 {
            return None;
        }
        let sid_bytes = std::slice::from_raw_parts(user.User.Sid as *const u8, sid_len);
        Some(hex::encode(sid_bytes))
    }
}

#[cfg(not(windows))]
fn query_current_user_sid_hex() -> Option<String> {
    None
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
/// Only same-account split-token Administrators (`TokenElevationTypeLimited`) whose elevated
/// child signals successful initialization with a matching `TokenUser` SID trigger self-exit.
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

    let parent_sid = query_current_user_sid_hex();
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Failed to prepare elevation handshake listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to determine handshake port: {e}"))?
        .port();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let target = RelaunchSignalTarget { port, token };

    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let params: Vec<u16> = OsStr::new(&target.to_windows_params())
        .encode_wide()
        .chain(Some(0))
        .collect();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if (result as isize) <= 32 {
        return Err(format!("UAC relaunch failed or was declined (code {}).", result as isize));
    }

    wait_for_child_handshake(
        &listener,
        &target.token,
        parent_sid.as_deref(),
        is_split_admin,
        HANDSHAKE_TIMEOUT,
    )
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

    #[test]
    fn relaunch_signal_target_parses_valid_args_and_rejects_invalid() {
        let valid = vec![
            OsString::from("tach.exe"),
            OsString::from("--relaunch-port"),
            OsString::from("49152"),
            OsString::from("--relaunch-token"),
            OsString::from("deadbeef01234567"),
        ];
        assert_eq!(
            RelaunchSignalTarget::from_args(valid),
            Some(RelaunchSignalTarget {
                port: 49152,
                token: "deadbeef01234567".to_string(),
            })
        );

        let zero_port = vec![
            OsString::from("tach.exe"),
            OsString::from("--relaunch-port"),
            OsString::from("0"),
            OsString::from("--relaunch-token"),
            OsString::from("deadbeef"),
        ];
        assert_eq!(RelaunchSignalTarget::from_args(zero_port), None);

        let bad_token = vec![
            OsString::from("tach.exe"),
            OsString::from("--relaunch-port"),
            OsString::from("49152"),
            OsString::from("--relaunch-token"),
            OsString::from("not-hex!"),
        ];
        assert_eq!(RelaunchSignalTarget::from_args(bad_token), None);
    }

    #[test]
    fn evaluate_handshake_requires_matching_sid_and_split_admin_to_exit() {
        let same_sid = HandshakeSignal::Ready {
            sid_hex: Some("01050000".to_string()),
        };
        assert_eq!(
            evaluate_handshake(Some("01050000"), true, same_sid.clone()),
            Ok(RelaunchAction::ExitCurrent)
        );
        // Non-split token stays open even when SID matches.
        assert_eq!(
            evaluate_handshake(Some("01050000"), false, same_sid.clone()),
            Ok(RelaunchAction::KeepCurrentOpen)
        );
        // Split admin authenticating as a different admin account stays open.
        assert_eq!(
            evaluate_handshake(Some("01050000"), true, HandshakeSignal::Ready {
                sid_hex: Some("01050001".to_string()),
            }),
            Ok(RelaunchAction::KeepCurrentOpen)
        );
        // Missing parent or child SID stays open.
        assert_eq!(
            evaluate_handshake(None, true, same_sid),
            Ok(RelaunchAction::KeepCurrentOpen)
        );
        assert_eq!(
            evaluate_handshake(Some("01050000"), true, HandshakeSignal::Ready { sid_hex: None }),
            Ok(RelaunchAction::KeepCurrentOpen)
        );
        // Child initialization failure returns Err so parent stays open.
        let failed = evaluate_handshake(
            Some("01050000"),
            true,
            HandshakeSignal::Failed {
                error: "database is locked".to_string(),
            },
        );
        assert!(failed.unwrap_err().contains("database is locked"));
    }

    #[test]
    fn wait_for_child_handshake_handles_ready_mismatch_failure_and_timeout() {
        // 1. Ignores mismatched token and accepts matching ready + same SID
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            send_handshake_message(port, &format_ready_message("wrongtoken", Some("aabb")));
            send_handshake_message(port, &format_ready_message("goodtoken", Some("aabb")));
        });
        let action = wait_for_child_handshake(
            &listener,
            "goodtoken",
            Some("aabb"),
            true,
            Duration::from_secs(2),
        )
        .unwrap();
        handle.join().unwrap();
        assert_eq!(action, RelaunchAction::ExitCurrent);

        // 2. Child failed -> returns Err
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            send_handshake_message(port, &format_failed_message("failtoken", "SQLite locked"));
        });
        let err = wait_for_child_handshake(
            &listener,
            "failtoken",
            Some("aabb"),
            true,
            Duration::from_secs(2),
        )
        .unwrap_err();
        handle.join().unwrap();
        assert!(err.contains("SQLite locked"));

        // 3. No valid signal -> times out with Err
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let err = wait_for_child_handshake(
            &listener,
            "timeouttoken",
            Some("aabb"),
            true,
            Duration::from_millis(80),
        )
        .unwrap_err();
        assert!(err.contains("Timed out"));
    }
}
