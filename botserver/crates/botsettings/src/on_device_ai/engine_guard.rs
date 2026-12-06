//! Configuration guard for the local chat engine (#3284).
//!
//! A desktop experiment and a multi-user service do not share a safe engine
//! configuration.  Leaving the inherited defaults (no layer offloaded, one
//! slot, a 32k context) in a service profile produces a silent downgrade: the
//! engine answers one person at a time and does most of the work on the
//! processor, which nobody notices until users connect.  This module owns the
//! rules: it compares the values the engine is about to be started with
//! against the model on disk, the card that is present and the admission gate
//! (#3279), and returns a typed verdict — ready, ready with warnings, or
//! refused with a code the API, readiness and the log can all show.
//!
//! `--ctx-size` is the **total** context of the engine: llama.cpp divides it
//! among the `--parallel` slots, so one slot at 32768 sees 32768 tokens while
//! two slots at 32768 see 16384 each.  Every envelope here names both numbers.
//!
//! The rules are pure and live here; [`super::engine_guard_startup`] is the
//! only part that touches the machine (probe, model metadata, environment).

/// Context the engine must keep for every slot, whatever the profile: below
/// this a conversation cannot hold the system prompt and one answer.
pub const MIN_PER_SLOT_CTX: u32 = 2_048;
/// Overrides the profile detected from the product file (tests, operators).
pub const PROFILE_ENV: &str = "GB_LLM_LOCAL_PROFILE";
/// Slot count the admission gate reads (#3279, owned by `botllm::admission`).
pub const GATE_SLOTS_ENV: &str = "GB_LLM_LOCAL_SLOTS";
/// Room kept for the engine's working buffers beside weights and context.
const BUFFER_RESERVE_MIB: u64 = 1_024;
const MIB: u64 = 1_024 * 1_024;

/// A card with no layer offloaded in a service profile: the intent was GPU
/// answers, the result is processor answers for every user on the machine.
pub const CODE_GPU_OFFLOAD_DISABLED: &str = "config_gpu_offload_disabled";
/// Layers were requested but no usable accelerator was found.
pub const CODE_GPU_LAYERS_WITHOUT_DEVICE: &str = "config_gpu_layers_without_device";
/// The layer count is not `auto`, `-1` or a number.
pub const CODE_GPU_LAYERS_INVALID: &str = "config_gpu_layers_invalid";
/// The requested context is larger than the model was trained on.
pub const CODE_CTX_ABOVE_TRAINED: &str = "config_ctx_above_trained";
/// The context leaves less than [`MIN_PER_SLOT_CTX`] for each slot.
pub const CODE_CTX_TOO_SMALL: &str = "config_ctx_too_small";
/// A context value that is not a positive number.
pub const CODE_CTX_INVALID: &str = "config_ctx_invalid";
/// The admission gate admits more (or fewer) generations than the engine runs.
pub const CODE_SLOTS_ABOVE_GATE: &str = "config_slots_mismatch";
/// Weights plus KV cache do not fit the free video memory of a service host.
pub const CODE_MEMORY_EXCEEDED: &str = "config_memory_exceeded";

/// Every refusal code, so a caller can recognise one in a message.
pub const CONFIG_CODES: &[&str] = &[
    CODE_GPU_OFFLOAD_DISABLED,
    CODE_GPU_LAYERS_WITHOUT_DEVICE,
    CODE_GPU_LAYERS_INVALID,
    CODE_CTX_ABOVE_TRAINED,
    CODE_CTX_TOO_SMALL,
    CODE_CTX_INVALID,
    CODE_SLOTS_ABOVE_GATE,
    CODE_MEMORY_EXCEEDED,
];

/// Which product the engine answers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Many people share one engine behind authentication: no silent downgrade.
    Service,
    /// One person on their own machine: the desktop keeps every profile usable.
    Desktop,
}

impl Profile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Desktop => "desktop",
        }
    }

    /// The profile a product edition describes: `edition=cloud` is a service,
    /// `desktop`/`os` and the no-security single-user installs are desktops.
    pub fn from_product(edition: Option<&str>, shell_mode: bool, no_security: bool) -> Self {
        match edition.map(str::trim) {
            Some("cloud") => Self::Service,
            Some("desktop") | Some("os") => Self::Desktop,
            _ if shell_mode || no_security => Self::Desktop,
            _ => Self::Service,
        }
    }
}

