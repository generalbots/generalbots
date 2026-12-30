use super::model::*;
use super::legacy::{ImportBody, LegacyReminder};
use axum::Json;
use chrono::{TimeZone, Utc};
use serde_json::json;

#[test]
fn zone_validation_accepts_iana_and_rejects_paths() {
    assert_eq!(clean_zone(None, "UTC").ok().as_deref(), Some("UTC"));
    assert_eq!(
        clean_zone(Some(" America/Sao_Paulo "), "UTC").ok().as_deref(),
        Some("America/Sao_Paulo")
    );
    assert_eq!(
        clean_zone(Some("Europe/London"), "UTC").ok().as_deref(),
        Some("Europe/London")
    );
    assert_eq!(clean_zone(Some(""), "UTC").ok().as_deref(), Some("UTC"));
    assert!(clean_zone(Some("../etc/passwd"), "UTC").is_err());
    assert!(clean_zone(Some("/UTC"), "UTC").is_err());
    assert!(clean_zone(Some("UTC/"), "UTC").is_err());
    assert!(clean_zone(Some("bad zone"), "UTC").is_err());
    assert!(clean_zone(Some(&"a".repeat(65)), "UTC").is_err());
}

#[test]
fn group_name_and_client_key_validation() {
    assert_eq!(clean_group_name("  Project A  ").ok().as_deref(), Some("Project A"));
    assert!(clean_group_name("   ").is_err());
    assert!(clean_group_name(&"x".repeat(41)).is_err());
    assert!(clean_group_name("a\nb").is_err());

    assert_eq!(clean_client_key(None).ok().flatten(), None);
    assert_eq!(
        clean_client_key(Some(" legacy-1700 ")).ok().flatten().as_deref(),
        Some("legacy-1700")
    );
    assert!(clean_client_key(Some("bad key")).is_err());
    assert!(clean_client_key(Some(&"k".repeat(129))).is_err());
}

#[test]
fn role_predicates_enforce_edit_and_owner_only_delete() {
    assert!(!edit_denied(Some("owner")));
    assert!(!edit_denied(Some("editor")));
    assert!(edit_denied(Some("viewer")));
    assert!(edit_denied(Some("commenter")));
    assert!(edit_denied(None));
}

#[test]
fn timestamps_round_trip_with_microseconds() {
    let when = Utc
        .with_ymd_and_hms(2026, 12, 26, 12, 34, 56)
        .single()
        .unwrap()
        .checked_add_signed(chrono::Duration::microseconds(123_456));
    let Some(stamp) = when else {
        assert!(false, "timestamp fixture");
        return;
    };
    let text = rfc3339(stamp);
    assert_eq!(parse_rfc3339(&text), Some(stamp));
    assert!(parse_rfc3339("not-a-time").is_none());
}

#[test]
fn note_json_exposes_version_personal_state_and_owner_role() {
    let updated = Utc
        .with_ymd_and_hms(2026, 12, 26, 10, 0, 0)
        .single()
        .unwrap_or_else(Utc::now);
    let row = NoteRow {
        id: "11111111-1111-1111-1111-111111111111".to_string(),
        body: "hello".to_string(),
        color: "#fef3c7".to_string(),
        pos_x: Some(16),
        pos_y: Some(32),
        ts: 1_700_000_000_000.0,
        mine: true,
        role: None,
        version: 7,
        updated_at: updated,
        client_key: Some("legacy-1".to_string()),
        pinned: true,
        group_id: Some("22222222-2222-2222-2222-222222222222".to_string()),
        reminder_at: Some(updated),
        reminder_zone: Some("UTC".to_string()),
        reminder_state: Some("active".to_string()),
        reminder_snoozed_from: None,
        pref_updated_at: Some(updated),
    };
    let value = note_json(row);
    assert_eq!(value["version"], json!(7));
    assert_eq!(value["updated_at"], json!(rfc3339(updated)));
    assert_eq!(value["pinned"], json!(true));
    assert_eq!(value["role"], json!("owner"));
    assert_eq!(value["mine"], json!(true));
    assert!(value.get("owner_id").is_none());
    assert_eq!(value["reminder_state"], json!("active"));
    assert_eq!(value["reminder_zone"], json!("UTC"));
}

#[test]
fn conflict_response_carries_code_and_current_row() {
    let current = json!({ "id": "n1", "version": 4 });
    let (status, Json(body)) = conflict("notes_conflict", "Note changed on the server", current.clone());
    assert_eq!(status, axum::http::StatusCode::CONFLICT);
    assert_eq!(body["code"], json!("notes_conflict"));
    assert_eq!(body["current"], current);
}

