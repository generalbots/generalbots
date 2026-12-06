//! Startup wiring for the local engine guard (#3284).
//!
//! [`super::engine_guard`] owns the rules; this module reads the values the
//! engine is about to be started with, names where each of them came from,
//! logs one line describing the resulting envelope, and turns a refusal into
//! `code: message` so the API and readiness can report it.  Every path that
//! starts the engine — boot, recovery, restart and a profile switch — goes
//! through [`check`], which is what keeps a rejected configuration from
//! coming back through a retry with inherited defaults.

use super::engine_guard::{
    self, DeviceFacts, EngineConfig, GpuPlan, ModelFacts, Profile, Refusal, Sources, Verdict,
    CODE_CTX_INVALID, CODE_GPU_LAYERS_INVALID, GATE_SLOTS_ENV, PROFILE_ENV,
};

/// The last [`describe`] line, so readiness and the settings page can show the
/// same values the guard validated.
static LAST_REPORT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The most recent guard line, or `None` before the first start was checked.
pub fn last_report() -> Option<String> {
    LAST_REPORT.lock().ok().and_then(|slot| slot.clone())
}

fn record_report(line: &str) {
    if let Ok(mut slot) = LAST_REPORT.lock() {
        *slot = Some(line.to_string());
    }
}

/// The profile for this deployment: `GB_LLM_LOCAL_PROFILE` first, then the
/// product edition (`edition=cloud` is a service; `desktop`/`os` and the
/// no-security single-user installs are desktops).
pub fn current_profile() -> Profile {
    if let Ok(raw) = std::env::var(PROFILE_ENV) {
        match raw.trim().to_ascii_lowercase().as_str() {
            "service" | "cloud" | "server" => return Profile::Service,
            "desktop" | "local" | "os" | "development" => return Profile::Desktop,
            "" => {}
            other => log::warn!(
                "[engine_guard] {PROFILE_ENV}={other} is not a profile; using the product edition"
            ),
        }
    }
    match botcore::product::PRODUCT_CONFIG.read() {
        Ok(product) => Profile::from_product(
            product.edition.as_deref(),
            product.shell_mode,
            product.no_security,
        ),
        Err(_) => {
            log::warn!(
                "[engine_guard] product configuration lock is poisoned; assuming a service deployment"
            );
            Profile::Service
        }
    }
}

/// Validate the engine start requested by [`super::runtime_ctl`].
///
/// `original` is the request as configuration produced it (an empty context
/// or layer count means "size it at start"), `resolved` is what the launch
/// plan decided.  A context the plan sized itself is capped to the context the
/// model was trained on; a context an operator asked for is refused instead.
/// On a refusal the returned string starts with the refusal code, so
/// `runtime_ctl::failure_code` and readiness report it distinctly from a model
/// process that is merely starting.
pub fn check(
    original: &super::runtime_ctl::DesiredRuntime,
    resolved: &mut super::runtime_ctl::DesiredRuntime,
) -> Result<(), String> {
    let gpu_layers = match parse_gpu_layers(&resolved.gpu_layers) {
        Ok(plan) => plan,
        Err(refusal) => {
            log::error!("[engine_guard] not starting: {}", refusal.message);
            return Err(refusal.describe());
        }
    };
    let mut ctx_size = match resolved.ctx_size.trim().parse::<u32>() {
        Ok(ctx) if ctx > 0 => ctx,
        _ => {
            let refusal = Refusal {
                code: CODE_CTX_INVALID,
                message: format!(
                    "llm-server-ctx-size={:?} is not a positive number; use a token count such as \
                     8192, or leave it empty to size it from the free video memory.",
                    resolved.ctx_size
                ),
            };
            log::error!("[engine_guard] not starting: {}", refusal.message);
            return Err(refusal.describe());
        }
    };
    let model = model_facts(&resolved.model_path);
    // The plan sizes an empty context from the free video memory; a card with
    // room does not make the model able to read the window, so cap it to the
    // trained limit instead of refusing a value the operator never chose.
    let auto_sized = original.ctx_size.trim().is_empty();
    let capped = if auto_sized {
        cap_auto_ctx(model.trained_ctx, ctx_size)
    } else {
        None
    };
    if let Some(capped) = capped {
        log::warn!(
            "[engine_guard] capping the planned context from {ctx_size} to {capped} tokens, the \
             window {} was trained on",
            model_file_name(&resolved.model_file),
        );
        ctx_size = capped;
        resolved.ctx_size = capped.to_string();
    }
    let gate_slots = gate_slots();
    let config = EngineConfig {
        model_file: resolved.model_file.clone(),
        profile: current_profile(),
        gpu_layers,
        ctx_size,
        slots: super::launch_plan::PARALLEL_SLOTS,
        gate_slots,
        sources: Sources {
            gpu_layers: if original.gpu_layers.trim().is_empty() {
                "launch_plan:fit-target"
            } else {
                "config:llm-server-gpu-layers"
            },
            ctx_size: if original.ctx_size.trim().is_empty() {
                "auto:free-vram"
            } else {
                "config:llm-server-ctx-size"
            },
            slots: "launch_plan:PARALLEL_SLOTS",
            gate_slots: if gate_slots.is_some() {
                "env:GB_LLM_LOCAL_SLOTS"
            } else {
                "env:unset"
            },
        },
    };
    let device = device_facts();
    let verdict = engine_guard::evaluate(&config, &model, &device);
    let line = describe(&config, &model, &device, &verdict);
    record_report(&line);
    match &verdict {
        Verdict::Ready(_) => log::info!("{line}"),
        Verdict::Warned(_, warnings) => {
            log::warn!("{line}");
            for warning in warnings {
                log::warn!("[engine_guard] {warning}");
            }
        }
        Verdict::Refused(refusal) => {
            log::error!("{line}");
            log::error!("[engine_guard] not starting: {}", refusal.message);
            return Err(refusal.describe());
        }
    }
    Ok(())
}