/// How many model layers the engine was asked to place on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuPlan {
    /// No layer count given: the engine fits as many layers as the card holds.
    Auto,
    /// `-1`: every layer must go to the card (an explicit accelerator intent).
    All,
    /// An explicit count from configuration (`0` means "processor only").
    Explicit(u32),
}

/// Facts about the model file the engine will load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFacts {
    pub bytes: u64,
    /// `{arch}.context_length` from the model metadata, when readable.
    pub trained_ctx: Option<u32>,
    /// `{arch}.block_count` (total transformer layers), when readable.
    pub layers: Option<u32>,
}

impl ModelFacts {
    /// Facts for a model whose metadata could not be read.
    pub fn from_size(bytes: u64) -> Self {
        Self {
            bytes,
            trained_ctx: None,
            layers: None,
        }
    }
}

/// Facts about the accelerator this host offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceFacts {
    pub device: String,
    /// Free video memory in MiB; `None` means no usable accelerator.
    pub free_mib: Option<u64>,
}

impl DeviceFacts {
    pub fn present(&self) -> bool {
        self.free_mib.is_some()
    }

    /// A host with no accelerator at all.
    pub fn none() -> Self {
        Self {
            device: "CPU only".to_string(),
            free_mib: None,
        }
    }
}

/// Where a value came from, so the startup line can name its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    pub gpu_layers: &'static str,
    pub ctx_size: &'static str,
    pub slots: &'static str,
    pub gate_slots: &'static str,
}

/// The values the engine will be started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub model_file: String,
    pub profile: Profile,
    pub gpu_layers: GpuPlan,
    /// `--ctx-size`, the total across slots.
    pub ctx_size: u32,
    pub slots: u32,
    /// The slot count the admission gate currently holds, when known.
    pub gate_slots: Option<usize>,
    pub sources: Sources,
}

/// A typed refusal: a stable code plus one actionable, non-secret sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    /// The message a caller can hand back verbatim: `code: detail`.
    pub fn describe(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }
}

/// What the configuration implies for memory, slots and placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub slots: u32,
    /// `--ctx-size` as handed to the engine: the total across slots.
    pub total_ctx: u32,
    /// Tokens one slot really sees (`total_ctx / slots`).
    pub per_slot_ctx: u32,
    pub weights_mib: u64,
    pub kv_mib: u64,
    /// Weights + KV cache + working buffers.
    pub need_mib: u64,
    pub free_mib: Option<u64>,
    pub gpu_layers: GpuPlan,
}

/// The verdict for one configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ready(Envelope),
    /// Starts, but the operator must know what it costs.
    Warned(Envelope, Vec<String>),
    Refused(Refusal),
}

impl Verdict {
    pub fn envelope(&self) -> Option<&Envelope> {
        match self {
            Self::Ready(envelope) | Self::Warned(envelope, _) => Some(envelope),
            Self::Refused(_) => None,
        }
    }

    pub fn refusal(&self) -> Option<&Refusal> {
        match self {
            Self::Refused(refusal) => Some(refusal),
            _ => None,
        }
    }

    pub fn is_refused(&self) -> bool {
        self.refusal().is_some()
    }
}

