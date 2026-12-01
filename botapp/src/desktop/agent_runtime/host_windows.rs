//! Windows-specific host implementations: registry reads, WSL detection,
//! disk space and UAC elevation.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};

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
    system32().join("wsl.exe")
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
const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
const SW_HIDE: i32 = 0;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;
/// Each wait slice; the cancel flag is checked between slices.
const WAIT_SLICE_MS: u32 = 500;
/// Longest wait for an elevated step (it may download and install the WSL
/// package).  `watchdog::stall_limit` for the `wsl` step is longer.
const ELEVATED_WAIT: Duration = Duration::from_secs(40 * 60);

fn system32() -> PathBuf {
    let system_root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(system_root).join("System32")
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

/// Runs exactly `<System32>\wsl.exe --install --no-distribution` through
/// a UAC prompt with its console hidden, waits for it and returns its exit
/// code.  Takes no caller-supplied arguments: the elevated command line is
/// fixed so nothing user-controlled can reach it.
pub(super) fn run_wsl_install_elevated(cancel: &dyn Fn() -> bool) -> io::Result<i32> {
    run_elevated(&wsl_exe_path(), "--install --no-distribution", cancel)
}

/// Runs the fixed repair script (`wsl_repair_script`) in an elevated,
/// hidden Windows PowerShell.  The script's only variable is `msi`, quoted
/// as a PowerShell literal; it re-checks the package's SHA-256 after
/// copying it to the Windows Temp folder.
pub(super) fn run_wsl_repair_elevated(msi: &Path, cancel: &dyn Fn() -> bool) -> io::Result<i32> {
    use crate::desktop::agent_runtime::wsl_repair_script::repair_parameters;
    let powershell = system32()
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    run_elevated(&powershell, &repair_parameters(&msi.to_string_lossy()), cancel)
}

/// `file params` through a UAC prompt, hidden; waits in short slices so a
/// cancel ends the wait (never the elevated process) within a second.
fn run_elevated(file: &Path, params: &str, cancel: &dyn Fn() -> bool) -> io::Result<i32> {
    let verb = wide(OsStr::new("runas"));
    let file_w = wide(file.as_os_str());
    let params_w = wide(OsStr::new(params));
    // SAFETY: an all-zero SHELLEXECUTEINFOW is a valid empty request; the
    // fields Windows needs are set below.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file_w.as_ptr();
    info.lpParameters = params_w.as_ptr();
    info.nShow = SW_HIDE;
    // SAFETY: `info` is initialised and its string pointers stay alive (the
    // Vecs above) for the whole call.
    let launched = unsafe { ShellExecuteExW(&mut info) };
    if launched == 0 {
        // A refused UAC prompt is ERROR_CANCELLED (1223).
        return Err(io::Error::last_os_error());
    }
    let process = info.hProcess;
    if process.is_null() {
        return Err(io::Error::other("the elevated step started without a process handle"));
    }
    let result = wait_for_exit(process, cancel);
    // SAFETY: the handle came from ShellExecuteExW and is closed once.
    unsafe { CloseHandle(process) };
    result
}

fn wait_for_exit(process: HANDLE, cancel: &dyn Fn() -> bool) -> io::Result<i32> {
    let deadline = Instant::now() + ELEVATED_WAIT;
    loop {
        // SAFETY: `process` is a live process handle owned by the caller.
        let waited = unsafe { WaitForSingleObject(process, WAIT_SLICE_MS) };
        if waited == WAIT_OBJECT_0 {
            let mut exit_code: u32 = 0;
            // SAFETY: valid handle and a valid out pointer.
            if unsafe { GetExitCodeProcess(process, &mut exit_code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(exit_code as i32);
        }
        if waited != WAIT_TIMEOUT {
            return Err(io::Error::last_os_error());
        }
        if cancel() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped waiting for the elevated step"));
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the WSL install did not finish in time"));
        }
    }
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
}
