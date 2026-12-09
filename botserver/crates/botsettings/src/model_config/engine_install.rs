//! First install of the local engine into `stack/bin/llm`.
//!
//! The build pinned for this machine comes first: the CUDA build with its
//! runtime libraries when the GPU can run it. When that fails (no network,
//! a download refused), the portable CPU build is installed instead, from the
//! archive bundled with the desktop installer when there is one (it is only
//! read, the program folder is never written) or else downloaded. Every
//! archive is checked against its pinned SHA-256, downloads go to a writable
//! cache under the stack, and the files installed are recorded for the
//! integrity check made before each start.

use std::path::Path;

use botcore::package_manager::facade::{cpu_engine_url, engine_build_tag, pinned_engine_url, ENGINE_BUILD_FILE};
use botcore::package_manager::{InstallMode, PackageManager};

use super::engine_update::{engine_dir, server_binary};
use crate::on_device_ai::engine_integrity;

/// One way to put an engine on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Attempt {
    /// The `llm` component: the build pinned for this machine, plus the CUDA
    /// runtime libraries when it is a CUDA build.
    Pinned(String),
    /// The portable CPU build alone.
    Cpu(String),
}

impl Attempt {
    fn label(&self) -> &'static str {
        match self {
            Self::Pinned(_) => "pinned build",
            Self::Cpu(_) => "CPU build",
        }
    }
}

/// What to try, in order, for the pinned and the CPU archive URLs.
pub(super) fn attempts(pinned: Option<&str>, cpu: Option<&str>) -> Vec<Attempt> {
    let mut list = Vec::new();
    if let Some(url) = pinned {
        list.push(Attempt::Pinned(url.to_string()));
    }
    if let Some(url) = cpu.filter(|cpu| Some(*cpu) != pinned) {
        list.push(Attempt::Cpu(url.to_string()));
    }
    list
}

/// Install an engine into the (empty) engine folder. `Err` is the reason of
/// the last attempt, for the log.
pub(super) async fn install() -> Result<(), String> {
    let plan = attempts(pinned_engine_url().as_deref(), cpu_engine_url().as_deref());
    if plan.is_empty() {
        return Err("no engine is published for this platform".to_string());
    }
    let dir = engine_dir();
    let mut last = String::new();
    for attempt in plan {
        log::info!("[engine_install] installing the local engine: {}", attempt.label());
        match run(&attempt).await {
            Ok(()) => {
                engine_integrity::forget();
                if let Err(e) = engine_integrity::record(&dir) {
                    log::warn!("[engine_install] {e}");
                }
                log::info!("[engine_install] local engine installed ({})", attempt.label());
                return Ok(());
            }
            Err(e) => {
                log::warn!("[engine_install] {} not installed: {e}", attempt.label());
                last = format!("{}: {e}", attempt.label());
                clear(&dir);
            }
        }
    }
    Err(last)
}

async fn run(attempt: &Attempt) -> Result<(), String> {
    // The engine lives at `<stack>/bin/llm`, and that is what the status and
    // verify handlers read. `PackageManager::new(Local)` instead resolves the
    // base from the process CWD, which in a production container is
    // `/opt/gbo/bin` — so the archive landed in the stray
    // `/opt/gbo/bin/botserver-stack` and the card kept saying "Not installed".
    // Pin the manager to the same stack path the rest of the settings read.
    let stack = std::path::PathBuf::from(botcore::shared::utils::get_stack_path());
    let pm = PackageManager::with_base_path(InstallMode::Local, None, stack)
        .map_err(|e| e.to_string())?;
    match attempt {
        Attempt::Pinned(_) => {
            pm.install("llm").await.map_err(|e| e.to_string())?;
        }
        Attempt::Cpu(url) => {
            pm.download_and_install(url, "llm", Some("llama-server"))
                .await
                .map_err(|e| e.to_string())?;
            if let Some(tag) = engine_build_tag(url) {
                let marker = engine_dir().join(ENGINE_BUILD_FILE);
                if let Err(e) = std::fs::write(&marker, tag) {
                    log::warn!("[engine_install] cannot record the engine build at {}: {e}", marker.display());
                }
            }
        }
    }
    if server_binary().is_none() {
        return Err("the archive was unpacked but llama-server is not in it".to_string());
    }
    Ok(())
}

/// Remove what a failed attempt left, so the next one starts empty.
fn clear(dir: &Path) {
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(dir) {
            log::warn!("[engine_install] cannot remove the partial engine: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUDA: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b12483/llama-b12483-bin-win-cuda-13.5-x64.zip";
    const CPU: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b12483/llama-b12483-bin-win-cpu-x64.zip";

    #[test]
    fn a_gpu_machine_tries_the_cuda_build_then_the_cpu_build() {
        assert_eq!(
            attempts(Some(CUDA), Some(CPU)),
            vec![Attempt::Pinned(CUDA.to_string()), Attempt::Cpu(CPU.to_string())],
        );
    }

    #[test]
    fn a_cpu_machine_installs_the_cpu_build_once() {
        assert_eq!(attempts(Some(CPU), Some(CPU)), vec![Attempt::Pinned(CPU.to_string())]);
        assert_eq!(attempts(None, Some(CPU)), vec![Attempt::Cpu(CPU.to_string())]);
        assert!(attempts(None, None).is_empty());
    }
}
