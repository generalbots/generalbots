//! Owner-scoped roster CRUD (#3089).
//!
//! The point of these tests is isolation: every operation is issued by one
//! owner, and the other owner can neither see nor change what is not theirs.

use uuid::Uuid;

use super::agent::{AgentDraft, AgentPatch};
use super::error::RosterError;
use super::store::{MemoryRosterRepo, Roster, RosterService};

fn service() -> RosterService<MemoryRosterRepo> {
    RosterService::new(MemoryRosterRepo::new())
}

fn draft(name: &str, role: &str) -> AgentDraft {
    AgentDraft {
        name: name.to_string(),
        role: role.to_string(),
        instructions: "Answer in French.".to_string(),
        enabled: None,
    }
}

#[test]
fn create_list_and_get_belong_to_the_owner() {
    let service = service();
    let owner = Uuid::new_v4();
    let agent = match service.create(owner, draft("Ana", "Analyst")) {
        Ok(agent) => agent,
        Err(error) => panic!("create should succeed: {error}"),
    };
    assert_eq!(agent.user_id, owner);
    assert_eq!(agent.name, "ana");
    assert!(agent.enabled);

    let listed = match service.list(owner) {
        Ok(listed) => listed,
        Err(error) => panic!("list should succeed: {error}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed.first().map(|agent| agent.id), Some(agent.id));
    assert_eq!(
        service.get(owner, agent.id).ok().flatten().map(|a| a.name),
        Some("ana".to_string())
    );
}

#[test]
fn another_person_sees_an_empty_roster() {
    let service = service();
    let owner = Uuid::new_v4();
    let other = Uuid::new_v4();
    let agent = match service.create(owner, draft("Ana", "Analyst")) {
        Ok(agent) => agent,
        Err(error) => panic!("create should succeed: {error}"),
    };
    assert_eq!(service.list(other).map(|agents| agents.len()), Ok(0));
    assert_eq!(service.get(other, agent.id).ok().flatten(), None);
}

#[test]
fn another_person_cannot_update_or_delete() {
    let service = service();
    let owner = Uuid::new_v4();
    let other = Uuid::new_v4();
    let agent = match service.create(owner, draft("Ana", "Analyst")) {
        Ok(agent) => agent,
        Err(error) => panic!("create should succeed: {error}"),
    };
    let patch = AgentPatch {
        role: Some("Intruder".to_string()),
        ..AgentPatch::default()
    };
    assert_eq!(
        service.update(other, agent.id, patch.clone()),
        Err(RosterError::UnknownAgentId {
            id: agent.id.to_string()
        })
    );
    assert_eq!(
        service.delete(other, agent.id),
        Err(RosterError::UnknownAgentId {
            id: agent.id.to_string()
        })
    );
    let untouched = match service.get(owner, agent.id) {
        Ok(Some(agent)) => agent,
        other => panic!("owner should still own the agent: {other:?}"),
    };
    assert_eq!(untouched.role, "Analyst");
    assert_eq!(service.list(owner).map(|agents| agents.len()), Ok(1));
}

#[test]
fn the_same_handle_may_exist_in_two_rosters() {
    let service = service();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    assert!(service.create(first, draft("Ana", "Analyst")).is_ok());
    assert!(service.create(second, draft("Ana", "Reviewer")).is_ok());
}

#[test]
fn duplicate_handle_in_one_roster_is_refused() {
    let service = service();
    let owner = Uuid::new_v4();
    assert!(service.create(owner, draft("Ana", "Analyst")).is_ok());
    assert_eq!(
        service.create(owner, draft("  ANA ", "Reviewer")),
        Err(RosterError::DuplicateName {
            handle: "ana".to_string()
        })
    );
}

#[test]
fn update_keeps_the_id_so_history_stays_attributable() {
    let service = service();
    let owner = Uuid::new_v4();
    let agent = match service.create(owner, draft("Ana", "Analyst")) {
        Ok(agent) => agent,
        Err(error) => panic!("create should succeed: {error}"),
    };
    let patch = AgentPatch {
        role: Some("Lead analyst".to_string()),
        enabled: Some(false),
        ..AgentPatch::default()
    };
    let updated = match service.update(owner, agent.id, patch) {
        Ok(updated) => updated,
        Err(error) => panic!("update should succeed: {error}"),
    };
    assert_eq!(updated.id, agent.id);
    assert_eq!(updated.created_ms, agent.created_ms);
    assert_eq!(updated.role, "Lead analyst");
    assert!(!updated.enabled);
}

#[test]
fn delete_removes_the_row_and_frees_the_handle() {
    let service = service();
    let owner = Uuid::new_v4();
    let agent = match service.create(owner, draft("Ana", "Analyst")) {
        Ok(agent) => agent,
        Err(error) => panic!("create should succeed: {error}"),
    };
    assert_eq!(
        service.delete(owner, agent.id).map(|removed| removed.id),
        Ok(agent.id)
    );
    assert_eq!(service.list(owner).map(|agents| agents.len()), Ok(0));
    assert!(service.create(owner, draft("Ana", "Reviewer")).is_ok());
}

#[test]
fn roster_bound_is_enforced() {
    let mut roster = Roster::new(Uuid::new_v4());
    let names = (0..super::agent::MAX_AGENTS).map(|index| format!("agent{index}"));
    for name in names {
        assert!(roster.create(draft(&name, "Analyst")).is_ok());
    }
    assert_eq!(
        roster.create(draft("overflow", "Analyst")),
        Err(RosterError::RosterFull {
            max: super::agent::MAX_AGENTS
        })
    );
}
