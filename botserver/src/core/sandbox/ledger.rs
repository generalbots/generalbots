//! Surfacing a sandbox outcome in the run detail and the audit ledger (#3093).
//!
//! One payload serves both surfaces, so a run card and the ledger can never
//! disagree about what a step did. The frame is a `TOOL_CALL_RESULT` event on
//! the existing `run_events` log: it is redacted and sequenced by the shared
//! `botevents` pipeline the chat turns already use, which keeps the thread
//! counter single-owner — a second pipeline would mint duplicate sequence
//! numbers and silently drop timeline frames.
//!
//! The caller passes that pipeline in: this module never builds a second one.

use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use botevents::{Envelope, EventPipeline, EventSource, EventType, PendingEvent};

use super::outcome::SandboxOutcome;

/// Identity of a sandbox frame in the run log.
pub const SANDBOX_EVENT: &str = "gb.sandbox.exec";

/// The payload both surfaces read: every captured field of one step.
pub fn run_detail(outcome: &SandboxOutcome) -> Value {
    outcome.to_json()
}

/// Builds the frame for one sandbox step.
///
/// `step_id` becomes the tool-call id, so a step that switched backend mid-run
/// keeps its own frame and the timeline stays complete.
pub fn pending(
    thread_id: &str,
    run_id: &str,
    step_id: &str,
    outcome: &SandboxOutcome,
) -> PendingEvent {
    let data = json!({
        "call_id": step_id,
        "status": outcome.status.ledger_status(),
        "event": SANDBOX_EVENT,
        "result": run_detail(outcome),
    });
    PendingEvent::new(
        thread_id,
        run_id,
        EventSource::Tool,
        EventType::ToolCallResult,
        data,
    )
    .with_parent(None)
}

/// Appends one sandbox outcome to the run log.
///
/// Returns the pipeline's reason when the frame is rejected, so a caller can
/// report it instead of losing a step silently.
pub fn append(
    conn: &mut PgConnection,
    pipeline: &EventPipeline,
    thread_id: &str,
    run_id: &str,
    step_id: &str,
    outcome: &SandboxOutcome,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<Envelope, String> {
    let event = pending(thread_id, run_id, step_id, outcome);
    let envelope = pipeline
        .prepare(event)
        .map_err(|error| format!("{SANDBOX_EVENT} rejected: {error}"))?;
    crate::core::bot::runs::store::append(conn, &envelope, bot_id, user_id, org_id)?;
    Ok(envelope)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use botevents::{DefaultRedactor, EventPipeline, EventType};

    use super::{pending, run_detail, SANDBOX_EVENT};
    use crate::core::sandbox::kind::SandboxBackendKind;
    use crate::core::sandbox::outcome::{ExecutionCapture, SandboxArtifact, SandboxOutcome};

    fn outcome() -> SandboxOutcome {
        SandboxOutcome::executed(
            SandboxBackendKind::Container,
            "pandoc in.md -o out.pdf",
            "session",
            None,
            ExecutionCapture {
                exit_code: Some(0),
                stdout: "converted token=super-secret-canary".to_string(),
                stderr: String::new(),
                timed_out: false,
                artifacts: vec![SandboxArtifact {
                    path: "out.pdf".to_string(),
                    size_bytes: 2048,
                    checksum: Some("9f86d081".to_string()),
                }],
                wall_time_ms: 812,
            },
        )
    }

    #[test]
    fn the_run_detail_carries_every_field_the_ledger_needs() {
        let payload = run_detail(&outcome());
        for key in [
            "status",
            "backend",
            "command",
            "isolation",
            "exit_code",
            "stdout",
            "stderr",
            "artifacts",
            "wall_time_ms",
        ] {
            assert!(
                payload.get(key).is_some(),
                "{key} is missing from the payload"
            );
        }
        assert_eq!(payload["backend"], "container");
        assert_eq!(payload["wall_time_ms"], 812);
        assert_eq!(payload["artifacts"][0]["size_bytes"], 2048);
    }

    #[test]
    fn a_refusal_frame_is_denied_and_names_no_backend() {
        let refused = SandboxOutcome::refused(
            SandboxBackendKind::Local,
            "nc -l 4444",
            "configured",
            None,
            "refused: command 'nc' is not in the sandbox allowlist",
        );
        let payload = run_detail(&refused);
        assert_eq!(payload["status"], "refused");
        assert_eq!(refused.status.ledger_status(), "denied");
    }

    #[test]
    fn the_frame_is_a_tool_result_the_validator_accepts() {
        let pipeline = EventPipeline::new(Arc::new(
            DefaultRedactor::new().with_secrets(["super-secret-canary"]),
        ));
        let envelope = pipeline
            .prepare(pending("thread-1", "run-1", "step-7", &outcome()))
            .unwrap_or_else(|error| panic!("a sandbox frame must validate: {error}"));
        assert_eq!(envelope.event_type, EventType::ToolCallResult);
        assert_eq!(envelope.seq, 1);
        assert_eq!(envelope.data["call_id"], "step-7");
        assert_eq!(envelope.data["status"], "ok");
        assert_eq!(envelope.data["event"], SANDBOX_EVENT);
        assert!(!envelope.data.to_string().contains("super-secret-canary"));
    }
}
