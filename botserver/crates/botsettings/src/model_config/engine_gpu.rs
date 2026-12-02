//! Whether the local engine runs on the graphics card, for Settings.
//!
//! Three facts: the NVIDIA card `nvidia-smi` reports, the backend of the
//! engine on disk (its folder holds `ggml-cuda.dll` or `ggml-vulkan.dll` for
//! a GPU build, only `ggml-cpu-*` for the CPU build), and what the running
//! engine loaded at its last start (see `launch_plan::record_after_load`).

use std::path::Path;
use std::sync::OnceLock;

use serde::Serialize;

use crate::model_config::engine_update;
use crate::on_device_ai::{hardware, launch_plan};

pub(crate) const VARIANT_CPU: &str = "cpu";
pub(crate) const VARIANT_CUDA: &str = "cuda";
pub(crate) const VARIANT_VULKAN: &str = "vulkan";

#[derive(Debug, Clone, Serialize)]
pub(crate) struct GpuStatus {
    /// An NVIDIA graphics card answers `nvidia-smi`.
    pub present: bool,
    /// The card's name, when present.
    pub name: Option<String>,
    /// The backend of the installed engine: `cpu`, `cuda` or `vulkan`;
    /// `None` when no engine is installed.
    pub engine_variant: Option<&'static str>,
    /// The running model uses the graphics card. `None` when no model is
    /// running or the last start could not tell.
    pub in_use: Option<bool>,
}

/// The NVIDIA card's name. A found card is remembered for the process; a
/// failed probe is tried again on the next call.
fn card() -> Option<String> {
    static CARD: OnceLock<String> = OnceLock::new();
    if let Some(name) = CARD.get() {
        return Some(name.clone());
    }
    let probe = hardware::probe();
    if !probe.cuda_usable {
        return None;
    }
    Some(CARD.get_or_init(|| probe.device).clone())
}

/// The backend of the engine in `dir`, from the backend libraries there.
pub(crate) fn engine_variant(dir: &Path) -> &'static str {
    let names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    variant_of(&names)
}

pub(crate) fn variant_of(names: &[String]) -> &'static str {
    if names.iter().any(|name| name.contains("ggml-cuda")) {
        VARIANT_CUDA
    } else if names.iter().any(|name| name.contains("ggml-vulkan")) {
        VARIANT_VULKAN
    } else {
        VARIANT_CPU
    }
}

/// A CPU engine never uses the card; a GPU engine does when its last start
/// loaded the GPU backend. Unknown while no model is running.
pub(crate) fn in_use(variant: Option<&str>, running: bool, loaded_gpu: Option<bool>) -> Option<bool> {
    match (running, variant) {
        (false, _) | (_, None) => None,
        (true, Some(VARIANT_CPU)) => Some(false),
        (true, Some(_)) => loaded_gpu,
    }
}

pub(crate) async fn status(running: bool) -> GpuStatus {
    let name = tokio::task::spawn_blocking(card).await.ok().flatten();
    let engine_variant = engine_update::server_binary()
        .as_deref()
        .and_then(Path::parent)
        .map(engine_variant);
    let loaded_gpu = launch_plan::last_launch().and_then(|record| record.gpu_in_use);
    GpuStatus {
        present: name.is_some(),
        name,
        engine_variant,
        in_use: in_use(engine_variant, running, loaded_gpu),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variant_comes_from_the_backend_libraries() {
        let cpu = vec!["llama-server.exe".to_string(), "ggml-cpu-haswell.dll".to_string(), "ggml-rpc.dll".to_string()];
        assert_eq!(variant_of(&cpu), VARIANT_CPU);
        let cuda = vec!["ggml-cuda.dll".to_string(), "cudart64_13.dll".to_string()];
        assert_eq!(variant_of(&cuda), VARIANT_CUDA);
        assert_eq!(variant_of(&["ggml-vulkan.dll".to_string()]), VARIANT_VULKAN);
    }

    #[test]
    fn a_cpu_engine_is_never_on_the_card_and_idle_is_unknown() {
        assert_eq!(in_use(Some(VARIANT_CPU), true, Some(true)), Some(false));
        assert_eq!(in_use(Some(VARIANT_CUDA), true, Some(true)), Some(true));
        assert_eq!(in_use(Some(VARIANT_CUDA), true, Some(false)), Some(false));
        assert_eq!(in_use(Some(VARIANT_CUDA), true, None), None);
        assert_eq!(in_use(Some(VARIANT_CUDA), false, Some(true)), None);
        assert_eq!(in_use(None, true, None), None);
    }
}
