//! Offline guards for the deterministic two-user Office collaboration
//! fixtures used by UAT epic #3060 / #2996. No database or browser is needed.

use super::common::collab::{
    collaborator_email, CALENDAR_FIXTURE, COLLAB_FIXTURE_IDS, DOCS_FIXTURE, DRIVE_EDIT_FIXTURE,
    DRIVE_FIXTURE, GOALS_FIXTURE, MEET_FIXTURE, MINUTES_FIXTURE, NOTES_FIXTURE, P2P_FIXTURE,
    SHEET_FIXTURE, SLIDES_FIXTURE, TASKS_FIXTURE,
};
use super::*;
use std::collections::BTreeSet;
use uuid::Uuid;

#[test]
fn collaboration_fixture_ids_are_complete_unique_and_branch_scoped() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    let required = [
        DOCS_FIXTURE,
        SHEET_FIXTURE,
        SLIDES_FIXTURE,
        TASKS_FIXTURE,
        NOTES_FIXTURE,
        P2P_FIXTURE,
        CALENDAR_FIXTURE,
        DRIVE_FIXTURE,
        DRIVE_EDIT_FIXTURE,
        GOALS_FIXTURE,
        MEET_FIXTURE,
        MINUTES_FIXTURE,
    ];
    let mut seen = BTreeSet::new();
    for id in COLLAB_FIXTURE_IDS {
        assert!(seen.insert(*id), "duplicate collab fixture id {id}");
        assert!(id.starts_with("GB-COLLAB-"), "fixture {id} needs GB-COLLAB prefix");
        let key = row_id(branch, "office", *id);
        assert_eq!(key, row_id(branch, "office", *id), "fixture {id} must be stable");
        assert_ne!(
            key,
            row_id(other, "office", *id),
            "fixture {id} must not collide across branches"
        );
        assert_ne!(
            key,
            row_id(branch, "office", "different-key"),
            "fixture {id} must be unique inside a branch"
        );
    }
    for id in required {
        assert!(seen.contains(id), "missing collaboration fixture {id}");
    }
}

#[test]
fn office_calendar_task_note_goal_and_meet_writers_are_branch_scoped_and_idempotent() {
    let source = include_str!("common/collab.rs");
    for id in COLLAB_FIXTURE_IDS {
        assert!(source.contains(*id), "collab fixture writer omits {id}");
    }
    for marker in [
        "ON CONFLICT (id) DO NOTHING",
        "record(",
        "row_id(branch",
        "scope.branch_id",
        "calendar_events",
        "calendar_event_attendees",
        "calendar_event_reminders",
        "calendar_shares",
        "app_notes",
        "okr_objectives",
        "meeting_rooms",
        "meet_minutes",
        "minutes_actions",
    ] {
        assert!(source.contains(marker), "collab fixture writer omits {marker}");
    }
    for forbidden in [
        "unwrap(",
        "expect(",
        "panic!(",
        "todo!(",
        "unimplemented!(",
        "reqwest",
        "smtp",
        "std::process",
    ] {
        assert!(
            !source.contains(forbidden),
            "collab fixture writer must not contain {forbidden}"
        );
    }
    assert!(include_str!("common/office.rs").contains("collab::seed_office_fixtures"));
    assert!(include_str!("common/extras.rs").contains("collab::seed_calendar_fixture"));
    assert!(include_str!("common/work.rs").contains("collab::TASKS_FIXTURE"));
    assert!(include_str!("common/workplace.rs").contains("collab::seed_note_fixture"));
    assert!(include_str!("common/workplace.rs").contains("collab::seed_goal_fixture"));
    assert!(include_str!("common/platform.rs").contains("collab::seed_meet_fixture"));
    let store = include_str!("store.rs");
    for table in [
        "calendar_event_attendees",
        "calendar_event_reminders",
        "calendar_shares",
    ] {
        assert!(
            store.contains(table),
            "branch purge ranking omits child table {table}"
        );
    }
    assert!(
        source.contains("let room_code = format!(\"{MEET_FIXTURE}-{suffix}\");"),
        "meeting room fixture must branch-scope its unique room code"
    );
}

#[test]
fn collaboration_fixtures_cover_the_planned_module_rows() {
    let expected = [
        ("office", 16),
        ("calendar", 13),
        ("tasks", 14),
        ("notes", 2),
        ("goals", 3),
        ("meet", 28),
        ("automations", 14),
    ];
    for (name, rows) in expected {
        let module = MODULES
            .iter()
            .find(|module| module.name == name)
            .unwrap_or_else(|| panic!("module {name} is missing"));
        assert_eq!(module.planned_rows, rows, "planned rows for {name}");
    }
    let calendar = MODULES
        .iter()
        .find(|module| module.name == "calendar")
        .unwrap_or_else(|| panic!("calendar module is missing"));
    for table in [
        "calendars",
        "calendar_resources",
        "calendar_resource_bookings",
        "calendar_events",
        "calendar_event_attendees",
        "calendar_event_reminders",
        "calendar_shares",
    ] {
        assert!(calendar.tables.contains(&table), "calendar owns {table}");
    }
}

#[test]
fn collaborator_identity_is_synthetic_deterministic_and_branch_scoped() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    let first = collaborator_email(branch);
    assert_eq!(first, collaborator_email(branch));
    assert_ne!(first, collaborator_email(other));
    assert!(first.starts_with("collab-"));
    assert!(first.ends_with("@example.com"));
    assert!(first.contains(branch_suffix(branch).as_str()));
    assert_eq!(first.matches('@').count(), 1);
}
