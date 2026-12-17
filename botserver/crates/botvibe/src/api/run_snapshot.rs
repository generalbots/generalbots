//! Consistent run snapshot reconciliation for the Run Logger (#4342).
//!
//! The live `VibeRun` snapshot is authoritative for executed commands; the
//! telemetry stream is ordered oldest-first here so duplicate or late frames
//! can never double count or regress the snapshot. Model turns, pipeline
//! stage markers and pre-execution skips are reported in separate counters.

use super::*;
use crate::telemetry::{is_counted_tool_event, is_model_call_event};
use crate::types::{VibeTelemetryEvent, VibeTelemetryEventType};

/// Returns telemetry in deterministic chronological order with duplicate
/// event ids removed. Telemetry storage is newest-first, so reversing first
/// keeps push order for events sharing the same timestamp.
pub(crate) fn chronological_events(events: &[VibeTelemetryEvent]) -> Vec<&VibeTelemetryEvent> {
    let mut seen = std::collections::HashSet::new();
    let mut ordered: Vec<&VibeTelemetryEvent> = events
        .iter()
        .rev()
        .filter(|event| seen.insert(event.event_id))
        .collect();
    ordered.sort_by_key(|event| event.timestamp);
    ordered
}

fn is_logger_pipeline_event(event: &VibeTelemetryEvent) -> bool {
    event.metadata.contains_key("pipeline_stage_id")
        || event.metadata.contains_key("pipeline_stage_status")
        || event
            .tool_name
            .as_deref()
            .is_some_and(|name| name.starts_with("pipeline/"))
}

fn is_skipped_tool_event(event: &VibeTelemetryEvent) -> bool {
    if is_model_call_event(event) || is_logger_pipeline_event(event) {
        return false;
    }
    if event.tool_name.as_deref() == Some("llm/chat") {
        return false;
    }
    event.event_type == VibeTelemetryEventType::ToolCallSkipped
        || event
            .metadata
            .get("outcome")
            .is_some_and(|value| value.eq_ignore_ascii_case("skipped"))
        || event
            .metadata
            .get("skipped")
            .is_some_and(|value| value == "true" || value == "1")
}

fn retry_count_for_event(event: &VibeTelemetryEvent) -> u32 {
    let metadata = &event.metadata;
    if let Some(retries) = metadata
        .get("retries")
        .and_then(|value| value.parse::<u32>().ok())
    {
        return retries;
    }
    if let Some(retries) = metadata
        .get("retry_count")
        .and_then(|value| value.parse::<u32>().ok())
    {
        return retries;
    }
    if let Some(attempts) = metadata
        .get("attempts")
        .and_then(|value| value.parse::<u32>().ok())
    {
        return attempts.saturating_sub(1);
    }
    if metadata
        .get("retried")
        .is_some_and(|value| value == "true" || value == "1")
    {
        return 1;
    }
    0
}

fn unique_events<'a>(
    ordered: &[&'a VibeTelemetryEvent],
    keep: impl Fn(&VibeTelemetryEvent) -> bool,
) -> Vec<&'a VibeTelemetryEvent> {
    let mut events: Vec<&'a VibeTelemetryEvent> = Vec::new();
    for event in ordered.iter().copied().filter(|event| keep(event)) {
        if let Some(call_id) = event
            .metadata
            .get("call_id")
            .filter(|value| !value.trim().is_empty())
        {
            if let Some(index) = events.iter().position(|existing| {
                existing.metadata.get("call_id") == Some(call_id)
            }) {
                events[index] = event;
                continue;
            }
        }
        events.push(event);
    }
    events
}