/// Validate one configuration against the model, the card and the gate.
///
/// Refusals are ordered so the first blocking problem is the one reported: a
/// context that cannot work at all, then one the model was never trained for,
/// then slot disagreement, then offload, then memory.  The desktop profile
/// turns every capacity problem into a warning so a laptop stays usable.
pub fn evaluate(config: &EngineConfig, model: &ModelFacts, device: &DeviceFacts) -> Verdict {
    let slots = config.slots.max(1);
    let per_slot_ctx = config.ctx_size / slots;
    let weights_mib = model.bytes / MIB;
    let kv_mib = super::launch_plan::kv_mib(config.ctx_size);
    let need_mib = weights_mib
        .saturating_add(kv_mib)
        .saturating_add(BUFFER_RESERVE_MIB);
    let envelope = Envelope {
        slots,
        total_ctx: config.ctx_size,
        per_slot_ctx,
        weights_mib,
        kv_mib,
        need_mib,
        free_mib: device.free_mib,
        gpu_layers: config.gpu_layers,
    };

    if per_slot_ctx < MIN_PER_SLOT_CTX {
        return Verdict::Refused(Refusal {
            code: CODE_CTX_TOO_SMALL,
            message: format!(
                "ctx-size {} over {slots} slot(s) leaves {per_slot_ctx} tokens per slot; the \
                 engine needs at least {MIN_PER_SLOT_CTX} per slot. Raise llm-server-ctx-size or \
                 lower llm-server-parallel.",
                config.ctx_size
            ),
        });
    }
    if let Some(trained) = model
        .trained_ctx
        .filter(|trained| *trained > 0 && config.ctx_size > *trained)
    {
        return Verdict::Refused(Refusal {
            code: CODE_CTX_ABOVE_TRAINED,
            message: format!(
                "ctx-size {} is larger than the {trained} tokens {} was trained on; the extra \
                 window is not a context the model knows. Lower llm-server-ctx-size to {trained} \
                 or less.",
                config.ctx_size, config.model_file
            ),
        });
    }
    if let Some(gate) = config.gate_slots.filter(|gate| *gate as u32 > slots) {
        return Verdict::Refused(Refusal {
            code: CODE_SLOTS_ABOVE_GATE,
            message: format!(
                "the admission gate admits {gate} generation(s) at once but the engine runs \
                 {slots}; the surplus requests would queue on the engine and time out. Set \
                 {GATE_SLOTS_ENV}={slots} or start the engine with --parallel {gate}."
            ),
        });
    }

    let mut warnings: Vec<String> = Vec::new();
    if let Some(gate) = config.gate_slots.filter(|gate| (*gate as u32) < slots) {
        warnings.push(format!(
            "the admission gate admits {gate} generation(s) while the engine runs {slots}; \
             capacity stays unused until {GATE_SLOTS_ENV}={slots}."
        ));
    }
    match config.gpu_layers {
        GpuPlan::Explicit(0) => {
            if device.present() && config.profile == Profile::Service {
                return Verdict::Refused(Refusal {
                    code: CODE_GPU_OFFLOAD_DISABLED,
                    message: format!(
                        "llm-server-gpu-layers=0 runs every layer on the processor although {} \
                         with {} MiB free is present; on a service profile answers stay many times \
                         slower. Set llm-server-gpu-layers=auto, or leave it empty to offload every \
                         layer that fits.",
                        device.device,
                        device.free_mib.unwrap_or(0)
                    ),
                });
            }
            warnings.push(
                "llm-server-gpu-layers=0: every layer runs on the processor and answers will be \
                 many times slower than the card allows."
                    .to_string(),
            );
        }
        GpuPlan::Explicit(layers) => {
            if !device.present() {
                return Verdict::Refused(Refusal {
                    code: CODE_GPU_LAYERS_WITHOUT_DEVICE,
                    message: format!(
                        "llm-server-gpu-layers={layers} was requested but no usable accelerator was \
                         detected; set llm-server-gpu-layers=0 to run on the processor on purpose, \
                         or install the card driver."
                    ),
                });
            }
            if let Some(total) = model.layers.filter(|total| *total > 0 && *total > layers) {
                warnings.push(format!(
                    "{layers}/{total} layers on the card: {} layer(s) run on the processor.",
                    total - layers
                ));
            }
        }
        GpuPlan::Auto => {
            if !device.present() {
                warnings.push(
                    "no usable accelerator detected: the engine runs on the processor.".to_string(),
                );
            }
        }
        GpuPlan::All => {
            if !device.present() {
                return Verdict::Refused(Refusal {
                    code: CODE_GPU_LAYERS_WITHOUT_DEVICE,
                    message: "llm-server-gpu-layers=-1 asks for every layer on the card, but no \
                              usable accelerator was detected; set it to 0 to run on the processor \
                              on purpose, or install the card driver."
                        .to_string(),
                });
            }
        }
    }
    if let Some(free) = device.free_mib.filter(|free| need_mib > *free) {
        let message = format!(
            "the model needs about {need_mib} MiB ({} MiB weights + {kv_mib} MiB KV cache + \
             {BUFFER_RESERVE_MIB} MiB buffers) but only {free} MiB of video memory is free.",
            weights_mib
        );
        return match config.profile {
            Profile::Service => Verdict::Refused(Refusal {
                code: CODE_MEMORY_EXCEEDED,
                message: format!(
                    "{message} A service cannot share this host with a model that overcommits the \
                     card; use a smaller model or a smaller llm-server-ctx-size."
                ),
            }),
            Profile::Desktop => {
                warnings.push(format!(
                    "{message} Part of the model will run on the processor."
                ));
                Verdict::Warned(envelope, warnings)
            }
        };
    }
    if warnings.is_empty() {
        Verdict::Ready(envelope)
    } else {
        Verdict::Warned(envelope, warnings)
    }
}

#[cfg(test)]
#[path = "engine_guard_tests.rs"]
mod engine_guard_tests;
