//! Offline contracts for the deterministic Automations (#4725), Meet
//! (#4754) and Tasks redistribution (#4311) fixtures. No database, browser
//! or network is used.

use super::automations::{self, PLANNED_ROWS as AUTOMATION_PLANNED};
use super::meet::{self, PLANNED_ROWS as MEET_PLANNED};
use super::tasks::{self, PLANNED_ROWS as TASK_PLANNED};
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
    assert_eq!(AUTOMATION_PLANNED, 14);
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
        "schedule-local-webhook",
        "run-local-webhook",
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
        "schedule-local-webhook",
        "webhook",
        "simulated",
        "fixture://inbox/sample-ops",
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
    let webhook = serde_json::json!({
        "enabled": false,
        "next_run_at": null,
        "delivery": {
            "email": false,
            "sms": false,
            "channels": ["webhook"],
            "channels_target": "fixture://inbox/sample-ops"
        }
    });
    assert!(automations::is_safe_non_email_delivery_schedule(&webhook));
    let mut email_webhook = webhook;
    email_webhook["delivery"]["email"] = serde_json::json!(true);
    assert!(!automations::is_safe_non_email_delivery_schedule(&email_webhook));
}

#[test]
fn meet_fixture_includes_second_scheduled_room_and_participant_artifacts() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    assert_eq!(MEET_PLANNED, 22);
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
        "recording-ready",
        "transcript-a",
        "transcript-b",
        "transcript-ready",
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
        "Synthetic transcript: ready recording reviewed.",
        "'synthetic-metadata'",
        "'synthetic-ready'",
        "'ready'",
        "metadata_only",
        "ready_media",
        "meet_ready_media.webm",
        "seed_ready_media_object",
        "Alice (synthetic)",
        "Bob (synthetic)",
        "TABLES",
    ] {
        assert!(source.contains(marker), "meet fixture misses {marker}");
    }
    for forbidden in ["reqwest", "http://", "https://", "smtp", "Command::new", "LiveKit"] {
        assert!(!source.contains(forbidden), "meet fixture must not contain {forbidden}");
    }
    assert!(!meet::ready_media_bytes().is_empty());
    assert!(meet::ready_media_bytes().starts_with(&[0x1a, 0x45, 0xdf, 0xa3]));
    assert_eq!(
        meet::ready_recording_id(branch),
        row_id(branch, "meet", "recording-ready")
    );
    assert_ne!(
        meet::ready_recording_id(branch),
        meet::ready_recording_id(other)
    );
    let scope = scope(branch);
    assert_eq!(scope.branch_id, branch);
}

#[test]
fn tasks_fixture_covers_redistribution_candidates_skills_leave_and_timeclock_link() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    assert_eq!(TASK_PLANNED, 12);
    for table in [
        "people",
        "people_skills",
        "people_person_skills",
        "people_time_off",
        "tasks",
    ] {
        assert!(tasks::TABLES.contains(&table), "tasks fixture misses table {table}");
    }
    for key in [
        "redistribution-six-hour",
        "person-backup-five",
        "person-backup-three",
        "person-on-leave",
        "person-unskilled",
        "skill-safety",
        "skill-design",
        "time-off-on-leave",
    ] {
        let first = row_id(branch, "tasks", key);
        assert_eq!(first, row_id(branch, "tasks", key));
        assert_ne!(first, row_id(other, "tasks", key));
    }
    assert_eq!(
        tasks::candidate_roles(),
        vec![
            ("backup-five", 5, false, "safety"),
            ("backup-three", 3, false, "safety"),
            ("on-leave", 8, true, "safety"),
            ("unskilled", 8, false, "design"),
        ]
    );
    let source = include_str!("tasks.rs");
    for marker in [
        "ON CONFLICT (id) DO NOTHING",
        "people_skills",
        "people_person_skills",
        "people_time_off",
        "timeclock_employee_links",
        "employee-link-1",
        "CURRENT_DATE - 1",
        "CURRENT_DATE + 7",
        "skill:safety",
        "estimated_hours, actual_hours",
        "6, 2, 33",
        "weekly_hours",
        "tasks-redistribution",
        "redistribution-six-hour",
    ] {
        assert!(source.contains(marker), "tasks fixture misses {marker}");
    }
    for forbidden in ["reqwest", "http://", "https://", "smtp", "Command::new", "Uuid::new_v4"] {
        assert!(!source.contains(forbidden), "tasks fixture must not contain {forbidden}");
    }
    let timeclock = include_str!("../../../bottimeclock/src/fixture/plan.rs");
    assert!(timeclock.contains("employee-link-1"));
    assert!(timeclock.contains("timeclock_employee_links"));
    let branch_work = include_str!("../branch/common/work.rs");
    assert!(branch_work.contains("crate::fixtures::tasks::seed"));
    assert!(branch_work.contains("\"tasks\", row.table, row.id"));
    let boot_tasks = include_str!("../db/seed_people.rs");
    assert!(boot_tasks.contains("crate::fixtures::tasks::seed"));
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