/// The slot count the admission gate holds, read from the environment it was
/// built from (unset or unusable means the gate owns its own default).
pub fn gate_slots() -> Option<usize> {
    std::env::var(GATE_SLOTS_ENV)
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|slots| *slots > 0)
}

/// One line naming every value, where it came from and the verdict.
pub fn describe(
    config: &EngineConfig,
    model: &ModelFacts,
    device: &DeviceFacts,
    verdict: &Verdict,
) -> String {
    let slots = config.slots.max(1);
    let (total_ctx, per_slot_ctx, kv_mib) = verdict.envelope().map_or_else(
        || {
            (
                config.ctx_size,
                config.ctx_size / slots,
                super::launch_plan::kv_mib(config.ctx_size),
            )
        },
        |envelope| (envelope.total_ctx, envelope.per_slot_ctx, envelope.kv_mib),
    );
    let gpu_layers = match config.gpu_layers {
        GpuPlan::Auto => "auto".to_string(),
        GpuPlan::All => "all".to_string(),
        GpuPlan::Explicit(layers) => layers.to_string(),
    };
    let gate = config
        .gate_slots
        .map_or_else(|| "unset".to_string(), |gate| gate.to_string());
    let trained = model
        .trained_ctx
        .map_or_else(|| "unknown".to_string(), |trained| trained.to_string());
    let free = device
        .free_mib
        .map_or_else(|| "none".to_string(), |free| format!("{free} MiB"));
    let verdict_text = match verdict {
        Verdict::Ready(_) => "ready".to_string(),
        Verdict::Warned(_, warnings) => format!("ready with {} warning(s)", warnings.len()),
        Verdict::Refused(refusal) => format!("refused ({})", refusal.code),
    };
    format!(
        "[engine_guard] profile={profile} model={model} weights={weights} MiB ctx={total} total / \
         {per_slot} per slot (source={ctx_source}) gpu_layers={layers} (source={gpu_source}) \
         slots={slots} (source={slots_source}) gate_slots={gate} (source={gate_source}) \
         model_ctx_train={trained} kv={kv} MiB vram_free={free} verdict={verdict}",
        profile = config.profile.as_str(),
        model = config.model_file,
        weights = model.bytes / (1_024 * 1_024),
        total = total_ctx,
        per_slot = per_slot_ctx,
        ctx_source = config.sources.ctx_size,
        layers = gpu_layers,
        gpu_source = config.sources.gpu_layers,
        slots = slots,
        slots_source = config.sources.slots,
        gate = gate,
        gate_source = config.sources.gate_slots,
        trained = trained,
        kv = kv_mib,
        free = free,
        verdict = verdict_text,
    )
}

/// An explicit layer count (including `0`); empty or `auto` means the engine
/// fits the layers itself, `-1` asks for every layer.
pub fn parse_gpu_layers(raw: &str) -> Result<GpuPlan, Refusal> {
    let value = raw.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("auto") {
        return Ok(GpuPlan::Auto);
    }
    if value == "-1" {
        return Ok(GpuPlan::All);
    }
    match value.parse::<u32>() {
        Ok(layers) if layers <= 9_999 => Ok(GpuPlan::Explicit(layers)),
        _ => Err(Refusal {
            code: CODE_GPU_LAYERS_INVALID,
            message: format!(
                "llm-server-gpu-layers={raw:?} is not a layer count; use auto, -1 or a number of \
                 layers."
            ),
        }),
    }
}

/// Facts about the model file on disk, including its trained context when the
/// metadata can be read.
pub fn model_facts(path: &str) -> ModelFacts {
    let bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    match super::model_metadata::read_facts(path) {
        Some(facts) => ModelFacts {
            bytes,
            trained_ctx: facts.trained_ctx,
            layers: facts.layers,
        },
        None => ModelFacts::from_size(bytes),
    }
}

/// The context a plan may start with when the model knows less: `Some(capped)`
/// only when the trained window is smaller than the planned one.
pub fn cap_auto_ctx(trained_ctx: Option<u32>, planned: u32) -> Option<u32> {
    trained_ctx.filter(|trained| *trained > 0 && *trained < planned)
}

/// The file name of a model path, for log lines.
fn model_file_name(model_file: &str) -> &str {
    model_file.rsplit(['/', '\\']).next().unwrap_or(model_file)
}

/// Facts about this host's accelerator, as the settings page measures them.
pub fn device_facts() -> DeviceFacts {
    let probe = super::hardware::probe();
    DeviceFacts {
        device: probe.device,
        free_mib: probe.cuda_usable.then_some(u64::from(probe.vram_free_mib)),
    }
}

#[cfg(test)]
#[path = "engine_guard_startup_tests.rs"]
mod engine_guard_startup_tests;
