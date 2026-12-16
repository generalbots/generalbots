use super::common::{assert_locale_keys, find_pos, read_repo};
use regex::Regex;

#[test]
fn issue_3530_handoff_contract() -> Result<(), String> {
    let queue = read_repo("botserver/crates/bothandoff/src/handlers/queue.rs")?;
    let transfer = read_repo("botserver/crates/bothandoff/src/handlers/transfer.rs")?;
    let handlers_mod = read_repo("botserver/crates/bothandoff/src/handlers/mod.rs")?;
    let conversation = read_repo("botserver/crates/bothandoff/src/handlers/conversation.rs")?;
    let ownership = read_repo("botui/ui/suite/handoff/modules/06_ownership_transfer.js")?;
    let queue_ui = read_repo("botui/ui/suite/handoff/modules/02_queue_agents.js")?;
    let transcripts = read_repo("botui/ui/suite/handoff/modules/03_sla_transcripts.js")?;
    let chat = read_repo("botui/ui/suite/handoff/modules/07_chat_handoff.js")?;
    let html = read_repo("botui/ui/suite/handoff/handoff.html")?;

    assert!(queue.contains("agent_id IS NULL OR agent_id = $3"), "claim is conditional on ownership");
    assert!(queue.contains("RETURNING id"), "claim uses the conditional UPDATE result");
    assert!(queue.contains("claim_conflict"), "a lost claim returns a conflict");
    assert!(queue.contains("owned_by_me"), "queue rows carry the server-side ownership flag");
    assert!(queue_ui.contains("e.status === 409"), "a lost claim reloads the confirmed owner");
    assert!(queue_ui.contains("renderConversationContext"), "a lost claim updates the open conversation");

    assert!(transfer.contains("is_available"), "transfer validates the recipient state");
    assert!(transfer.contains("\"offline\" | \"unavailable\" | \"inactive\""), "unavailable states are explicit");
    assert!(transfer.contains("already_assigned"), "a repeated transfer to the same owner is idempotent");
    assert!(transfer.contains("\"kind\": \"transferred\""), "a transfer returns its timeline event");
    assert!(transfer.contains("from_agent_id"), "the timeline event records the previous owner");
    let availability = find_pos(&transfer, "target.is_available()")?;
    let load_update = find_pos(&transfer, "set_agent_load(&mut conn")?;
    assert!(availability < load_update, "availability is checked before the owner or load changes");
    assert!(handlers_mod.contains("pub(crate) fn events_for"), "events are projected for the conversation");
    assert!(conversation.contains("\"events\": events_for"), "opening a conversation returns its timeline");

    assert!(ownership.contains("owned_by_me"), "the queue uses the confirmed ownership flag");
    assert!(ownership.contains("data-owner-state"), "ownership is rendered on each queue row");
    assert!(ownership.contains("data-transfer-state"), "proposed, pending and accepted states stay visible");
    assert!(ownership.contains("transfer-preview-availability"), "the preview shows recipient availability");
    assert!(ownership.contains("handoff-retry-transfer"), "a lost recipient becomes a retry action");
    assert!(ownership.contains("handoff-transfer-target-lost"), "a lost recipient explains the preserved draft");
    assert!(ownership.contains("appendConversationEvents"), "transfers are linked to the conversation timeline");
    assert!(ownership.contains("data-transfer-event"), "the timeline event has a stable key");
    assert!(ownership.contains("refreshOwner"), "the original owner is reloaded after a conflict");
    assert!(!ownership.contains("state.current = null"), "a transfer never drops the open conversation");

    assert!(transcripts.contains("row.events"), "the transcript detail renders its events");
    assert!(transcripts.contains("handoff-timeline-event"), "the transcript uses the timeline style");
    assert!(queue_ui.contains("appendConversationEvents"), "the conversation view appends persisted events");
    assert!(chat.contains("GBEntityChat.attach"), "Chat uses the shared handoff");
    assert!(chat.contains("chatDraft"), "an existing question draft survives reopening Chat");
    assert!(chat.contains("handoff-chat-note"), "the summary previews what is shared");
    assert!(chat.contains("handoff-chat-suggest"), "the question has editable suggestions");
    assert!(chat.contains("recheck"), "access is rechecked when resolving the reference");
    let post = Regex::new(r#"method:\s*['"]POST['"]"#).map_err(|error| error.to_string())?;
    assert!(!post.is_match(&chat), "the Chat handoff never posts or sends automatically");
    assert!(!chat.contains("transferNote"), "internal transfer notes never become Chat context");

    assert!(html.contains("id=\"transfer-preview-availability\""), "the preview exposes availability");
    assert!(html.contains("id=\"handoff-transfer-confirm\""), "the transfer action is addressable");
    assert!(html.contains("07_chat_handoff.js"), "the Chat handoff module is loaded");

    assert_locale_keys(
        "botlib/locales/{locale}/ui-app-workflows.ftl",
        &[
            "handoff-owner-age",
            "handoff-availability",
            "handoff-can-control",
            "handoff-owned-by",
            "handoff-transfer-preview",
            "handoff-state-proposed",
            "handoff-state-pending",
            "handoff-state-accepted",
            "handoff-retry-transfer",
            "handoff-transfer-target-lost",
            "handoff-timeline-transfer",
            "handoff-chat-note",
            "handoff-chat-suggest-1",
            "handoff-chat-suggest-2",
        ],
    )?;
    Ok(())
}