#[test]
fn request_bodies_accept_expected_version_alias_and_legacy_payload() {
    let patch: super::UpdateNoteBody = serde_json::from_value(json!({
        "text": "new",
        "version": 3,
        "expected_updated_at": "2026-12-26T10:00:00.000000Z"
    }))
    .unwrap_or_else(|_| super::UpdateNoteBody {
        text: None,
        color: None,
        x: None,
        y: None,
        expected_version: None,
        expected_updated_at: None,
    });
    assert_eq!(patch.expected_version, Some(3));
    assert_eq!(patch.text.as_deref(), Some("new"));
    assert!(patch.expected_updated_at.is_some());
    assert!(patch.has_concurrency_token());

    let unversioned: super::UpdateNoteBody = serde_json::from_value(json!({
        "text": "legacy unconditional overwrite"
    }))
    .expect("legacy PATCH body should deserialize so the route can return a clear error");
    assert!(!unversioned.has_concurrency_token());

    let reminder: LegacyReminder = serde_json::from_value(json!({
        "dueAtMs": 1700000000000i64,
        "tzName": "America/Sao_Paulo",
        "status": "scheduled"
    }))
    .unwrap_or_else(|_| LegacyReminder {
        due_at_ms: None,
        due_at: None,
        tz_name: None,
        zone: None,
        status: None,
    });
    assert_eq!(reminder.due_at_ms, Some(1_700_000_000_000));
    assert_eq!(reminder.tz_name.as_deref(), Some("America/Sao_Paulo"));

    let payload: ImportBody = serde_json::from_value(json!({
        "client_id": "browser-1",
        "notes": [{
            "legacy_key": "1700000000001",
            "text": "legacy note",
            "color": "#fef3c7",
            "x": 16,
            "y": 16
        }],
        "groups": {
            "groups": [{ "id": "g:1", "name": "Project A" }],
            "members": { "1700000000001": "g:1" },
            "selected": "g:1"
        },
        "reminders": {
            "1700000000001": { "dueAtMs": 1700000000000i64, "tzName": "UTC" }
        },
        "pinned": ["1700000000001"],
        "view": { "list": true, "hidden": false }
    }))
    .unwrap_or_else(|_| ImportBody {
        client_id: None,
        notes: Vec::new(),
        groups: None,
        reminders: Default::default(),
        pinned: Vec::new(),
        view: None,
    });
    assert_eq!(payload.client_id.as_deref(), Some("browser-1"));
    assert_eq!(payload.notes.len(), 1);
    assert_eq!(payload.pinned.len(), 1);
    assert!(payload.view.is_some());
}

#[test]
fn migration_is_idempotent_and_creates_state_tables() {
    let up = include_str!("../../../../migrations/7.0.3-app-notes-state/up.sql");
    let down = include_str!("../../../../migrations/7.0.3-app-notes-state/down.sql");
    for needle in [
        "ADD COLUMN IF NOT EXISTS version",
        "ADD COLUMN IF NOT EXISTS client_key",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_app_notes_owner_client_key",
        "CREATE INDEX IF NOT EXISTS idx_app_notes_client_key",
        "CREATE TABLE IF NOT EXISTS app_note_groups",
        "CREATE TABLE IF NOT EXISTS app_note_preferences",
        "CREATE TABLE IF NOT EXISTS app_note_user_prefs",
        "CREATE TABLE IF NOT EXISTS app_note_migrations",
        "ON app_note_groups (owner_id, lower(name))",
        "note_id UUID NOT NULL REFERENCES app_notes(id) ON DELETE CASCADE",
        "group_id UUID REFERENCES app_note_groups(id) ON DELETE SET NULL",
        "PRIMARY KEY (owner_id, note_id)",
        "PRIMARY KEY (owner_id, client_id)",
        "reminder_at",
        "reminder_zone",
        "reminder_state",
        "group_id",
        "pinned",
        "view_mode",
        "hidden",
        "selected_group_id",
    ] {
        assert!(up.contains(needle), "up.sql missing {needle}");
    }
    assert!(down.contains("DROP TABLE IF EXISTS app_note_preferences"));
    assert!(down.contains("DROP TABLE IF EXISTS app_note_groups"));
    assert!(down.contains("DROP TABLE IF EXISTS app_note_migrations"));
    assert!(down.contains("DROP TABLE IF EXISTS app_note_user_prefs"));
    assert!(down.contains("DROP INDEX IF EXISTS uq_app_notes_owner_client_key"));
    assert!(down.contains("DROP COLUMN IF EXISTS version"));
    assert!(down.contains("DROP COLUMN IF EXISTS client_key"));
}

#[test]
fn scope_migration_preserves_legacy_rows_and_partitions_notes_state() {
    let up = include_str!("../../../../migrations/7.0.7-app-notes-scope/up.sql");
    let down = include_str!("../../../../migrations/7.0.7-app-notes-scope/down.sql");
    for table in [
        "app_notes",
        "app_note_groups",
        "app_note_preferences",
        "app_note_user_prefs",
        "app_note_migrations",
    ] {
        assert!(up.contains(&format!("ALTER TABLE {table}")));
    }
    for column in ["owner_user_id", "org_id", "branch_id"] {
        assert!(up.contains(&format!("ADD COLUMN IF NOT EXISTS {column} UUID")));
        assert!(down.contains(&format!("DROP COLUMN IF EXISTS {column}")));
    }
    assert!(up.contains("JOIN user_organizations"));
    assert!(up.contains("JOIN branches branch ON branch.org_id = membership.org_id"));
    assert!(up.contains("count(DISTINCT owner_user_id) = 1"));
    assert!(up.contains("count(DISTINCT org_id) = 1"));
    assert!(up.contains("count(DISTINCT branch_id) = 1"));
    assert!(up.contains("CREATE TEMP TABLE notes_scope_owners"));
    assert!(up.contains("at most 110 characters"));
    assert!(up.contains("uq_app_notes_scoped_client_key"));
    assert!(up.contains("CREATE INDEX IF NOT EXISTS idx_app_notes_scope"));
    assert!(!up.contains("DELETE FROM app_notes"));
    assert!(!up.contains("DELETE FROM app_note_groups"));
}

