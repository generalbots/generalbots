//! First-output deadline for turns on the free engine.
//!
//! The free gateway can answer `200 OK` and then send only SSE comment lines
//! (keep-alives) for minutes while the upstream model is stalled. The per-chunk
//! read timeout never fires because the comments keep the socket busy, so the
//! turn used to wait for the whole turn limit. A free-engine attempt whose
//! HTTP response started but produced no content, reasoning or tool-call
//! fragment within the deadline is abandoned with a detail naming the stall
//! and the model, which the free model fallback recognises. Own keys, local
//! models and subscription agents may legitimately think for a long time and
//! are never cut by this deadline.

use std::time::Duration;

/// Measured from the start of the HTTP response (status and headers
/// received), so time spent waiting for the shared LLM call gate or for the
/// gateway to accept the request never counts. Healthy free models deliver
/// their first delta in under 2 s after the headers; a stalled one sends only
/// comments. 30 s leaves room for a busy but healthy model: cutting one marks
/// it bad for half an hour.
pub(super) const FREE_FIRST_OUTPUT_DEADLINE: Duration = Duration::from_secs(30);

/// Marker that starts every stall detail.
pub(super) const STALL_MARKER: &str = "free model stalled";

/// Pure decision: has a free-engine attempt gone too long without output?
/// `since_response` is `None` while the HTTP response has not started.
pub(super) fn first_output_overdue(
    since_response: Option<Duration>,
    got_output: bool,
    is_free: bool,
) -> bool {
    match since_response {
        Some(elapsed) => is_free && !got_output && elapsed >= FREE_FIRST_OUTPUT_DEADLINE,
        None => false,
    }
}

/// Error detail for a stalled free model; names the model id.
pub(super) fn stall_detail(model: &str) -> String {
    let secs = FREE_FIRST_OUTPUT_DEADLINE.as_secs();
    format!("{STALL_MARKER}: no output within {secs}s of the response start from model {model}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_only_for_free_engine_without_output() {
        let late = Some(FREE_FIRST_OUTPUT_DEADLINE + Duration::from_secs(1));
        assert!(first_output_overdue(late, false, true));
        assert!(!first_output_overdue(late, true, true));
        assert!(!first_output_overdue(late, false, false));
    }

    #[test]
    fn not_overdue_before_deadline() {
        let early = Some(FREE_FIRST_OUTPUT_DEADLINE - Duration::from_secs(1));
        assert!(!first_output_overdue(early, false, true));
        assert!(first_output_overdue(Some(FREE_FIRST_OUTPUT_DEADLINE), false, true));
    }

    #[test]
    fn never_overdue_before_the_response_starts() {
        assert!(!first_output_overdue(None, false, true));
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