/// Reconciles the run response with the ordered telemetry stream. Executed
/// commands include completed and failed dispatches; model calls, pipeline
/// stages and validation/cap skips never inflate `tool_call_count`.
pub(crate) fn apply_event_summary(response: &mut GetRunResponse, events: &[VibeTelemetryEvent]) {
    let ordered = chronological_events(events);

    let executed = unique_events(&ordered, |event| {
        is_counted_tool_event(event) && !is_logger_pipeline_event(event)
    });
    let model_events = unique_events(&ordered, |event| is_model_call_event(event));
    let skipped_events = unique_events(&ordered, |event| is_skipped_tool_event(event));

    response.model_call_count = model_events.len();
    response.token_usage = model_events
        .iter()
        .filter_map(|event| event.tokens_used.map(u64::from))
        .sum();
    response.skipped_tool_call_count = response
        .skipped_tool_call_count
        .max(skipped_events.len());
    let retried_events = executed
        .iter()
        .filter(|event| retry_count_for_event(event) > 0)
        .count();
    response.retried_tool_call_count = response.retried_tool_call_count.max(retried_events);

    if !executed.is_empty() {
        let failed = executed
            .iter()
            .filter(|event| {
                event.event_type == VibeTelemetryEventType::ToolCallFailed || !event.success
            })
            .count();
        let run_count = response.tool_call_count;
        response.failed_tool_call_count = response.failed_tool_call_count.max(failed);
        if executed.len() >= run_count {
            response.tool_call_count = executed.len();
            if let Some(last) = executed.last() {
                if let Some(name) = last.tool_name.clone() {
                    response.last_tool_name = Some(name);
                }
                let last_success = last.event_type == VibeTelemetryEventType::ToolCallCompleted
                    && last.success;
                response.last_tool_success = Some(last_success);
                let last_tool_label = last.tool_name.clone().unwrap_or_else(|| "tool".to_string());
                if last_success {
                    response.last_tool_error = None;
                    if let Some(summary) = last.metadata.get("result_summary") {
                        response.last_result_summary = Some(summary.clone());
                        response.last_useful_check = Some(format!(
                            "{last_tool_label}: {}",
                            truncate_chars(summary, 160)
                        ));
                    }
                } else {
                    response.last_tool_error = last
                        .error
                        .clone()
                        .or_else(|| response.last_tool_error.clone())
                        .or_else(|| {
                            last.tool_name.as_ref().map(|name| {
                                format!("tool '{name}' reported failure without a diagnostic")
                            })
                        });
                    let error_text = response
                        .last_tool_error
                        .clone()
                        .unwrap_or_else(|| "reported failure".to_string());
                    response.last_useful_check = Some(format!(
                        "{last_tool_label}: {}",
                        truncate_chars(&error_text, 160)
                    ));
                    response.last_result_summary = None;
                }
            }
        } else {
            response.failed_tool_call_count = response.failed_tool_call_count.max(failed);
        }
    }

    // Keep the final lifecycle state/error in sync when telemetry is newer
    // than a lagging run snapshot (for example a failed review after useful
    // writes). A live terminal snapshot always wins over a stale event.
    let mut lifecycle_state: Option<&'static str> = None;
    let mut lifecycle_error: Option<String> = None;
    let mut lifecycle_at: Option<chrono::DateTime<chrono::Utc>> = None;
    for event in &ordered {
        match event.event_type {
            VibeTelemetryEventType::RunFailed => {
                lifecycle_state = Some("failed");
                lifecycle_error = event.error.clone();
                lifecycle_at = Some(event.timestamp);
            }
            VibeTelemetryEventType::RunCompleted => {
                lifecycle_state = Some("completed");
                lifecycle_error = None;
                lifecycle_at = Some(event.timestamp);
            }
            _ => {}
        }
    }
    if let Some(state) = lifecycle_state {
        let current_terminal = matches!(
            response.state.as_str(),
            "completed" | "failed" | "cancelled"
        );
        if !current_terminal {
            response.state = state.to_string();
            if response.completed_at.is_none() {
                response.completed_at = lifecycle_at.map(|at| at.to_rfc3339());
            }
            if state == "completed" {
                response.error = None;
            } else if response.error.is_none() {
                response.error = lifecycle_error;
            }
        } else if response.state == "failed" && response.error.is_none() {
            response.error = lifecycle_error;
        }
    }

    // Identify a tool that started but has not produced a result yet. Pair by
    // call_id when available; otherwise fall back to the tool name.
    let mut active_calls: Vec<(String, String)> = Vec::new();
    for event in &ordered {
        let Some(name) = event.tool_name.as_ref() else {
            continue;
        };
        if name == "llm/chat" || is_logger_pipeline_event(event) {
            continue;
        }
        let key = event
            .metadata
            .get("call_id")
            .cloned()
            .unwrap_or_else(|| name.clone());
        match event.event_type {
            VibeTelemetryEventType::ToolCallStarted => {
                active_calls.retain(|(existing, _)| existing != &key);
                active_calls.push((key, name.clone()));
            }
            VibeTelemetryEventType::ToolCallCompleted
            | VibeTelemetryEventType::ToolCallFailed
            | VibeTelemetryEventType::ToolCallSkipped => {
                active_calls.retain(|(existing, _)| existing != &key);
            }
            _ => {}
        }
    }
    let terminal = matches!(
        response.state.as_str(),
        "completed" | "failed" | "cancelled"
    );
    if terminal {
        response.current_operation = None;
        response.waiting_condition = None;
    } else if let Some((_, name)) = active_calls.last() {
        response.current_operation = Some(name.clone());
        response.waiting_condition = None;
    } else if response.current_operation.is_none()
        && response.waiting_condition.is_none()
        && response.state == "running"
        && (!executed.is_empty() || !model_events.is_empty() || !skipped_events.is_empty())
    {
        response.waiting_condition = Some("Waiting for model response".to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{VibeRunConfig, VibeToolCall, VibeToolResult, VibeUseCase};
    use std::collections::HashMap;

    fn event(
        run_id: Uuid,
        event_type: VibeTelemetryEventType,
        tool_name: &str,
        success: bool,
        timestamp: chrono::DateTime<chrono::Utc>,
        metadata: HashMap<String, String>,
    ) -> VibeTelemetryEvent {
        VibeTelemetryEvent {
            event_id: Uuid::new_v4(),
            run_id,
            event_type,
            tool_name: Some(tool_name.to_string()),
            use_case: VibeUseCase::SoftwareDevelopment,
            latency_ms: 1,
            tokens_used: None,
            estimated_cost: 0.0,
            success,
            error: None,
            timestamp,
            metadata,
        }
    }

    fn response_for(run: &VibeRun) -> GetRunResponse {
        run_to_response(run)
    }

    #[test]
    fn event_summary_counts_executed_commands_and_ignores_model_skips_and_duplicates() {
        let mut run = VibeRun::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            "create index.html".to_string(),
            VibeRunConfig::default(),
        );
        run.transition(VibeRunState::Running);
        let mut response = response_for(&run);
        let base = chrono::Utc::now();
        let mut skip_meta = HashMap::new();
        skip_meta.insert("outcome".to_string(), "skipped".to_string());
        skip_meta.insert("skipped".to_string(), "true".to_string());
        let first = event(
            run.run_id,
            VibeTelemetryEventType::ToolCallCompleted,
            "file/list",
            true,
            base + chrono::Duration::milliseconds(1),
            HashMap::new(),
        );
        let duplicate = first.clone();
        let second = event(
            run.run_id,
            VibeTelemetryEventType::ToolCallCompleted,
            "file/write",
            true,
            base + chrono::Duration::milliseconds(2),
            HashMap::new(),
        );
        let failed = event(
            run.run_id,
            VibeTelemetryEventType::ToolCallFailed,
            "file/read",
            false,
            base + chrono::Duration::milliseconds(3),
            HashMap::new(),
        );
        let model = event(
            run.run_id,
            VibeTelemetryEventType::ToolCallCompleted,
            "llm/chat",
            true,
            base + chrono::Duration::milliseconds(4),
            HashMap::new(),
        );
        let skipped = event(
            run.run_id,
            VibeTelemetryEventType::ToolCallFailed,
            "file/delete",
            false,
            base + chrono::Duration::milliseconds(5),
            skip_meta,
        );
        // Telemetry storage returns newest first.
        apply_event_summary(
            &mut response,
            &[skipped, model, failed, duplicate, second, first],
        );
        assert_eq!(response.tool_call_count, 3);
        assert_eq!(response.failed_tool_call_count, 1);
        assert_eq!(response.last_tool_name.as_deref(), Some("file/read"));
        assert_eq!(response.model_call_count, 1);
        assert_eq!(response.waiting_condition.as_deref(), Some("Waiting for model response"));
    }

    #[test]
    fn run_snapshot_excludes_validation_skips_and_keeps_last_result() {
        let mut run = VibeRun::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            "create index.html".to_string(),
            VibeRunConfig::default(),
        );
        run.transition(VibeRunState::Running);
        let mut skipped = VibeToolCall::new(
            run.run_id,
            "file/write".to_string(),
            serde_json::json!({}),
            false,
        );
        skipped.skipped = true;
        skipped.attempts = 0;
        skipped.result = Some(VibeToolResult {
            success: false,
            data: serde_json::Value::Null,
            error: Some("invalid arguments".to_string()),
            latency_ms: 0,
        });
        run.record_tool_call(skipped);
        let mut written = VibeToolCall::new(
            run.run_id,
            "file/write".to_string(),
            serde_json::json!({}),
            false,
        );
        written.result = Some(VibeToolResult {
            success: true,
            data: serde_json::json!({"path": "index.html"}),
            error: None,
            latency_ms: 4,
        });
        run.record_tool_call(written);
        let response = response_for(&run);
        assert_eq!(response.tool_call_count, 1);
        assert_eq!(response.skipped_tool_call_count, 1);
        assert_eq!(response.last_tool_name.as_deref(), Some("file/write"));
        assert_eq!(response.last_tool_success, Some(true));
        assert!(response.updated_at >= response.created_at);
    }
}
