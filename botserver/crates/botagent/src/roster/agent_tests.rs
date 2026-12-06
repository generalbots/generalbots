//! Validation rules of a named agent (#3089).

use uuid::Uuid;

use super::agent::{
    normalize_handle, validate_name, AgentDraft, AgentPatch, MAX_INSTRUCTIONS_LEN, MAX_NAME_LEN,
};
use super::error::RosterError;

fn draft(name: &str, role: &str) -> AgentDraft {
    AgentDraft {
        name: name.to_string(),
        role: role.to_string(),
        instructions: String::new(),
        enabled: None,
    }
}

#[test]
fn handle_is_normalized_to_lower_case() {
    assert_eq!(normalize_handle("  Ana  "), "ana");
    assert_eq!(validate_name("Ana").ok(), Some("ana".to_string()));
    assert_eq!(
        validate_name("ana.silva-2").ok(),
        Some("ana.silva-2".to_string())
    );
}

#[test]
fn unusable_handles_are_refused() {
    for refused in ["", "   ", "user", "@ana", "ana silva", "ana!"] {
        assert!(
            validate_name(refused).is_err(),
            "handle {refused:?} should be refused"
        );
    }
}

#[test]
fn too_long_name_is_refused() {
    let name = "a".repeat(MAX_NAME_LEN + 1);
    assert!(matches!(
        validate_name(&name),
        Err(RosterError::FieldTooLong { field: "name", .. })
    ));
}

#[test]
fn draft_defaults_to_enabled_and_owned() {
    let owner = Uuid::new_v4();
    let agent = match draft("Ana", "Analyst").into_agent(owner, 10) {
        Ok(agent) => agent,
        Err(error) => panic!("draft should convert: {error}"),
    };
    assert!(agent.enabled);
    assert_eq!(agent.user_id, owner);
    assert_eq!(agent.created_ms, 10);
    assert_eq!(agent.handle(), "ana");
}

#[test]
fn instructions_are_bounded() {
    let owner = Uuid::new_v4();
    let mut draft = draft("ana", "Analyst");
    draft.instructions = "x".repeat(MAX_INSTRUCTIONS_LEN + 1);
    assert!(matches!(
        draft.into_agent(owner, 1),
        Err(RosterError::FieldTooLong {
            field: "instructions",
            ..
        })
    ));
}

#[test]
fn patch_only_touches_the_given_fields() {
    let owner = Uuid::new_v4();
    let agent = match draft("ana", "Analyst").into_agent(owner, 10) {
        Ok(agent) => agent,
        Err(error) => panic!("draft should convert: {error}"),
    };
    let patch = AgentPatch {
        enabled: Some(false),
        ..AgentPatch::default()
    };
    let updated = match patch.apply(agent, 20) {
        Ok(updated) => updated,
        Err(error) => panic!("patch should apply: {error}"),
    };
    assert!(!updated.enabled);
    assert_eq!(updated.role, "Analyst");
    assert_eq!(updated.name, "ana");
    assert_eq!(updated.updated_ms, 20);
}

#[test]
fn renamed_agent_is_renormalized() {
    let owner = Uuid::new_v4();
    let agent = match draft("ana", "Analyst").into_agent(owner, 10) {
        Ok(agent) => agent,
        Err(error) => panic!("draft should convert: {error}"),
    };
    let original_id = agent.id;
    let patch = AgentPatch {
        name: Some("  BoB ".to_string()),
        ..AgentPatch::default()
    };
    let updated = match patch.apply(agent, 11) {
        Ok(updated) => updated,
        Err(error) => panic!("patch should apply: {error}"),
    };
    assert_eq!(updated.name, "bob");
    assert_eq!(updated.id, original_id);
}
