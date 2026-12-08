//! Startup guard for the legacy chat launcher (#3284).
//!
//! The managed runtime validates a start through
//! `botsettings::on_device_ai::engine_guard`; this is the same contract for the
//! unmanaged path, where [`start_llm_server`] builds the `llama-server` line
//! straight from `config.csv`.  An operator who enables the local engine for a
//! service profile and leaves the inherited defaults (no layer offloaded, one
//! slot, a 32k context) gets a refusal with the same code an operator of the
//! managed runtime sees, instead of an engine that silently answers every user
//! from the processor.
//!
//! The rules here are deliberately narrow: this path has no launch plan (the
//! context and the layer count come from configuration) and reads no model
//! metadata, so it checks the values it is about to pass.  Weights-versus-VRAM
//! arithmetic and the trained-context comparison stay in the managed guard,
//! which also runs on recovery; a configuration refused here is refused there
//! too, so recovery cannot reintroduce it.

use super::SafeCommand;

/// Context the engine must keep for every slot, whatever the profile.
pub const MIN_PER_SLOT_CTX: u32 = 2_048;
/// Slot count the admission gate reads (#3279, owned by `admission::policy`).
pub const GATE_SLOTS_ENV: &str = "GB_LLM_LOCAL_SLOTS";
/// Overrides the profile detected from the product file.
pub const PROFILE_ENV: &str = "GB_LLM_LOCAL_PROFILE";

pub const CODE_GPU_OFFLOAD_DISABLED: &str = "config_gpu_offload_disabled";
pub const CODE_GPU_LAYERS_WITHOUT_DEVICE: &str = "config_gpu_layers_without_device";
pub const CODE_GPU_LAYERS_INVALID: &str = "config_gpu_layers_invalid";
pub const CODE_CTX_TOO_SMALL: &str = "config_ctx_too_small";
pub const CODE_CTX_INVALID: &str = "config_ctx_invalid";
pub const CODE_SLOTS_ABOVE_GATE: &str = "config_slots_mismatch";
pub const CODE_PARALLEL_INVALID: &str = "config_parallel_invalid";
pub const CODE_GATE_SLOTS_INVALID: &str = "config_gate_slots_invalid";

/// The most slots a single engine is allowed to open on this path.
const MAX_PARALLEL: u32 = 64;

/// Which product the engine answers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Service,
    Desktop,
}

/// What the card on this host offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// A usable accelerator answered the probe.
    pub present: bool,
    /// Free video memory in MiB, when the probe reported it.
    pub free_mib: Option<u64>,
}

impl Device {
    pub fn none() -> Self {
        Self {
            name: "CPU only".to_string(),
            present: false,
            free_mib: None,
        }
    }
}

/// The configuration values the legacy launcher read for this start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawConfig<'a> {
    pub model_file: &'a str,
    pub gpu_layers: &'a str,
    pub parallel: &'a str,
    pub ctx_size: &'a str,
    pub profile: Profile,
    pub gate_slots: Option<usize>,
}

/// The values the launcher may hand to `llama-server` after validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub gpu_layers: u32,
    pub parallel: u32,
    /// `--ctx-size`: the total context, divided among the slots by the engine.
    pub ctx_size: u32,
}

