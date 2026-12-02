//! Tests for [`super::store`]'s pure helpers. Everything that needs a live
//! database or a Drive is covered by the running server, not here.

use super::super::bundle::{MemorySource, MessageSource};
use super::*;

#[test]
fn the_message_type_follows_the_source_role() {
    assert_eq!(message_type_for(1), 1);
    assert_eq!(message_type_for(2), 2);
    assert_eq!(message_type_for(0), 0);
    assert_eq!(message_type_for(9), 0);
}

#[test]
fn a_message_without_a_declared_time_keeps_now() {
    let message = MessageSource {
        role: 1,
        content: "hi".to_string(),
        created_at: None,
    };
    assert!(message_time(&message) <= Utc::now());
}

#[test]
fn a_declared_rfc3339_time_is_used_verbatim() {
    let message = MessageSource {
        role: 1,
        content: "hi".to_string(),
        created_at: Some("2026-11-30T10:00:00Z".to_string()),
    };
    assert_eq!(
        message_time(&message).to_rfc3339(),
        "2026-11-30T10:00:00+00:00"
    );
}

#[test]
fn an_unparseable_time_falls_back_to_now() {
    let message = MessageSource {
        role: 1,
        content: "hi".to_string(),
        created_at: Some("not a timestamp".to_string()),
    };
    assert!(message_time(&message) <= Utc::now());
}

#[test]
fn an_imported_memory_row_id_is_stable_per_key() {
    let scope = TenantScope {
        org_id: Uuid::nil(),
        branch_id: Uuid::new_v4(),
        bot_id: Uuid::nil(),
        bot_name: "beiner".to_string(),
        user_id: Uuid::nil(),
        location: botbasic_core::utils::resolve_bot_drive_location(
            "beiner",
            Some("beiner"),
            Some("beiner"),
        ),
    };
    let key = "migration-import:memory-lang";
    assert_eq!(memory_row_id(&scope, key), memory_row_id(&scope, key));
    assert_ne!(memory_row_id(&scope, key), memory_row_id(&scope, "other"));
}

#[test]
fn an_empty_lookup_list_costs_nothing() {
    let existing = Existing::default();
    assert!(!existing.has_memory("anything"));
    assert!(!existing.has_session(Uuid::nil()));
    assert!(!existing.has_file("anything"));
    assert!(!existing.has_skill(&["anything".to_string()]));
    assert!(existing.sessions.is_empty());
}

#[test]
fn a_present_tool_marks_the_whole_skill_as_already_here() {
    let existing = Existing {
        tool_names: vec!["daily-report-report".to_string()],
        ..Existing::default()
    };
    assert!(existing.has_skill(&[
        "daily-report-report".to_string(),
        "daily-report-summary".to_string(),
    ]));
}

#[test]
fn a_memory_source_key_is_namespaced_before_it_is_written() {
    let memory = MemorySource {
        id: String::new(),
        key: "lang".to_string(),
        value: "pt-BR".to_string(),
        kind: "preference".to_string(),
    };
    assert!(!identity::memory_key(&memory.source_key()).is_empty());
    assert!(
        identity::memory_key(&memory.source_key()).starts_with("migration-import:"),
        "an imported note must never collide with a native one"
    );
}