#[test]
fn note_delete_removes_grants_inside_the_note_delete_transaction() {
    let routes = include_str!("../notes_routes.rs");
    let delete_start = routes.find("pub async fn delete_note").expect("delete route");
    let delete_end = routes[delete_start..]
        .find("fn validate_color")
        .map(|offset| delete_start + offset)
        .expect("route terminator");
    let deletion = &routes[delete_start..delete_end];
    assert!(deletion.contains("conn.transaction"));
    assert!(deletion.contains("DELETE FROM app_notes"));
    assert!(deletion.contains("DELETE FROM resource_permissions"));
    assert!(deletion.find("DELETE FROM app_notes") < deletion.find("DELETE FROM resource_permissions"));
}

#[test]
fn frontend_uses_versioned_api_and_one_time_legacy_import() {
    let core = include_str!("../../../../../botui/ui/suite/notes/notes.js");
    let sync = include_str!("../../../../../botui/ui/suite/notes/modules/09_sync.js");
    let legacy = include_str!("../../../../../botui/ui/suite/notes/modules/09_legacy.js");
    let view = include_str!("../../../../../botui/ui/suite/notes/modules/10_view.js");
    let reminders = include_str!("../../../../../botui/ui/suite/notes/modules/14_reminders.js");
    let status = include_str!("../../../../../botui/ui/suite/notes/modules/15_status.js");
    let groups = include_str!("../../../../../botui/ui/suite/notes/modules/18_groups.js");
    let groups_sync =
        include_str!("../../../../../botui/ui/suite/notes/modules/18a_groups_sync.js");
    let pin = include_str!("../../../../../botui/ui/suite/notes/modules/19_pin.js");

    for needle in [
        "expected_version",
        "expected_updated_at",
        "err.status === 409",
        "noteConflicts",
        "GBNotesLegacy.migrate(api)",
    ] {
        assert!(core.contains(needle), "notes.js missing {needle}");
    }
    for needle in [
        "/api/notes/import",
        "gb-sticky-notes-reminders",
        "gb-sticky-notes-groups",
        "gb-notes-pinned",
        "gb-sticky-notes-list",
        "gb-sticky-notes-hidden",
        "gb-sticky-notes-migrated",
        "already_migrated",
    ] {
        assert!(legacy.contains(needle), "legacy migration missing {needle}");
    }
    for needle in [
        "/api/notes/preferences",
        "view_mode",
        "applyServer",
    ] {
        assert!(view.contains(needle), "view prefs missing {needle}");
    }
    for needle in [
        "/reminder",
        "reminder_at",
        "reminder_zone",
        "\"snooze\"",
        "applyServer",
    ] {
        assert!(reminders.contains(needle), "reminders missing {needle}");
    }
    for needle in ["/api/notes/groups", "/group", "notes-groups-save-failed", "applyServer"] {
        let combined = format!("{groups}\n{groups_sync}");
        assert!(combined.contains(needle), "groups sync missing {needle}");
    }
    for needle in ["/pin", "pinned", "applyServer"] {
        assert!(pin.contains(needle), "pin sync missing {needle}");
    }
    for needle in [
        "notes-sync-conflict",
        "notes-conflict-note",
        "notes-conflict-use-server",
        "notes-conflict-keep-mine",
    ] {
        assert!(
            sync.contains(needle) || status.contains(needle),
            "sync status missing {needle}"
        );
    }
}

#[test]
fn every_locale_catalog_has_new_notes_sync_keys() {
    let catalogs = [
        include_str!("../../../../../botlib/locales/en/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/it/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/ru/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/pt-BR/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/es/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/fr/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/de/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/ja/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/ko/notes-sync.ftl"),
        include_str!("../../../../../botlib/locales/zh-CN/notes-sync.ftl"),
    ];
    for catalog in catalogs {
        for key in [
            "notes-sync-auth",
            "notes-sync-forbidden",
            "notes-sync-missing",
            "notes-sync-conflict",
            "notes-sync-offline",
            "notes-migration-failed",
            "notes-sync-conflict-reload",
            "notes-prefs-failed",
            "notes-pin-failed",
            "notes-reminder-save-failed",
            "notes-groups-save-failed",
            "notes-delete-failed",
            "notes-conflict-note",
            "notes-conflict-use-server",
            "notes-conflict-keep-mine",
            "notes-reminder-server-limits",
        ] {
            assert!(catalog.contains(&format!("{key} = ")), "missing locale key {key}");
        }
    }
}