/// Validate one legacy configuration; `Err` carries `code: message`.
pub fn check(raw: &RawConfig<'_>, device: &Device) -> Result<Plan, String> {
    let parallel = match raw.parallel.trim().parse::<u32>() {
        Ok(slots) if (1..=MAX_PARALLEL).contains(&slots) => slots,
        _ => {
            return Err(format!(
                "{CODE_PARALLEL_INVALID}: llm-server-parallel={:?} is not a slot count between 1 \
                 and {MAX_PARALLEL}.",
                raw.parallel
            ))
        }
    };
    let ctx_size = match raw.ctx_size.trim().parse::<u32>() {
        Ok(ctx) if ctx > 0 => ctx,
        _ => {
            return Err(format!(
                "{CODE_CTX_INVALID}: llm-server-ctx-size={:?} is not a positive number.",
                raw.ctx_size
            ))
        }
    };
    let per_slot = ctx_size / parallel;
    if per_slot < MIN_PER_SLOT_CTX {
        return Err(format!(
            "{CODE_CTX_TOO_SMALL}: ctx-size {ctx_size} over {parallel} slot(s) leaves {per_slot} \
             tokens per slot; the engine needs at least {MIN_PER_SLOT_CTX} per slot. Raise \
             llm-server-ctx-size or lower llm-server-parallel."
        ));
    }
    match raw.gate_slots {
        Some(gate) if gate as u32 > parallel => {
            return Err(format!(
                "{CODE_SLOTS_ABOVE_GATE}: the admission gate admits {gate} generation(s) at once \
                 but the engine runs {parallel}. Set {GATE_SLOTS_ENV}={parallel} or raise \
                 llm-server-parallel."
            ));
        }
        Some(gate) if (gate as u32) < parallel => log::warn!(
            "[llm_startup_guard] the admission gate admits {gate} generation(s) while the engine \
             runs {parallel}; capacity stays unused until {GATE_SLOTS_ENV}={parallel}"
        ),
        _ => {}
    }
    let gpu_layers = match raw.gpu_layers.trim() {
        "" | "0" => 0,
        value => match value.parse::<u32>() {
            Ok(layers) => layers,
            Err(_) => {
                return Err(format!(
                    "{CODE_GPU_LAYERS_INVALID}: llm-server-gpu-layers={value:?} is not a layer \
                     count; use 0 for the processor or a number of layers."
                ))
            }
        },
    };
    if gpu_layers == 0 && raw.profile == Profile::Service && device.present {
        return Err(format!(
            "{CODE_GPU_OFFLOAD_DISABLED}: llm-server-gpu-layers=0 runs every layer on the \
             processor although {} with {} MiB free is present; a service profile answers many \
             times slower that way. Set llm-server-gpu-layers to the layer count that fits.",
            device.name,
            device.free_mib.unwrap_or(0)
        ));
    }
    if gpu_layers > 0 && !device.present {
        return Err(format!(
            "{CODE_GPU_LAYERS_WITHOUT_DEVICE}: llm-server-gpu-layers={gpu_layers} was requested \
             but no usable accelerator was detected; set it to 0 to run on the processor on \
             purpose, or install the card driver."
        ));
    }
    log::info!(
        "[llm_startup_guard] profile={} model={} gpu_layers={} (source=config:llm-server-gpu-layers) \
         ctx={} total / {} per slot (source=config:llm-server-ctx-size) slots={} \
         (source=config:llm-server-parallel) gate_slots={} (source={}) device={} vram_free={} \
         verdict=ready",
        profile_name(raw.profile),
        raw.model_file,
        gpu_layers,
        ctx_size,
        per_slot,
        parallel,
        raw.gate_slots.map_or_else(|| "unset".to_string(), |gate| gate.to_string()),
        if raw.gate_slots.is_some() {
            "env:GB_LLM_LOCAL_SLOTS"
        } else {
            "env:unset"
        },
        device.name,
        device.free_mib.map_or_else(|| "none".to_string(), |free| format!("{free} MiB")),
    );
    Ok(Plan {
        gpu_layers,
        parallel,
        ctx_size,
    })
}

fn profile_name(profile: Profile) -> &'static str {
    match profile {
        Profile::Service => "service",
        Profile::Desktop => "desktop",
    }
}

