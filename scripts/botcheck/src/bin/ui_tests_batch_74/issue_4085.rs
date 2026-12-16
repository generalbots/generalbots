use super::common::{require_match, require_text, read, suite, LOCALES};
use super::handoff::{
    time_label, AgentRow, HandoffHarness, QueueRow, Session, TransferEventInput, TransferSuccess,
};

const EVENT_TIME: &str = "2026-05-01T10:00:00Z";

type Choice = (&'static str, &'static str);

const AGENT_A: Choice = ("agent-a", "Agent A");
const AGENT_B: Choice = ("agent-b", "Agent B");
const WORKLOAD: Choice = ("workload", "Workload balancing");
const ESCALATION: Choice = ("escalation", "Customer escalation");

fn boot() -> HandoffHarness {
    let mut harness = HandoffHarness::new(Session::new(
        "user-1",
        "session-1",
        "org-1",
        "bot-1",
    ));
    harness.set_reason_options(&["skill", "workload", "escalation"]);
    let mut first = QueueRow::new("A", "Ana");
    first.channel = "webchat".to_string();
    first.status = "pending".to_string();
    first.wait_seconds = 10;
    let mut second = QueueRow::new("B", "Ben");
    second.channel = "chat".to_string();
    second.status = "pending".to_string();
    second.wait_seconds = 20;
    harness.state_queue = vec![first, second];
    harness.state_agents = vec![
        AgentRow {
            id: "agent-a".to_string(),
            name: "Agent A".to_string(),
            status: "online".to_string(),
        },
        AgentRow {
            id: "agent-b".to_string(),
            name: "Agent B".to_string(),
            status: "busy".to_string(),
        },
    ];
    harness
}

fn open_transfer_for(
    harness: &mut HandoffHarness,
    id: &str,
    agent: Choice,
    reason: Choice,
    notes: &str,
) {
    harness.open_transfer(id);
    harness.choose_agent(agent.0, agent.1);
    harness.choose_reason(reason.0, reason.1);
    harness.set_notes(notes);
}

fn success_for(id: &str, agent_name: &str) -> TransferSuccess {
    let mut queue = QueueRow::new(id, "");
    queue.status = "assigned".to_string();
    queue.agent_name = agent_name.to_string();
    queue.channel = if id == "A" {
        "webchat".to_string()
    } else {
        "chat".to_string()
    };
    TransferSuccess {
        queue: Some(queue),
        event: Some(TransferEventInput {
            id: format!("event-{id}"),
            kind: "transferred".to_string(),
            created_at: EVENT_TIME.to_string(),
            payload_agent_name: agent_name.to_string(),
            payload_reason: "workload".to_string(),
        }),
    }
}

