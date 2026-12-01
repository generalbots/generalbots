//! Tests for the room turn lifecycle (#3089).

use super::*;
use crate::core::bot::runs::rooms::{open, Attribution};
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

fn room() -> GroupRoom {
    let agents = vec![stored("ana", "Writer"), stored("bruno", "Reviewer")];
    open(bot(), "launch", "Launch", &agents, 1_000).expect("room")
}

fn agent_turn(opened: &mut GroupRoom, agent_id: &str, text: &str) -> RoomTurn {
    begin_turn(opened, Attribution::Agent, Some(agent_id), text, 2_000).expect("turn")
}

#[test]
fn every_turn_is_attributed_and_sequences_are_dense() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    let first = agent_turn(&mut opened, &ana, "draft is ready");
    assert_eq!(first.seq, 1);
    assert_eq!(first.attribution, Attribution::Agent);
    assert_eq!(first.agent_name.as_deref(), Some("ana"));
    assert_eq!(first.status, TurnStatus::Running);
    let second = agent_turn(&mut opened, &ana, "still drafting");
    assert_eq!(second.seq, 2);
    assert_eq!(opened.phase, RoomPhase::Running);
    assert!(finish_turn(&mut opened, 1, TurnStatus::Succeeded).is_ok());
    assert!(finish_turn(&mut opened, 1, TurnStatus::Failed).is_err());
    assert!(finish_turn(&mut opened, 99, TurnStatus::Succeeded).is_err());
    assert!(finish_turn(&mut opened, 2, TurnStatus::Pending).is_err());
}

#[test]
fn a_turn_needs_text_a_speaker_and_an_open_room() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    assert!(begin_turn(&mut opened, Attribution::Agent, Some(&ana), "   ", 1).is_err());
    assert!(begin_turn(&mut opened, Attribution::Agent, None, "who?", 1).is_err());
    assert!(begin_turn(&mut opened, Attribution::Agent, Some("ghost"), "who?", 1).is_err());
    assert!(begin_turn(&mut opened, Attribution::Human, Some(&ana), "who?", 1).is_err());
    let long = "x".repeat(MAX_TURN_LEN + 1);
    assert!(begin_turn(&mut opened, Attribution::Human, None, &long, 1).is_err());
    assert!(close(&mut opened).is_ok());
    assert!(begin_turn(&mut opened, Attribution::Human, None, "late", 2).is_err());
    assert!(escalate(&mut opened, "late", 3).is_err());
}

#[test]
fn the_floor_rotates_and_a_handoff_by_name_wins() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    let bruno = opened.members[1].agent_id.clone();
    assert_eq!(next_speaker(&opened).as_deref(), Some(ana.as_str()));
    let turn = agent_turn(&mut opened, &ana, "draft is ready, @bruno please review");
    assert_eq!(turn.handoff.as_deref(), Some("bruno"));
    assert_eq!(next_speaker(&opened).as_deref(), Some(bruno.as_str()));
    agent_turn(&mut opened, &bruno, "reviewed, two notes");
    finish_turn(&mut opened, 2, TurnStatus::Succeeded).expect("finished");
    finish_turn(&mut opened, 1, TurnStatus::Succeeded).expect("finished");
    assert_eq!(opened.phase, RoomPhase::Open);
    assert_eq!(next_speaker(&opened).as_deref(), Some(ana.as_str()));
}

#[test]
fn a_mention_scopes_the_floor_to_the_named_member() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    let bruno = opened.members[1].agent_id.clone();
    agent_turn(&mut opened, &ana, "drafted, @bruno review");
    assert_eq!(next_speaker(&opened).as_deref(), Some(bruno.as_str()));
}

#[test]
fn a_user_mention_escalates_and_blocks_agents_until_the_human_replies() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    let turn = agent_turn(&mut opened, &ana, "the budget is unclear, @user decide");
    assert!(turn.mentions.contains(&"user".to_string()));
    assert_eq!(opened.phase, RoomPhase::Escalated);
    assert!(opened
        .escalation
        .as_deref()
        .is_some_and(|reason| reason.contains("ana")));
    assert!(begin_turn(
        &mut opened,
        Attribution::Agent,
        Some(&ana),
        "waiting",
        3_000
    )
    .is_err());
    let reply = begin_turn(&mut opened, Attribution::Human, None, "budget is 5k", 4_000)
        .expect("human turn");
    assert_eq!(reply.attribution, Attribution::Human);
    assert_eq!(opened.phase, RoomPhase::Open);
    assert!(opened.escalation.is_none());
    assert!(next_speaker(&opened).is_some());
}

#[test]
fn an_unknown_handle_is_reported_and_the_room_keeps_the_floor() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    let turn = agent_turn(&mut opened, &ana, "@ghost can you check the numbers?");
    assert_eq!(turn.unresolved, vec!["ghost".to_string()]);
    assert!(turn.mentions.is_empty());
    assert!(turn.handoff.is_none());
    assert!(next_speaker(&opened).is_some());
}

#[test]
fn a_room_escalation_records_a_notice_turn() {
    let mut opened = room();
    let turn = escalate(&mut opened, "no agent can price this", 2_500).expect("notice");
    assert_eq!(turn.attribution, Attribution::Room);
    assert_eq!(turn.status, TurnStatus::Succeeded);
    assert_eq!(turn.text, "no agent can price this");
    assert_eq!(opened.phase, RoomPhase::Escalated);
    let quiet = escalate(&mut opened, "   ", 2_600).expect("notice");
    assert_eq!(quiet.text, "the human was asked to take over");
}

#[test]
fn a_closed_room_takes_no_turn() {
    let mut opened = room();
    let ana = opened.members[0].agent_id.clone();
    assert!(close(&mut opened).is_ok());
    assert!(close(&mut opened).is_ok());
    assert!(begin_turn(&mut opened, Attribution::Agent, Some(&ana), "late", 5_000).is_err());
    assert!(escalate(&mut opened, "too late", 6_000).is_err());
}