/// The profile for this deployment: [`PROFILE_ENV`] first, then the product
/// edition (`edition=cloud` is a service; `desktop`/`os` and the no-security
/// single-user installs are desktops).
pub fn current_profile() -> Profile {
    if let Ok(raw) = std::env::var(PROFILE_ENV) {
        match raw.trim().to_ascii_lowercase().as_str() {
            "service" | "cloud" | "server" => return Profile::Service,
            "desktop" | "local" | "os" | "development" => return Profile::Desktop,
            "" => {}
            other => log::warn!(
                "[llm_startup_guard] {PROFILE_ENV}={other} is not a profile; using the product edition"
            ),
        }
    }
    match botcore::product::PRODUCT_CONFIG.read() {
        Ok(product) => match product.edition.as_deref().map(str::trim) {
            Some("cloud") => Profile::Service,
            Some("desktop") | Some("os") => Profile::Desktop,
            _ if product.shell_mode || product.no_security => Profile::Desktop,
            _ => Profile::Service,
        },
        Err(_) => {
            log::warn!(
                "[llm_startup_guard] product configuration lock is poisoned; assuming a service deployment"
            );
            Profile::Service
        }
    }
}

/// The slot count the admission gate holds, from the environment it was built
/// from.  `None` means the gate owns its own default and there is nothing to
/// disagree with yet.
pub fn gate_slots() -> Option<usize> {
    std::env::var(GATE_SLOTS_ENV)
        .ok()
        .and_then(|raw| parse_gate_slots(&raw).ok())
}

/// Validate the operator-provided capacity before the launcher falls back to
/// the admission policy's default.  Treating a typo as "unset" makes the
/// engine and admission gate appear healthy while using different capacity.
pub fn gate_slots_error() -> Option<String> {
    let raw = std::env::var(GATE_SLOTS_ENV).ok()?;
    validate_gate_slots(Some(&raw))
        .err()
        .map(|reason| format!("{CODE_GATE_SLOTS_INVALID}: {GATE_SLOTS_ENV}={raw:?} {reason}"))
}

fn validate_gate_slots(raw: Option<&str>) -> Result<Option<usize>, &'static str> {
    raw.map(parse_gate_slots).transpose()
}

fn parse_gate_slots(raw: &str) -> Result<usize, &'static str> {
    match raw.trim().parse::<usize>() {
        Ok(slots) if slots > 0 => Ok(slots),
        Ok(_) => Err("must be greater than zero"),
        Err(_) => Err("must be a positive integer"),
    }
}

/// Ask `nvidia-smi` for the first card's name and free memory.
///
/// Best effort, like the settings page probe: a machine without the tool (or
/// without a card) yields [`Device::none`], and the guard then only complains
/// about an explicit layer count.
pub fn probe_device() -> Device {
    let command = match SafeCommand::new("nvidia-smi") {
        Ok(command) => command,
        Err(error) => {
            log::warn!("[llm_startup_guard] cannot query nvidia-smi: {error}");
            return Device::none();
        }
    };
    let command = match command
        .arg("--query-gpu=name,memory.free")
        .and_then(|command| command.arg("--format=csv,noheader,nounits"))
    {
        Ok(command) => command,
        Err(error) => {
            log::warn!("[llm_startup_guard] nvidia-smi arguments rejected: {error}");
            return Device::none();
        }
    };
    match command.execute() {
        Ok(output) if output.status.success() => {
            parse_device_line(&String::from_utf8_lossy(&output.stdout)).unwrap_or_else(Device::none)
        }
        Ok(output) => {
            log::warn!("[llm_startup_guard] nvidia-smi exited {}", output.status);
            Device::none()
        }
        Err(error) => {
            log::warn!("[llm_startup_guard] nvidia-smi failed: {error}");
            Device::none()
        }
    }
}

/// Parse `name, memory.free` (MiB) from `nvidia-smi --format=csv,noheader`.
pub fn parse_device_line(stdout: &str) -> Option<Device> {
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let (name, free) = line.rsplit_once(',')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let free_mib: Option<u64> = free
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|free| free.is_finite() && *free >= 0.0)
        .map(|free| free.round() as u64);
    Some(Device {
        name: name.to_string(),
        present: true,
        free_mib,
    })
}

#[cfg(test)]
#[path = "startup_guard_tests.rs"]
mod startup_guard_tests;
