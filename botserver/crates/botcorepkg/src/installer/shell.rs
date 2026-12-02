use super::*;

#[cfg(target_os = "windows")]
pub(super) fn safe_nvcc_version() -> Option<std::process::Output> {
    SafeCommand::new("nvcc")
        .and_then(|c| c.arg("--version"))
        .ok()
        .and_then(|cmd| cmd.execute().ok())
}

/// `nvidia-smi`'s summary, which names the CUDA version the driver supports.
/// The bare name may not resolve in the cleared environment, so the driver's
/// copy in System32 is tried as well.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(super) fn safe_nvidia_smi() -> Option<std::process::Output> {
    nvidia_smi_with(&[])
}

/// The driver version alone ("621.40"), from the machine-readable query:
/// its format does not change with the summary's wording.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(super) fn safe_nvidia_driver_version() -> Option<std::process::Output> {
    nvidia_smi_with(&["--query-gpu=driver_version", "--format=csv,noheader"])
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn nvidia_smi_with(args: &[&str]) -> Option<std::process::Output> {
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".to_string());
    let full = format!("{system_root}\\System32\\nvidia-smi.exe");
    ["nvidia-smi".to_string(), full].into_iter().find_map(|program| {
        let mut cmd = SafeCommand::new(&program).ok()?;
        for arg in args {
            cmd = cmd.arg(*arg).ok()?;
        }
        cmd.execute().ok().filter(|out| out.status.success())
    })
}

pub fn safe_sh_command(script: &str) -> Option<std::process::Output> {
    safe_shell_command(script)
}

pub fn safe_shell_command(script: &str) -> Option<std::process::Output> {
    #[cfg(target_os = "windows")]
    {
        SafeCommand::new("cmd")
            .and_then(|c| c.arg("/C"))
            .and_then(|c| c.trusted_shell_script_arg(script))
            .ok()
            .and_then(|cmd| cmd.execute().ok())
    }

    #[cfg(not(target_os = "windows"))]
    {
        SafeCommand::new("sh")
            .and_then(|c| c.arg("-c"))
            .and_then(|c| c.trusted_shell_script_arg(script))
            .ok()
            .and_then(|cmd| cmd.execute().ok())
    }
}

pub fn safe_pgrep(args: &[&str]) -> Option<std::process::Output> {
    #[cfg(target_os = "windows")]
    {
        let filter = args.join(" ");
        SafeCommand::new("tasklist")
            .and_then(|c| c.arg("/FI"))
            .and_then(|c| c.arg(&format!("IMAGENAME eq {}", filter)))
            .ok()
            .and_then(|cmd| cmd.execute().ok())
    }

    #[cfg(not(target_os = "windows"))]
    {
        SafeCommand::new("pgrep")
            .and_then(|c| c.args(args))
            .ok()
            .and_then(|cmd| cmd.execute().ok())
    }
}
