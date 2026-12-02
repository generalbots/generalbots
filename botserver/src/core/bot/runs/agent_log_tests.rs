//! Tests for the durable agent log: frame shape and the two folds (#3089).

use super::*;
use crate::core::bot::runs::room_turns::begin_turn;
use crate::core::bot::runs::rooms::{open, Attribution, GroupRoom, RoomPhase};
use crate::core::bot::runs::roster::{roster_thread, NamedAgent};
use crate::core::bot::runs::roster_registry::RosterRegistry;
use botevents::{Envelope, EventSource, EventType};
use serde_json::json;
use uuid::Uuid;

fn bot() -> Uuid {
    Uuid::nil()
}

fn stored(name: &str, title: &str) -> NamedAgent {
    let registry = RosterRegistry::new();
    registry
        .upsert(bot(), &NamedAgent::new(name, title))
        .expect("stored")
}

fn frame(thread_id: &str, name: &str, payload: serde_json::Value, seq: u64) -> Envelope {
    envelope(thread_id, name, payload, seq)
}

#[test]
fn a_frame_carries_the_product_name_and_a_stable_id() {
    let first = frame("t", ROSTER_FRAME, json!({ "action": "upsert" }), 3);
    let again = frame("t", ROSTER_FRAME, json!({ "action": "upsert" }), 3);
    assert_eq!(first.event_id, again.event_id);
    assert_eq!(first.event_id, "t:3:gb.agent_roster");
    assert_eq!(first.seq, 3);
    assert_eq!(first.custom_name(), Some(ROSTER_FRAME));
    assert_eq!(first.event_type, EventType::Custom);
    assert_eq!(first.source, EventSource::System);
    assert_eq!(first.run_id, "t");
    assert_eq!(payload_of(&first), json!({ "action": "upsert" }));
}

#[test]
fn a_frame_without_a_payload_reads_as_null() {
    let frame = Envelope {
        v: 1,
        event_type: EventType::Custom,
        thread_id: "t".to_string(),
        run_id: "t".to_string(),
        parent_run_id: None,
        seq: 1,
        event_id: "e".to_string(),
        ts: chrono::Utc::now(),
        source: EventSource::System,
        data: json!({ "name": ROOM_FRAME }),
    };
    assert_eq!(payload_of(&frame), serde_json::Value::Null);
    assert_eq!(frame.custom_name(), Some(ROOM_FRAME));
}

#[test]
fn frame_names_and_actions_are_the_agreed_vocabulary() {
    assert_eq!(ROSTER_FRAME, "gb.agent_roster");
    assert_eq!(ROOM_FRAME, "gb.agent_room");
    assert_eq!(ACTION_UPSERT, "upsert");
    assert_eq!(ACTION_DELETE, "delete");
    assert_eq!(ACTION_OPEN, "open");
    assert_eq!(ACTION_TURN, "turn");
    assert_eq!(ACTION_MEMBER, "member");
    assert_eq!(ACTION_PURGE, "purge");
    assert_eq!(ACTION_ESCALATED, "escalated");
    assert_eq!(ACTION_CLOSED, "closed");
}

#[test]
fn the_roster_fold_applies_upserts_and_deletes() {
    let ana = stored("ana", "Writer");
    let bruno = stored("bruno", "Reviewer");
    let thread = roster_thread(bot());
    let frames = vec![
        frame(
            &thread,
            ROSTER_FRAME,
            json!({ "action": "upsert", "agent": ana }),
            1,
        ),
        frame(
            &thread,
            ROSTER_FRAME,
            json!({ "action": "upsert", "agent": bruno }),
            2,
        ),
        frame(
            &thread,
            ROSTER_FRAME,
            json!({ "action": "delete", "agent_id": ana.id }),
            3,
        ),
        frame(
            &thread,
            ROSTER_FRAME,
            json!({ "action": "delete", "agent_id": "missing" }),
            4,
        ),
        frame(&thread, ROOM_FRAME, json!({ "action": "open" }), 5),
    ];
    let folded = fold_roster(&frames);
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].name, "bruno");
    assert!(fold_roster(&[]).is_empty());
}

#[test]
fn the_room_fold_rebuilds_the_room_and_its_transcript() {
    let ana = stored("ana", "Writer");
    let bruno = stored("bruno", "Reviewer");
    let mut opened: GroupRoom = open(
        bot(),
        "launch",
        "Launch",
        &[ana.clone(), bruno.clone()],
        1_000,
    )
    .expect("room");
    // The open frame carries the room as it was opened; the turn frame below
    // adds the first turn, so the fold must not see it twice.
    let opened_frame = opened.clone();
    let turn = begin_turn(
        &mut opened,
        Attribution::Agent,
        Some(&ana.id),
        "drafted",
        2_000,
    )
    .expect("turn");
    let frames = vec![
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "open", "room_id": "launch", "room": opened_frame }),
            1,
        ),
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "turn", "room_id": "launch", "turn": turn }),
            2,
        ),
    ];
    let folded = fold_room("launch", &frames).expect("room replays");
    assert_eq!(folded.name, "Launch");
    assert_eq!(folded.members.len(), 2);
    assert_eq!(folded.turns.len(), 1);
    assert_eq!(folded.turns[0].agent_name.as_deref(), Some("ana"));
    assert_eq!(folded.next_seq, 2);
    assert!(fold_room("other", &frames).is_none());
    assert!(fold_room("launch", &[]).is_none());
}

#[test]
fn the_room_fold_applies_membership_purge_and_closure() {
    let ana = stored("ana", "Writer");
    let bruno = stored("bruno", "Reviewer");
    let opened: GroupRoom =
        open(bot(), "launch", "Launch", &[ana.clone(), bruno], 1_000).expect("room");
    let frames = vec![
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "open", "room_id": "launch", "room": opened }),
            1,
        ),
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "purge", "room_id": "launch", "agent_id": ana.id }),
            2,
        ),
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "escalated", "room_id": "launch", "reason": "take over" }),
            3,
        ),
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "closed", "room_id": "launch" }),
            4,
        ),
    ];
    let folded = fold_room("launch", &frames).expect("room replays");
    assert!(!folded.members[0].active);
    assert_eq!(folded.phase, RoomPhase::Closed);
    assert_eq!(folded.escalation.as_deref(), Some("take over"));
}

#[test]
fn the_room_fold_skips_a_frame_it_cannot_read() {
    let ana = stored("ana", "Writer");
    let bruno = stored("bruno", "Reviewer");
    let opened: GroupRoom = open(bot(), "launch", "Launch", &[ana, bruno], 1_000).expect("room");
    let frames = vec![
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "open", "room_id": "launch", "room": opened }),
            1,
        ),
        frame(
            &opened.thread_id,
            ROOM_FRAME,
            json!({ "action": "turn", "room_id": "launch", "turn": "not a turn" }),
            2,
        ),
    ];
    let folded = fold_room("launch", &frames).expect("room replays");
    assert!(folded.turns.is_empty());
}
