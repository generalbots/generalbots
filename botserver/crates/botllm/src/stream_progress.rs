//! Progress of one streaming request, observable by the caller that started
//! it without changing the `LLMProvider` trait.
//!
//! The caller runs `generate_stream` inside [`observe`]. The OpenAI-compatible
//! client then marks when the HTTP response has started (success status and
//! headers received) and when a `data:` line carried a delta: content,
//! reasoning or a tool-call fragment, even one that is only forwarded when
//! the stream ends. Outside an [`observe`] scope every mark does nothing, and
//! what is forwarded to the caller's channel never changes.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::Value;

/// Flags set by the client while the request runs.
#[derive(Debug, Default)]
pub struct StreamProgress {
    response_started: AtomicBool,
    delta_seen: AtomicBool,
}

impl StreamProgress {
    pub fn new() -> Self {
        Self::default()
    }

    /// The HTTP response has started: the request really reached the model.
    pub fn response_started(&self) -> bool {
        self.response_started.load(Ordering::Relaxed)
    }

    /// A `data:` line carried content, reasoning or a tool-call fragment.
    pub fn delta_seen(&self) -> bool {
        self.delta_seen.load(Ordering::Relaxed)
    }
}

tokio::task_local! {
    static PROGRESS: Arc<StreamProgress>;
}

/// Runs `fut` with `progress` as the request's observer.
pub async fn observe<F: Future>(progress: Arc<StreamProgress>, fut: F) -> F::Output {
    PROGRESS.scope(progress, fut).await
}

fn with_progress(mark: impl FnOnce(&StreamProgress)) {
    if let Err(e) = PROGRESS.try_with(|p| mark(p)) {
        log::trace!("stream progress not observed: {e}");
    }
}

/// Called when the HTTP response arrived with a success status.
pub(crate) fn mark_response_started() {
    with_progress(|p| p.response_started.store(true, Ordering::Relaxed));
}

/// Called for every parsed `data:` line.
pub(crate) fn note_data_line(data: &Value) {
    if delta_has_output(data) {
        with_progress(|p| p.delta_seen.store(true, Ordering::Relaxed));
    }
}

/// Pure check: does this SSE `data:` object carry model output?
pub fn delta_has_output(data: &Value) -> bool {
    let delta = &data["choices"][0]["delta"];
    let text = |key: &str| delta[key].as_str().is_some_and(|s| !s.is_empty());
    text("content")
        || text("reasoning")
        || text("reasoning_content")
        || delta["tool_calls"].as_array().is_some_and(|calls| !calls.is_empty())
        || delta["function_call"].is_object()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(delta: Value) -> Value {
        json!({"choices": [{"delta": delta}]})
    }

    #[test]
    fn content_reasoning_and_tool_fragments_count_as_output() {
        assert!(delta_has_output(&line(json!({"content": "Hi"}))));
        assert!(delta_has_output(&line(json!({"reasoning": "think"}))));
        assert!(delta_has_output(&line(json!({"reasoning_content": "think"}))));
        assert!(delta_has_output(&line(json!({"tool_calls": [{"index": 0, "function": {"arguments": "{"}}]}))));
        assert!(delta_has_output(&line(json!({"function_call": {"arguments": "{"}}))));
    }

    #[test]
    fn empty_or_role_only_deltas_do_not_count() {
        assert!(!delta_has_output(&line(json!({"role": "assistant", "content": ""}))));
        assert!(!delta_has_output(&line(json!({"tool_calls": []}))));
        assert!(!delta_has_output(&json!({"choices": []})));
        assert!(!delta_has_output(&json!({"usage": {"total_tokens": 3}})));
    }

    #[test]
    fn marks_outside_a_scope_do_nothing() {
        mark_response_started();
        note_data_line(&line(json!({"content": "x"})));
    }

    #[tokio::test]
    async fn marks_inside_a_scope_are_seen_by_the_observer() {
        let progress = Arc::new(StreamProgress::new());
        observe(progress.clone(), async {
            note_data_line(&line(json!({"role": "assistant"})));
            assert!(!progress.delta_seen());
            mark_response_started();
            note_data_line(&line(json!({"content": "x"})));
        })
        .await;
        assert!(progress.response_started());
        assert!(progress.delta_seen());
    }
}
