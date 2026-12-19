use super::common::{require_text, suite};
use super::handoff::{
    HandoffHarness, QueueRow, Session, TransferEventInput, TransferSuccess,
};
use serde_json::json;

fn boot() -> HandoffHarness {
    let mut harness = HandoffHarness::new(Session::new("operator", "s-1", "org", "first"));
    harness.state_queue = vec![QueueRow::new("a", "Ana"), QueueRow::new("b", "Ben")];
    harness.set_reason_options(&["skill", "workload", "vip"]);
    harness.reason_label = "Workload balancing".to_string();
    harness.agent_label = "Agent one".to_string();
    harness
}

fn thread_text(harness: &HandoffHarness) -> String {
    harness
        .thread_events
        .iter()
        .map(|event| event.text.clone())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn handoff_transfer_drafts_stay_per_conversation() {
    let source = suite("handoff/modules/06_ownership_transfer.js");
    for needle in [
        "const transferDrafts = new Map();",
        "const transferPending = new Map();",
        "function workspaceIdentity()",
        "function syncTransferWorkspace()",
        "function captureTransfer(id)",
        "if (activeTransfer) captureTransfer(activeTransfer.id);",
        "if (transferDrafts.get(id) === sent) transferDrafts.delete(id);",
    ] {
        require_text(&source, needle, "transfer drafts contract");
    }

    let mut harness = boot();
    harness.open_transfer("a");
    harness.set_agent_value("agent-1");
    harness.set_reason_value("workload");
    harness.set_notes("Case A notes");
    harness.close_transfer_modal(true);
    harness.open_transfer("b");
    assert_eq!(harness.notes_value, "", "B must not show A's internal note");
    assert_eq!(
        harness.reason_value, "skill",
        "B starts on the pristine reason default"
    );
    assert_eq!(
        harness.agent_value, "",
        "B starts with no recipient selected"
    );

    harness.set_agent_value("agent-2");
    harness.set_reason_value("vip");
    harness.set_notes("Case B notes");
    harness.open_transfer("a");
    assert_eq!(harness.notes_value, "Case A notes");
    assert_eq!(harness.reason_value, "workload");
    assert_eq!(harness.agent_value, "agent-1");

    let mut current = QueueRow::new("a", "Ana");
    current.channel = "chat".to_string();
    harness.state_current = Some(current);
    let first = harness.confirm_transfer();
    assert_eq!(first, Some(0));
    assert_eq!(harness.requests.len(), 1);
    assert_eq!(
        harness.requests[0].body,
        json!({
            "agent_id": "agent-1",
            "reason": "workload",
            "notes": "Case A notes"
        })
    );
    let mut accepted_queue = QueueRow::new("a", "Ana");
    accepted_queue.agent_id = "agent-1".to_string();
    harness.complete_success(
        0,
        TransferSuccess {
            queue: Some(accepted_queue),
            event: Some(TransferEventInput {
                id: "event-a".to_string(),
                kind: "transferred".to_string(),
                created_at: "2026-12-15T18:00:00Z".to_string(),
                payload_agent_name: "Agent one".to_string(),
                payload_reason: "workload".to_string(),
            }),
        },
    );
    assert_eq!(
        harness.modal_display, "none",
        "accepted transfer closes its dialog"
    );
    assert!(
        !harness.thread_events.is_empty(),
        "the accepted transfer reaches the transcript"
    );
    assert!(
        !thread_text(&harness).contains("Case A notes"),
        "the internal note stays out of the transcript"
    );

    harness.open_transfer("a");
    assert_eq!(harness.notes_value, "");
    assert_eq!(harness.reason_value, "skill");
    harness.open_transfer("b");
    assert_eq!(harness.notes_value, "Case B notes");
    assert_eq!(harness.reason_value, "vip");

    harness.set_agent_value("agent-3");
    let retry = harness.confirm_transfer();
    assert_eq!(retry, Some(1));
    assert_eq!(
        harness.requests[1].body.get("notes"),
        Some(&json!("Case B notes"))
    );
    harness.fail_transfer(1, Some(409), "recipient lost");
    harness.close_transfer_modal(true);
    harness.open_transfer("b");
    assert_eq!(harness.notes_value, "Case B notes");
    assert_eq!(harness.reason_value, "vip");
    harness.open_transfer("a");
    assert_eq!(
        harness.notes_value, "",
        "A's accepted draft is gone for good"
    );

    harness.session.bot_id = "second".to_string();
    harness.open_transfer("b");
    assert_eq!(harness.notes_value, "");
    assert_eq!(harness.reason_value, "skill");
    assert_eq!(harness.agent_value, "");
    harness.open_transfer("a");
    assert_eq!(harness.notes_value, "");
    assert_eq!(harness.requests.len(), 2);
}
