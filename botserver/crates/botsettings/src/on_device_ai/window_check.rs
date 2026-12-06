//! What the engine says it is really running (#3284).
//!
//! The guard validates what botserver *asks* for; `/props` reports what the
//! installed `llama-server` *opened*.  The two can differ (an older build that
//! rounds the context, a flag it silently ignores, a rebuilt engine), so after
//! the chat runtime becomes healthy this compares the reported window with the
//! validated launch record and logs the answer.  `--ctx-size` is the total
//! context: the per-slot figure the engine reports must be the total divided
//! by the slot count.

use std::time::Duration;

use serde::Deserialize;

/// The parts of `/props` this check reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineProps {
    /// Tokens one slot really sees (`default_generation_settings.n_ctx`).
    pub per_slot_ctx: Option<u32>,
    /// Slots the engine opened (`total_slots`).
    pub slots: Option<u32>,
}

/// The disagreement between the requested window and the reported one.
///
/// `None` when they agree, or when the engine reports nothing this check can
/// compare (an engine build without `/props`) — a missing answer is not a
/// mismatch.
pub fn window_mismatch(total_ctx: u32, desired_slots: u32, props: &EngineProps) -> Option<String> {
    let slots = desired_slots.max(1);
    let expected_per_slot = total_ctx / slots;
    let mut problems: Vec<String> = Vec::new();
    if let Some(reported) = props.slots {
        if reported != slots {
            problems.push(format!(
                "the engine opened {reported} slot(s), the launch plan asked for {slots}"
            ));
        }
    }
    if let Some(reported) = props.per_slot_ctx {
        if reported != expected_per_slot {
            problems.push(format!(
                "the engine gives every slot {reported} tokens, the plan asked for \
                 {expected_per_slot} ({total_ctx} total over {slots} slot(s))"
            ));
        }
    }
    if problems.is_empty() {
        None
    } else {
        Some(problems.join("; "))
    }
}

/// `/props` as `llama-server` answers it; unknown fields are ignored so a
/// newer engine keeps this check working.
#[derive(Debug, Deserialize)]
struct PropsBody {
    #[serde(default)]
    total_slots: Option<u32>,
    #[serde(default)]
    default_generation_settings: Option<GenerationSettings>,
}

#[derive(Debug, Deserialize)]
struct GenerationSettings {
    #[serde(default)]
    n_ctx: Option<u32>,
}

fn props_from_body(body: &str) -> Option<EngineProps> {
    let parsed: PropsBody = serde_json::from_str(body).ok()?;
    let props = EngineProps {
        per_slot_ctx: parsed
            .default_generation_settings
            .and_then(|settings| settings.n_ctx),
        slots: parsed.total_slots,
    };
    (props.per_slot_ctx.is_some() || props.slots.is_some()).then_some(props)
}

/// Ask the chat runtime what it opened and compare it with the launch record.
///
/// Called right after the runtime reports healthy; never fails a start, it
/// only logs.
pub async fn verify() {
    let Some(record) = super::launch_plan::last_launch() else {
        return;
    };
    let Ok(total_ctx) = record.ctx_size.trim().parse::<u32>() else {
        return;
    };
    let Some(props) = fetch(Duration::from_secs(2)).await else {
        log::warn!(
            "[engine_guard] /props did not answer; the launched window (ctx={total_ctx}) could \
             not be confirmed by the engine"
        );
        return;
    };
    match window_mismatch(total_ctx, super::launch_plan::PARALLEL_SLOTS, &props) {
        Some(problem) => log::error!(
            "[engine_guard] the engine does not run the window that was validated: {problem}"
        ),
        None => log::info!(
            "[engine_guard] window confirmed by the engine: {} total / {} per slot over {} slot(s)",
            total_ctx,
            total_ctx / super::launch_plan::PARALLEL_SLOTS.max(1),
            props.slots.unwrap_or(super::launch_plan::PARALLEL_SLOTS),
        ),
    }
}

async fn fetch(timeout: Duration) -> Option<EngineProps> {
    let client = reqwest::Client::builder()
        .connect_timeout(timeout)
        .timeout(timeout)
        .build()
        .ok()?;
    let url = format!("http://127.0.0.1:{}/props", super::runtime_ctl::CHAT_PORT);
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    props_from_body(&response.text().await.ok()?)
}

#[cfg(test)]
#[path = "window_check_tests.rs"]
mod window_check_tests;
