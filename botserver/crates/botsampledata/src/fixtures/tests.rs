//! Offline contracts for the deterministic Automations (#4725) and Meet
//! (#4754) fixtures. No database, browser or network is used.

use super::automations::{self, PLANNED_ROWS as AUTOMATION_PLANNED};
use super::meet::{self, PLANNED_ROWS as MEET_PLANNED};
use super::row_id;
use super::FixtureScope;
use uuid::Uuid;

fn scope(branch: Uuid) -> FixtureScope {
    FixtureScope {
        org_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
        branch_id: branch,
        bot_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
        user_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
    }
}

#[test]
fn automation_fixture_is_scoped_deterministic_and_inactive() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    assert_eq!(AUTOMATION_PLANNED, 10);
    assert_eq!(
        automations::TABLES.to_vec(),
        vec!["agent_schedules", "agent_runs", "agent_spans"]
    );
    for key in [
        "schedule-weekly-digest",
        "schedule-overdue-followups",
        "run-weekly-success",
        "run-weekly-failed",
        "run-followup-success",
    ] {
        let first = row_id(branch, "automations", key);
        assert_eq!(first, row_id(branch, "automations", key));
        assert_ne!(first, row_id(other, "automations", key));
    }
    let source = include_str!("automations.rs");
    for marker in [
        "ON CONFLICT (id) DO NOTHING",
        "agent_schedules",
        "agent_runs",
        "agent_spans",
        "enabled",
        "FALSE, 900",
        "delivery_status",
        "status: \"failed\"",
        "\"ok\": false",
        "\"verdict\": \"pass\"",
        "\"verdict\": \"fail\"",
        "\"status\": \"skipped\"",
        "no outbound message is sent",
        "TABLES",
    ] {
        assert!(source.contains(marker), "automations fixture misses {marker}");
    }
    for forbidden in ["reqwest", "http://", "https://", "smtp", "Command::new"] {
        assert!(!source.contains(forbidden), "automations fixture must not contain {forbidden}");
    }
    let schedule = serde_json::json!({
        "enabled": false,
        "next_run_at": null,
        "delivery": { "email": false, "sms": false, "channels": [] }
    });
    assert!(automations::is_safe_inactive_schedule(&schedule));
    let mut risky = schedule;
    risky["enabled"] = serde_json::json!(true);
    assert!(!automations::is_safe_inactive_schedule(&risky));
}

#[test]
fn meet_fixture_includes_second_scheduled_room_and_participant_artifacts() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    assert_eq!(MEET_PLANNED, 20);
    for table in [
        "meeting_rooms",
        "scheduled_meetings",
        "meetings",
        "meeting_participants",
        "meeting_chat_messages",
        "meeting_polls",
        "meeting_recordings",
        "meeting_transcriptions",
    ] {
        assert!(meet::TABLES.contains(&table), "meet fixture misses table {table}");
    }
    for key in [
        "room-a",
        "room-b",
        "schedule-a",
        "schedule-b",
        "poll-a",
        "poll-b",
        "recording-a",
        "recording-b",
        "transcript-a",
        "transcript-b",
    ] {
        let first = row_id(branch, "meet", key);
        assert_eq!(first, row_id(branch, "meet", key));
        assert_ne!(first, row_id(other, "meet", key));
    }
    let source = include_str!("meet.rs");
    for marker in [
        "ON CONFLICT (id) DO NOTHING",
        "Synthetic planning room A",
        "Synthetic planning room B",
        "GB4754 synthetic check-in A",
        "GB4754 synthetic check-in B",
        "Synthetic UAT: agenda is ready.",
        "Synthetic UAT: proceed with the sample agenda?",
        "Synthetic transcript: sample agenda reviewed.",
        "'synthetic-metadata'",
        "'ready'",
        "metadata_only",
        "Alice (synthetic)",
        "Bob (synthetic)",
        "TABLES",
    ] {
        assert!(source.contains(marker), "meet fixture misses {marker}");
    }
    for forbidden in ["reqwest", "http://", "https://", "smtp", "Command::new", "LiveKit"] {
        assert!(!source.contains(forbidden), "meet fixture must not contain {forbidden}");
    }
    let scope = scope(branch);
    assert_eq!(scope.branch_id, branch);
}

#[test]
fn boot_and_branch_paths_call_the_canonical_fixtures() {
    let boot = include_str!("../seed_all_apps/count.rs");
    assert!(boot.contains("(\"automations\", seed_automations)"));
    assert!(boot.contains("(\"meet\", seed_meet)"));
    assert!(boot.contains("crate::fixtures::meet::seed"));
    let seed_automations = include_str!("../seed_all_apps/seed_automations.rs");
    assert!(seed_automations.contains("crate::fixtures::automations::seed"));
    let common = include_str!("../branch/common/mod.rs");
    assert!(common.contains("\"automations\" => automations::seed"));
    let platform = include_str!("../branch/common/platform.rs");
    assert!(platform.contains("crate::fixtures::meet::seed"));
    let branch_automations = include_str!("../branch/common/automations.rs");
    assert!(branch_automations.contains("record("));
    assert!(branch_automations.contains("crate::fixtures::automations::seed"));
}
