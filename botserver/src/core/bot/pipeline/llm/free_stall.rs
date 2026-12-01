//! First-output deadline for turns on the free engine.
//!
//! The free gateway can answer `200 OK` and then send only SSE comment lines
//! (keep-alives) for minutes while the upstream model is stalled. The per-chunk
//! read timeout never fires because the comments keep the socket busy, so the
//! turn used to wait for the whole turn limit. A free-engine attempt that has
//! produced no content, reasoning or tool call within the deadline is
//! abandoned with a detail naming the stall and the model, which the free
//! model fallback recognises. Own keys, local models and subscription agents
//! may legitimately think for a long time and are never cut by this deadline.

use std::time::Duration;

/// Measured from the start of the attempt (the LLM request). Healthy free
/// models deliver their first chunk in under 2 s; a stalled one takes 11-20 s
/// for the HTTP 200 alone and then sends nothing.
pub(super) const FREE_FIRST_OUTPUT_DEADLINE: Duration = Duration::from_secs(45);

/// Marker that starts every stall detail.
pub(super) const STALL_MARKER: &str = "free model stalled";

/// Pure decision: has a free-engine attempt gone too long without output?
pub(super) fn first_output_overdue(elapsed: Duration, got_output: bool, is_free: bool) -> bool {
    is_free && !got_output && elapsed >= FREE_FIRST_OUTPUT_DEADLINE
}

/// Error detail for a stalled free model; names the model id.
pub(super) fn stall_detail(model: &str) -> String {
    let secs = FREE_FIRST_OUTPUT_DEADLINE.as_secs();
    format!("{STALL_MARKER}: no output within {secs}s from model {model}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_only_for_free_engine_without_output() {
        let late = FREE_FIRST_OUTPUT_DEADLINE + Duration::from_secs(1);
        assert!(first_output_overdue(late, false, true));
        assert!(!first_output_overdue(late, true, true));
        assert!(!first_output_overdue(late, false, false));
    }

    #[test]
    fn not_overdue_before_deadline() {
        let early = FREE_FIRST_OUTPUT_DEADLINE - Duration::from_secs(1);
        assert!(!first_output_overdue(early, false, true));
        assert!(first_output_overdue(FREE_FIRST_OUTPUT_DEADLINE, false, true));
    }

    #[test]
    fn stall_detail_names_marker_and_model() {
        let detail = stall_detail("vendor/model-x:free");
        assert!(detail.starts_with(STALL_MARKER));
        assert!(detail.contains("vendor/model-x:free"));
        assert!(!detail.contains("404"));
        assert!(!detail.to_lowercase().contains("not found"));
    }
}