#[test]
fn handoff_late_transfer_result_belongs_to_submitter() {
    let transfer = suite("handoff/modules/06_ownership_transfer.js");
    for needle in [
        "app.confirmTransfer = async function",
        "const transferEvents = new Map();",
        "function appendTimeline(transfer)",
        "function appendLastTransfer(item)",
        "handoff-transferred-context",
        "transferPending.get(id) === dialog",
    ] {
        require_text(&transfer, needle, "late transfer result contract");
    }
    let core = suite("handoff/modules/01_core.js");
    require_text(&core, "state: {", "handoff core boots app state");

    let mut late_success = boot();
    open_transfer_for(
        &mut late_success,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    let first_request = late_success.confirm_transfer();
    assert_eq!(first_request, Some(0), "A submitted once");
    assert_eq!(late_success.requests.len(), 1, "A submitted once");
    late_success.close_transfer_modal(true);
    open_transfer_for(
        &mut late_success,
        "B",
        AGENT_B,
        ESCALATION,
        "Case B note",
    );
    let b_focus = late_success.active_element.clone();
    late_success.open_conversation("B");
    late_success.complete_success(0, success_for("A", "Agent A"));
    assert_eq!(
        late_success.modal_display, "flex",
        "B's dialog stays open"
    );
    assert_eq!(
        late_success.current_transfer_id.as_deref(),
        Some("B"),
        "B remains the active transfer"
    );
    assert_eq!(
        late_success.agent_value, "agent-b",
        "B's recipient is unchanged"
    );
    assert_eq!(
        late_success.notes_value, "Case B note",
        "B's internal note is unchanged"
    );
    assert_eq!(
        late_success.status_text, "",
        "B shows no A status message"
    );
    assert_eq!(
        late_success.state_data, "proposed",
        "B's preview is not marked accepted"
    );
    assert!(
        !late_success.confirm_disabled,
        "B can still submit"
    );
    assert_eq!(
        late_success.active_element, b_focus,
        "A does not steal B's focus"
    );
    assert_eq!(
        late_success.thread_events.len(),
        0,
        "A's event never paints B's transcript"
    );

    let mut late_conflict = boot();
    open_transfer_for(
        &mut late_conflict,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    let conflict_request = late_conflict.confirm_transfer();
    assert_eq!(conflict_request, Some(0));
    late_conflict.close_transfer_modal(true);
    open_transfer_for(
        &mut late_conflict,
        "B",
        AGENT_B,
        ESCALATION,
        "Case B note",
    );
    let conflict_focus = late_conflict.active_element.clone();
    let before = late_conflict.load_queue_calls;
    late_conflict.fail_transfer(0, Some(409), "Conflict");
    assert_eq!(
        late_conflict.modal_display, "flex",
        "B's dialog stays open after 409"
    );
    assert_eq!(
        late_conflict.current_transfer_id.as_deref(),
        Some("B"),
        "B remains active after 409"
    );
    assert_eq!(
        late_conflict.notes_value, "Case B note",
        "B's note survives A's 409"
    );
    assert_eq!(
        late_conflict.status_text, "",
        "B never shows A's target-lost message"
    );
    assert!(
        !late_conflict.confirm_disabled,
        "B can submit after A's 409"
    );
    assert_eq!(
        late_conflict.active_element, conflict_focus,
        "A's 409 does not focus B's status"
    );
    assert!(
        late_conflict.load_queue_calls > before,
        "A's owner is refreshed after 409"
    );
    let retry = late_conflict.confirm_transfer();
    assert_eq!(retry, Some(1));
    assert_eq!(
        late_conflict.requests.len(),
        2,
        "B still submits after A's failure"
    );
    late_conflict.complete_success(1, success_for("B", "Agent B"));

    let mut network = boot();
    open_transfer_for(
        &mut network,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    let network_request = network.confirm_transfer();
    assert_eq!(network_request, Some(0));
    network.close_transfer_modal(true);
    open_transfer_for(
        &mut network,
        "B",
        AGENT_B,
        ESCALATION,
        "Case B note",
    );
    let network_focus = network.active_element.clone();
    network.fail_transfer(0, None, "network down");
    assert_eq!(
        network.modal_display, "flex",
        "B's dialog stays open"
    );
    assert_eq!(
        network.notes_value, "Case B note",
        "B's note is unchanged"
    );
    assert_eq!(
        network.status_text, "",
        "B shows no A failure text"
    );
    assert!(
        !network.confirm_disabled,
        "B remains submittable"
    );
    assert_eq!(
        network.active_element, network_focus,
        "focus stays on B"
    );
    let network_retry = network.confirm_transfer();
    assert_eq!(network_retry, Some(1));
    assert_eq!(
        network.requests.len(),
        2,
        "B submits after A's network failure"
    );
    network.complete_success(1, success_for("B", "Agent B"));

    let mut reopened = boot();
    open_transfer_for(
        &mut reopened,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    let pending_request = reopened.confirm_transfer();
    assert_eq!(pending_request, Some(0));
    reopened.close_transfer_modal(true);
    open_transfer_for(
        &mut reopened,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    assert!(
        reopened.confirm_disabled,
        "A reopens busy while its request is pending"
    );
    let duplicate = reopened.confirm_transfer();
    assert_eq!(
        duplicate, None,
        "no duplicate submission for the same conversation"
    );
    assert_eq!(
        reopened.requests.len(),
        1,
        "no duplicate submission for the same conversation"
    );
    reopened.complete_success(0, success_for("A", "Agent A"));
    assert_eq!(
        reopened.modal_display, "flex",
        "the late result leaves the reopened dialog open"
    );
    assert_eq!(
        reopened.current_transfer_id.as_deref(),
        Some("A"),
        "A is still the active transfer"
    );
    assert!(
        !reopened.confirm_disabled,
        "A becomes submittable once the request settles"
    );
    assert_eq!(
        reopened
            .state_queue
            .iter()
            .filter(|row| row.id == "A")
            .count(),
        1,
        "A's queue row is reconciled once"
    );

    let mut transcript = boot();
    open_transfer_for(
        &mut transcript,
        "A",
        AGENT_A,
        WORKLOAD,
        "Case A note",
    );
    let transcript_request = transcript.confirm_transfer();
    assert_eq!(transcript_request, Some(0));
    transcript.close_transfer_modal(true);
    open_transfer_for(
        &mut transcript,
        "B",
        AGENT_B,
        ESCALATION,
        "Case B note",
    );
    transcript.open_conversation("B");
    transcript.complete_success(0, success_for("A", "Agent A"));
    transcript.open_conversation("A");
    transcript.append_conversation_events(&[]);
    let events = transcript.thread_events.clone();
    assert_eq!(
        events.len(),
        1,
        "A's transcript shows exactly one transfer event"
    );
    if let Some(event) = events.first() {
        assert!(
            event.text.contains("Workload balancing"),
            "the submitted reason is preserved"
        );
        assert!(
            !event.text.contains("Customer escalation"),
            "B's later reason never reaches A's event"
        );
        assert!(
            event.text.contains(&time_label(EVENT_TIME)),
            "the event keeps its timestamp"
        );
    }
    transcript.open_conversation("A");
    transcript.append_conversation_events(&[]);
    assert_eq!(
        transcript.thread_events.len(),
        1,
        "reopening A does not duplicate the event"
    );

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-attendant.ftl"));
        require_match(
            &catalog,
            r"(?m)^handoff-transferred-context = .+",
            &format!("handoff-transferred-context is missing from {locale}"),
        );
    }
}
