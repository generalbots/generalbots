//! Bounded background runner for a goal run (#3223).
//!
//! Every tick delegates to [`advance::run_slot`], the same engine
//! `POST /runs/:id/tick` uses. The loop is bounded by its checkpoint budget and
//! exits when the run stops, completes or is paused (the engine refuses a
//! non-running run). A failed attempt below `max_failures` keeps the run
//! `running`: the loop waits for the next scheduled slot and retries there, so
//! the schedule is the backoff and the failure budget bounds the retries
//! (#3226). Only a demo run ever asks the model for a step.

use std::sync::Arc;
use std::time::Duration;

use botanalytics::goals::{Cadence, SlotReport, REASON_DUPLICATE_SLOT, REASON_NOT_DUE};
use botcore::shared::state::AppState;
use chrono::Utc;

use super::advance::{agent_context, run_slot, set_agent_step};

/// A model that takes longer than this to pick a demo step does not pick one.
const STEP_TIMEOUT_SECS: u64 = 30;

pub(super) fn spawn_goal_runner(
    state: &Arc<AppState>,
    run_id: String,
    cadence: Cadence,
    agent_instruction: Option<String>,
    budget: u32,
) {
    let state = state.clone();
    #[cfg(feature = "llm")]
    let agent_provider = state.llm_provider.clone();
    #[cfg(not(feature = "llm"))]
    let agent_provider: Option<Arc<dyn botlib::traits::LLMProvider>> = None;
    tokio::spawn(async move {
        for _ in 0..budget {
            // #3225: the delay comes from the stored schedule — an interval, or
            // the distance to the next cron occurrence in its own time zone.
            tokio::time::sleep(Duration::from_secs(cadence.delay_seconds(Utc::now()))).await;
            if let (Some(instruction), Some(provider)) =
                (agent_instruction.as_deref(), agent_provider.as_ref())
            {
                apply_agent_step(&state, &run_id, instruction, provider).await;
            }
            match run_slot(&state, &run_id).await {
                Ok(SlotReport::Skipped { reason, .. })
                    if reason == REASON_DUPLICATE_SLOT || reason == REASON_NOT_DUE =>
                {
                    log::debug!("goal run {run_id}: nothing due yet ({reason})");
                    continue;
                }
                Ok(SlotReport::Skipped { status, reason }) => {
                    log::info!("goal run {run_id} stopped ticking: {status} ({reason})");
                    break;
                }
                Ok(SlotReport::Recorded(outcome)) => {
                    if outcome.status == "completed" || outcome.status == "paused" {
                        break;
                    }
                }
                Ok(SlotReport::Failed(outcome)) => {
                    log::warn!(
                        "goal run {run_id} attempt failed: {} (consecutive failures: {}, status: {})",
                        outcome.reason.as_deref().unwrap_or("unknown"),
                        outcome.failure_count.unwrap_or(0),
                        outcome.status,
                    );
                    if outcome.status == "paused" {
                        break;
                    }
                    // Below the budget: retry at the next scheduled slot.
                }
                Err(error) => {
                    log::warn!("goal run {run_id} tick failed: {error}");
                    break;
                }
            }
        }
    });
}

/// Demo-only (#1706): the model chooses this checkpoint's increment. The
/// `agent_context` query returns a row only for `mode = 'demo'`, and any
/// failure keeps the stored step.
async fn apply_agent_step(
    state: &Arc<AppState>,
    run_id: &str,
    instruction: &str,
    provider: &Arc<dyn botlib::traits::LLMProvider>,
) {
    let pool = state.conn.clone();
    let id = run_id.to_string();
    let context = tokio::task::spawn_blocking(move || agent_context(&pool, &id))
        .await
        .ok()
        .flatten();
    let Some((current, target)) = context else {
        return;
    };
    let chosen = tokio::time::timeout(
        Duration::from_secs(STEP_TIMEOUT_SECS),
        crate::core::bot::runs::goal_agent::choose_step(provider, instruction, current, target),
    )
    .await
    .ok()
    .flatten();
    let Some(step) = chosen else {
        return;
    };
    let pool = state.conn.clone();
    let id = run_id.to_string();
    match tokio::task::spawn_blocking(move || set_agent_step(&pool, &id, step)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log::warn!("goal run agent step update failed: {error}"),
        Err(error) => log::warn!("goal run agent step task failed: {error}"),
    }
}
