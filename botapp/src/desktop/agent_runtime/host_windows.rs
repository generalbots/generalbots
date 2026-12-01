//! Windows-specific host implementations: registry reads, WSL detection,
//! disk space and UAC elevation.

use std::ffi::c_void;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

fn reg_query_sz(key: &str, value: &str) -> Option<String> {
    let output = std::process::Command::new("reg")
        .args(["query", key, "/v", value])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(value) {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix("REG_SZ") {
                return Some(rest.trim().to_string());
            }
        }
    }
    None
}

fn reg_query_dword(key: &str, value: &str) -> Option<u32> {
    let output = std::process::Command::new("reg")
        .args(["query", key, "/v", value])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(value) {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix("REG_DWORD") {
                let hex = rest.trim();
                let hex = hex.strip_prefix("0x").unwrap_or(hex);
                return u32::from_str_radix(hex, 16).ok();
            }
        }
    }
    None
}

fn reg_key_exists(key: &str) -> bool {
    std::process::Command::new("reg")
        .args(["query", key])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub(super) fn read_os_build() -> u32 {
    reg_query_sz(
        r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|s| s.parse().ok())
    .unwrap_or(0)
}

pub(super) fn wsl_policy_blocked() -> bool {
    reg_query_dword(
        r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsSubsystemForLinux",
        "AllowWSL",
    )
    .is_some_and(|v| v == 0)
}

pub(super) fn wsl_installed() -> bool {
    // The inbox WSL registers `LxssManager`; the Store/MSI WSL that current
    // Windows 11 installs registers `WslService` and may not have the old key.
    const SERVICES: [&str; 2] = [
        r"HKLM\SYSTEM\CurrentControlSet\Services\WslService",
        r"HKLM\SYSTEM\CurrentControlSet\Services\LxssManager",
    ];
    if !SERVICES.iter().any(|key| reg_key_exists(key)) {
        return false;
    }
    let wsl = wsl_exe_path();
    std::process::Command::new(&wsl)
        .args(["--status"])
        .env("WSL_UTF8", "1")
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn wsl_exe_path() -> PathBuf {
    let system_root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(system_root).join("System32").join("wsl.exe")
}

pub(super) fn virtualization_available() -> bool {
    if reg_key_exists(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Virtualization") {
        return true;
    }
    true
}

pub(super) fn wsl_reboot_pending() -> bool {
    reg_key_exists(
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
    )
}

pub(super) fn distro_registered(name: &str) -> bool {
    distro_base_path(name).is_some()
}

pub(super) fn distro_base_path(name: &str) -> Option<PathBuf> {
    let lxss_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
    let output = std::process::Command::new("reg")
        .args(["query", lxss_key])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("HKEY_CURRENT_USER") {
            continue;
        }
        let subkey = trimmed.replacen("HKEY_CURRENT_USER", "HKCU", 1);
        if let Some(distro_name) = reg_query_sz(&subkey, "DistributionName") {
            if distro_name.eq_ignore_ascii_case(name) {
                return reg_query_sz(&subkey, "BasePath").map(PathBuf::from);
            }
        }
    }
    None
}

pub(super) fn disk_free_space(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free_bytes: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free_bytes)
}

/// Unix time Windows last booted: now minus the tick count.
pub(super) fn boot_time_unix() -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    // SAFETY: GetTickCount64 takes no arguments and cannot fail.
    let up_secs = unsafe { GetTickCount64() } / 1000;
    i64::try_from(now.checked_sub(up_secs)?).ok()
}

const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
const SW_HIDE: i32 = 0;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;
/// The install downloads the WSL package; allow a slow connection.
const INSTALL_WAIT_MS: u32 = 30 * 60 * 1000;

/// SHELLEXECUTEINFOW.  Windows reads the fields; Rust only fills them.
#[allow(dead_code)]
#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut c_void,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    inst_app: *mut c_void,
    id_list: *mut c_void,
    class: *const u16,
    hkey_class: *mut c_void,
    hot_key: u32,
    icon_or_monitor: *mut c_void,
    process: *mut c_void,
}

/// Runs exactly `<System32>\wsl.exe --install --no-distribution` through
/// a UAC prompt with its console hidden, waits for it and returns its exit
/// code.  Takes no caller-supplied arguments: the elevated command line is
/// fixed so nothing user-controlled can reach it.
pub(super) fn run_wsl_install_elevated() -> io::Result<i32> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    let wsl = wsl_exe_path();
    let params = "--install --no-distribution";
    let operation: Vec<u16> =
        OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> =
        wsl.as_os_str().encode_wide().chain(Some(0)).collect();
    let parameters: Vec<u16> =
        OsStr::new(params).encode_wide().chain(Some(0)).collect();

    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: std::ptr::null_mut(),
        verb: operation.as_ptr(),
        file: file.as_ptr(),
        parameters: parameters.as_ptr(),
        directory: std::ptr::null(),
        show: SW_HIDE,
        inst_app: std::ptr::null_mut(),
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        hot_key: 0,
        icon_or_monitor: std::ptr::null_mut(),
        process: std::ptr::null_mut(),
    };
    // SAFETY: `info` is a fully initialised SHELLEXECUTEINFOW whose string
    // pointers stay alive (the Vecs above) for the whole call.
    let launched = unsafe { ShellExecuteExW(&mut info) };
    if launched == 0 {
        // A refused UAC prompt is ERROR_CANCELLED (1223).
        return Err(io::Error::last_os_error());
    }
    if info.process.is_null() {
        return Err(io::Error::other("the elevated install started without a process handle"));
    }
    // SAFETY: `info.process` is a process handle we own until CloseHandle.
    let waited = unsafe { WaitForSingleObject(info.process, INSTALL_WAIT_MS) };
    let mut exit_code: u32 = 0;
    let read = if waited == WAIT_OBJECT_0 {
        // SAFETY: valid handle and a valid out pointer.
        unsafe { GetExitCodeProcess(info.process, &mut exit_code) }
    } else {
        0
    };
    let read_error = io::Error::last_os_error();
    // SAFETY: the handle came from ShellExecuteExW and is closed once.
    unsafe { CloseHandle(info.process) };
    if waited == WAIT_TIMEOUT {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "the WSL install did not finish in time"));
    }
    if waited != WAIT_OBJECT_0 || read == 0 {
        return Err(read_error);
    }
    Ok(exit_code as i32)
}

#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        directory: *const u16,
        free_bytes_available: *mut u64,
        total_bytes: *mut u64,
        total_free_bytes: *mut u64,
    ) -> i32;
    fn GetTickCount64() -> u64;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(handle: *mut c_void, exit_code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}
