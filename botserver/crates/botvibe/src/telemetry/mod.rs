//! Split from `telemetry.rs` per #1443 (AGENTS.md 450-line rule).
//! Telemetry module for Vibe run instrumentation.
//!
//! Records events, aggregates metrics per run and globally, and provides
//! query endpoints for dashboards. Uses in-memory storage with a cap of
//! 50 000 events.

mod core;
mod emit;
mod query;
#[cfg(test)]
mod tests;

use crate::types::{VibeRun, VibeTelemetryEvent, VibeTelemetryEventType, VibeUseCase};
use serde::Deserialize;
use std::collections::HashMap;
use tokio::sync::RwLock;
use uuid::Uuid;

pub(crate) use core::MAX_EVENTS;
pub use emit::ToolCallRecord;
pub use query::{UseCaseMetrics, VibeGlobalMetrics, VibeRunMetricsSummary, VibeTelemetry};

/// True for a telemetry event from an executed command (completed or failed).
/// Model turns, pipeline stage markers and validation/cap skips are separate
/// counters and never inflate tool-call totals.
pub(crate) fn is_counted_tool_event(event: &VibeTelemetryEvent) -> bool {
    if !matches!(
        event.event_type,
        VibeTelemetryEventType::ToolCallCompleted | VibeTelemetryEventType::ToolCallFailed
    ) {
        return false;
    }
    if event.tool_name.as_deref() == Some("llm/chat") {
        return false;
    }
    if event
        .tool_name
        .as_deref()
        .is_some_and(|name| name.starts_with("pipeline/"))
    {
        return false;
    }
    if event
        .metadata
        .get("outcome")
        .is_some_and(|value| value.eq_ignore_ascii_case("skipped"))
    {
        return false;
    }
    !event
        .metadata
        .get("skipped")
        .is_some_and(|value| value == "true" || value == "1")
}

/// True for a model turn usage record (`llm/chat`), kept separate from tools.
pub(crate) fn is_model_call_event(event: &VibeTelemetryEvent) -> bool {
    matches!(
        event.event_type,
        VibeTelemetryEventType::ToolCallCompleted | VibeTelemetryEventType::ToolCallFailed
    ) && event.tool_name.as_deref() == Some("llm/chat")
}
