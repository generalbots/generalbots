//! Tests for the room model and its membership rules (#3089).

use super::*;
use crate::core::bot::runs::room_turns::{begin_turn, next_speaker};
use crate::core::bot::runs::roster::NamedAgent;
use crate::core::bot::runs::roster_registry::RosterRegistry;
use uuid::Uuid;

fn bot() -> Uuid {
    Uuid::nil()
}

fn stored(name: &str, title: &str) -> NamedAgent {
    let registry = RosterRegistry::new();
    registry
        .upsert(&bot(), &NamedAgent::new(name, title))
        .expect("stored")
}

fn room(agents: &[NamedAgent]) -> GroupRoom {
    open(bot(), "launch", "Launch", agents, 1_000).expect("room")
}

fn agent_turn(opened: &mut GroupRoom, agent_id: &str, text: &str) -> RoomTurn {
    begin_turn(opened, Attribution::Agent, Some(agent_id), text, 2_000).expect("turn")
}

#[test]
fn a_room_needs_two_to_max_members() {
    assert!(open(bot(), "launch", "Launch", &[stored("ana", "Writer")], 1_000).is_err());
    let too_many: Vec<NamedAgent> = (0..=MAX_MEMBERS)
        .map(|index| stored(&format!("a{index}"), "Writer"))
        .collect();
    assert!(open(bot(), "launch", "Launch", &too_many, 1_000).is_err());
    let ana = stored("ana", "Writer");
    assert!(open(bot(), "launch", "Launch", &[ana.clone(), ana], 1_000).is_err());
    let opened = room(&[stored("ana", "Writer"), stored("bruno", "Reviewer")]);
    assert_eq!(opened.phase, RoomPhase::Open);
    assert_eq!(opened.thread_id, "agent-room:launch");
    assert_eq!(opened.next_seq, 1);
}

#[test]
fn a_room_rejects_unusable_ids_and_names() {
    let pair = || vec![stored("ana", "W"), stored("bruno", "W")];
    assert!(open(bot(), "  ", "Launch", &pair(), 1).is_err());
    assert!(open(bot(), "launch!", "L", &pair(), 1).is_err());
    assert!(open(bot(), "launch", "  ", &pair(), 1).is_err());
    let long = "a".repeat(MAX_ROOM_ID_LEN + 1);
    assert!(open(bot(), &long, "L", &pair(), 1).is_err());
}

#[test]
fn a_room_opens_from_the_roster_and_refuses_an_unknown_agent() {
    let registry = RosterRegistry::new();
    let ana = registry
        .upsert(&bot(), &NamedAgent::new("ana", "Writer"))
        .expect("stored");
    let bruno = registry
        .upsert(&bot(), &NamedAgent::new("bruno", "Reviewer"))
        .expect("stored");
    let ids: Vec<&str> = vec![bruno.id.as_str(), ana.id.as_str()];
    let opened = open_from_roster(&registry, bot(), "launch", "Launch", &ids, 1_000).expect("room");
    let names: Vec<&str> = opened
        .members
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    assert_eq!(names, vec!["bruno", "ana"]);
    let unknown: Vec<&str> = vec![ana.id.as_str(), "ghost"];
    assert!(open_from_roster(&registry, bot(), "launch", "Launch", &unknown, 1_000).is_err());
}

#[test]
fn a_member_joins_once_and_can_join_again_after_a_purge() {
    let mut opened = room(&[stored("ana", "Writer"), stored("bruno", "Reviewer")]);
    let carla = stored("carla", "Designer");
    assert!(add_member(&mut opened, &carla).is_ok());
    assert!(add_member(&mut opened, &carla).is_ok());
    assert_eq!(opened.members.len(), 3);
    assert!(purge_agent(&mut opened, &carla.id).member_removed);
    assert!(!member(&opened, &carla.id).expect("row kept").active);
    assert!(add_member(&mut opened, &carla).is_ok());
    assert!(member(&opened, &carla.id).expect("row kept").active);
    assert!(add_member(&mut opened, &stored("ana", "Other")).is_err());
}

#[test]
fn a_full_room_refuses_another_member() {
    let mut opened = room(&[stored("ana", "Writer"), stored("bruno", "Reviewer")]);
    for index in 0..(MAX_MEMBERS - 2) {
        let agent = stored(&format!("member{index}"), "Writer");
        assert!(add_member(&mut opened, &agent).is_ok());
    }
    let extra = stored("overflow", "Writer");
    assert!(add_member(&mut opened, &extra).is_err());
    assert_eq!(active(&opened).count(), MAX_MEMBERS);
}

#[test]
fn purging_an_agent_keeps_its_history_and_escalates_an_empty_room() {
    let mut opened = room(&[stored("ana", "Writer"), stored("bruno", "Reviewer")]);
    let ana = opened.members[0].agent_id.clone();
    let bruno = opened.members[1].agent_id.clone();
    agent_turn(&mut opened, &ana, "draft is ready");
    let report = purge_agent(&mut opened, &ana);
    assert!(report.member_removed);
    assert_eq!(report.turns_kept, 1);
    assert_eq!(opened.turns[0].agent_name.as_deref(), Some("ana"));
    assert!(next_speaker(&opened).is_some());
    assert!(purge_agent(&mut opened, &bruno).member_removed);
    assert!(next_speaker(&opened).is_none());
    assert_eq!(opened.phase, RoomPhase::Escalated);
    assert!(opened.escalation.is_some());
}

#[test]
fn the_transcript_is_bounded_and_the_sequence_stays_dense() {
    let mut opened = room(&[stored("ana", "Writer"), stored("bruno", "Reviewer")]);
    let ana = opened.members[0].agent_id.clone();
    for index in 0..(MAX_TURNS + 5) {
        let turn = agent_turn(&mut opened, &ana, &format!("draft {index}"));
        assert_eq!(turn.seq, index as u64 + 1);
    }
    assert_eq!(opened.turns.len(), MAX_TURNS);
    assert_eq!(
        opened.turns.last().map(|turn| turn.seq),
        Some(MAX_TURNS as u64 + 5)
    );
    assert_eq!(opened.next_seq, MAX_TURNS as u64 + 6);
}
