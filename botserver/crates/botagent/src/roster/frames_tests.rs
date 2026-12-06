//! The append-only roster log and its fold (#3089).

use uuid::Uuid;

use super::agent::NamedAgent;
use super::error::RosterError;
use super::frames::{frame_id, thread_id, RosterFrame, RosterLog, RosterOp};

fn agent(owner: Uuid, name: &str, created_ms: i64) -> NamedAgent {
    NamedAgent {
        id: Uuid::new_v4(),
        user_id: owner,
        name: name.to_string(),
        role: "Analyst".to_string(),
        instructions: String::new(),
        enabled: true,
        created_ms,
        updated_ms: created_ms,
    }
}

#[test]
fn thread_and_event_ids_are_canonical() {
    let owner = Uuid::parse_str("00000000-0000-0000-0000-0000000000aa").unwrap_or_default();
    assert_eq!(
        thread_id(owner),
        "agent-roster-user:00000000-0000-0000-0000-0000000000aa"
    );
    assert_eq!(
        frame_id(owner, 3),
        "roster:00000000-0000-0000-0000-0000000000aa:3"
    );
}

#[test]
fn next_seq_starts_at_one_and_follows_the_log() {
    let owner = Uuid::new_v4();
    let mut log = RosterLog::new();
    assert_eq!(log.next_seq(), 1);
    log.push(RosterFrame::upsert(1, &agent(owner, "ana", 1)));
    assert_eq!(log.next_seq(), 2);
}

#[test]
fn duplicate_sequence_is_ignored() {
    let owner = Uuid::new_v4();
    let mut log = RosterLog::new();
    log.push(RosterFrame::upsert(1, &agent(owner, "ana", 1)));
    log.push(RosterFrame::upsert(1, &agent(owner, "bob", 2)));
    assert_eq!(log.len(), 1);
    assert_eq!(log.fold(owner).map(|roster| roster.list().len()), Ok(1));
}

#[test]
fn unordered_frames_fold_in_sequence_order() {
    let owner = Uuid::new_v4();
    let ana = agent(owner, "ana", 1);
    let bob = agent(owner, "bob", 2);
    let log = RosterLog::from_frames(vec![
        RosterFrame::delete(3, &bob),
        RosterFrame::upsert(2, &bob),
        RosterFrame::upsert(1, &ana),
    ]);
    let roster = match log.fold(owner) {
        Ok(roster) => roster,
        Err(error) => panic!("fold should succeed: {error}"),
    };
    assert_eq!(roster.list().len(), 1);
    assert_eq!(
        roster.list().first().map(|agent| agent.name.as_str()),
        Some("ana")
    );
}

#[test]
fn replay_is_idempotent() {
    let owner = Uuid::new_v4();
    let ana = agent(owner, "ana", 1);
    let first = RosterLog::from_frames(vec![
        RosterFrame::upsert(1, &ana),
        RosterFrame::upsert(2, &ana),
    ]);
    let replay = RosterLog::from_frames(vec![
        RosterFrame::upsert(1, &ana),
        RosterFrame::upsert(2, &ana),
    ]);
    assert_eq!(
        first.fold(owner).map(|roster| roster.list().to_vec()),
        replay.fold(owner).map(|roster| roster.list().to_vec())
    );
}

#[test]
fn foreign_frame_is_refused_by_the_fold() {
    let owner = Uuid::new_v4();
    let intruder = Uuid::new_v4();
    let log = RosterLog::from_frames(vec![RosterFrame::upsert(1, &agent(intruder, "ana", 1))]);
    assert_eq!(log.fold(owner), Err(RosterError::OwnerMismatch));
}

#[test]
fn delete_keeps_no_roster_row() {
    let owner = Uuid::new_v4();
    let ana = agent(owner, "ana", 1);
    let log = RosterLog::from_frames(vec![
        RosterFrame::upsert(1, &ana),
        RosterFrame::delete(2, &ana),
    ]);
    let roster = match log.fold(owner) {
        Ok(roster) => roster,
        Err(error) => panic!("fold should succeed: {error}"),
    };
    assert!(roster.get(ana.id).is_none());
    assert!(roster.list().is_empty());
}

#[test]
fn frame_round_trips_through_json() {
    let owner = Uuid::new_v4();
    let frame = RosterFrame::upsert(7, &agent(owner, "ana", 1));
    let encoded = match serde_json::to_value(&frame) {
        Ok(value) => value,
        Err(error) => panic!("frame should encode: {error}"),
    };
    assert_eq!(
        encoded.get("action").and_then(|value| value.as_str()),
        Some("upsert")
    );
    let decoded: RosterFrame = match serde_json::from_value(encoded) {
        Ok(frame) => frame,
        Err(error) => panic!("frame should decode: {error}"),
    };
    assert_eq!(decoded, frame);
    assert_eq!(decoded.op, RosterOp::Upsert);
}
