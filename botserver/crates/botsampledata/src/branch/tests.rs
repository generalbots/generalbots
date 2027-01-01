//! Offline guards for the branch sample pack. No database is required.

use super::*;
use uuid::Uuid;

#[test]
fn deterministic_ids_are_stable_and_scope_sensitive() {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);

    assert_eq!(run_id(branch), run_id(branch));
    assert_ne!(run_id(branch), run_id(other));
    assert_eq!(
        row_id(branch, "pos", "latte"),
        row_id(branch, "pos", "latte")
    );
    assert_ne!(
        row_id(branch, "pos", "latte"),
        row_id(branch, "products", "latte")
    );
    assert_ne!(
        row_id(branch, "pos", "latte"),
        row_id(other, "pos", "latte")
    );
    assert_eq!(branch_suffix(branch).len(), 8);
}

#[test]
fn every_supported_app_has_a_module() {
    for pack in APP_INVENTORY {
        if pack.status == PackStatus::Supported {
            assert!(
                module_for(pack.app).is_some(),
                "supported app {} has no ModuleSpec",
                pack.app
            );
            assert!(!pack.module.is_empty(), "{} has an empty module", pack.app);
        } else {
            assert!(
                module_for(pack.app).is_none(),
                "non-supported app {} is claimed by a seed module",
                pack.app
            );
        }
    }
    for module in MODULES {
        assert!(!module.apps.is_empty(), "{} has no apps", module.name);
        for app in module.apps {
            let pack = APP_INVENTORY
                .iter()
                .find(|pack| pack.app == *app)
                .unwrap_or_else(|| panic!("module {} names unknown app {app}", module.name));
            assert_eq!(pack.module, module.name);
            assert_eq!(pack.status, PackStatus::Supported);
        }
    }
}

#[test]
fn inventory_names_each_app_once_and_never_seeds_a_blocked_surface() {
    let mut seen = Vec::new();
    for pack in APP_INVENTORY {
        assert!(
            !seen.contains(&pack.app),
            "duplicate inventory entry for {}",
            pack.app
        );
        seen.push(pack.app);
        if pack.status == PackStatus::Blocked {
            assert!(
                module_for(pack.app).is_none(),
                "blocked app {} must never have a seed pack",
                pack.app
            );
        }
    }
    for required in [
        "pos", "products", "people", "calendar", "tickets", "billing",
    ] {
        assert!(
            APP_INVENTORY.iter().any(|pack| pack.app == required),
            "inventory misses {required}"
        );
    }
    for blocked in ["mail", "campaigns", "store"] {
        let pack = APP_INVENTORY
            .iter()
            .find(|pack| pack.app == blocked)
            .unwrap_or_else(|| panic!("inventory misses blocked app {blocked}"));
        assert_eq!(pack.status, PackStatus::Blocked);
    }
    let automations = APP_INVENTORY
        .iter()
        .find(|pack| pack.app == "automations")
        .unwrap_or_else(|| panic!("inventory misses automations"));
    assert_eq!(automations.status, PackStatus::Supported);
    assert_eq!(automations.module, "automations");
    assert!(automations.reason.contains("never triggers a run"));
}

#[test]
fn module_tables_are_unique_and_safe_identifiers() {
    let mut tables = Vec::new();
    for module in MODULES {
        assert!(module.planned_rows > 0, "{} plans no rows", module.name);
        for table in module.tables {
            assert!(
                table
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
                "unsafe table name {table}"
            );
            assert!(!tables.contains(table), "table {table} is registered twice");
            tables.push(*table);
        }
    }
}

#[test]
fn tickets_pack_covers_the_business_mvp_fixture() {
    let tickets = MODULES
        .iter()
        .find(|module| module.name == "tickets")
        .unwrap_or_else(|| panic!("tickets module is missing"));
    for table in [
        "support_tickets",
        "ticket_categories",
        "ticket_sla_policies",
        "ticket_canned_responses",
        "ticket_tags",
        "ticket_comments",
        "ticket_kb_articles",
    ] {
        assert!(tickets.tables.contains(&table), "tickets owns {table}");
    }
    assert_eq!(tickets.planned_rows, 20);
    let source = include_str!("seed.rs");
    for marker in [
        "INSERT INTO ticket_categories",
        "INSERT INTO ticket_sla_policies",
        "INSERT INTO ticket_canned_responses",
        "INSERT INTO ticket_tags",
        "INSERT INTO ticket_comments",
        "INSERT INTO ticket_kb_articles",
    ] {
        assert!(source.contains(marker), "tickets fixture is missing {marker}");
    }
}

#[test]
fn two_user_uat_apps_have_explicit_layers_and_branch_scoped_ids() {
    let expected = [
        ("chat", PackLayer::ClientFixture, ""),
        ("drive", PackLayer::Common, "office"),
        ("goals", PackLayer::Common, "goals"),
        ("mail", PackLayer::Blocked, ""),
        ("calendar", PackLayer::Common, "calendar"),
        ("meet", PackLayer::Common, "meet"),
    ];
    for (app, layer, module) in expected {
        let entry = classification_for(app)
            .unwrap_or_else(|| panic!("{app} must have an explicit sample-data layer"));
        assert_eq!(entry.layer, layer, "{app} layer");
        assert_eq!(entry.module, module, "{app} module");
        if layer == PackLayer::Common {
            assert!(module_for(app).is_some(), "{app} lacks a ModuleSpec");
        } else {
            assert!(module_for(app).is_none(), "{app} must not seed rows");
        }
    }

    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
    let fixtures = [
        ("office", "docs-brief"),
        ("calendar", "event-1"),
        ("goals", "objective"),
        ("meet", "room"),
    ];
    for (module, key) in fixtures {
        let id = row_id(branch, module, key);
        assert_eq!(id, row_id(branch, module, key), "{module}/{key} stable");
        assert_ne!(
            id,
            row_id(other_branch, module, key),
            "{module}/{key} must not leak across branches"
        );
        assert_ne!(
            id,
            row_id(branch, module, "other-key"),
            "{module}/{key} must be distinct per key"
        );
    }
}

#[test]
fn two_user_uat_fixture_writers_are_branch_scoped_and_idempotent() {
    let writers = [
        ("office", include_str!("common/office.rs")),
        ("goals", include_str!("common/workplace.rs")),
        ("calendar", include_str!("seed.rs")),
        ("meet", include_str!("common/platform.rs")),
    ];
    for (app, source) in writers {
        assert!(
            source.contains("row_id("),
            "{app} fixture must derive deterministic row ids"
        );
        assert!(
            source.contains("ON CONFLICT (id) DO NOTHING"),
            "{app} fixture must be idempotent"
        );
        assert!(
            source.contains("scope.branch_id") || source.contains("(branch"),
            "{app} fixture must bind the selected branch"
        );
    }

    let calendar = include_str!("seed.rs");
    assert!(calendar.contains("row_id(branch, \"calendar\", \"primary\")"));
    assert!(calendar.contains("row_id(branch, \"calendar\", key)"));
    assert!(calendar.contains("'private', 'busy'"));
    assert!(calendar.contains(".bind::<SqlUuid, _>(scope.user_id)"));

    let office = include_str!("common/office.rs");
    assert!(office.contains("\"drive_files\""));
    assert!(office.contains("\"drive_shares\""));
    assert!(office.contains("\"drive_starred\""));
    assert!(office.contains("recipient: \"sample-colleague@example.com\""));

    let goals = include_str!("common/workplace.rs");
    assert!(goals.contains("INSERT INTO okr_objectives"));
    assert!(goals.contains("INSERT INTO okr_key_results"));
    assert!(goals.contains("ARRAY['gb-sample']"));

    let meet = include_str!("common/platform.rs");
    assert!(meet.contains("INSERT INTO meeting_rooms"));
    assert!(meet.contains(r#"format!("SAMPLE-ROOM-{}", branch_suffix(branch))"#));
    assert!(meet.contains("INSERT INTO meet_minutes"));
    assert!(meet.contains("INSERT INTO minutes_actions"));
    assert!(meet.contains("crate::fixtures::meet::seed"));
    let automations = include_str!("common/automations.rs");
    assert!(automations.contains("crate::fixtures::automations::seed"));
    assert!(automations.contains("record("));
    let automations_fixture = include_str!("../fixtures/automations.rs");
    assert!(automations_fixture.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(automations_fixture.contains("enabled = FALSE") || automations_fixture.contains("FALSE, 900"));
    assert!(automations_fixture.contains("delivery_status"));
    assert!(!automations_fixture.contains("reqwest"));
    assert!(!automations_fixture.contains("smtp"));
    let meet_fixture = include_str!("../fixtures/meet.rs");
    assert!(meet_fixture.contains("meeting_participants"));
    assert!(meet_fixture.contains("meeting_chat_messages"));
    assert!(meet_fixture.contains("meeting_polls"));
    assert!(meet_fixture.contains("meeting_transcriptions"));
    assert!(meet_fixture.contains("meeting_recordings"));
    assert!(meet_fixture.contains("scheduled_meetings"));
    assert!(meet_fixture.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(meet_fixture.contains("metadata_only"));
    assert!(!meet_fixture.contains("reqwest"));
    assert!(!meet_fixture.contains("LiveKit"));

    let email = include_str!("../email.rs");
    assert!(email.contains("JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1"));
    assert!(email.contains(".bind::<SqlUuid, _>(SAMPLE_ORG_ID)"));
    assert!(email.contains("SAMPLE_BRANCH_ID"));
    let email_fixture = include_str!("../email_fixture.rs");
    assert!(email_fixture.contains("FIXTURE_NAMESPACE"));
    assert!(email_fixture.contains("Uuid::new_v5"));
    assert!(email_fixture.contains("{user_id}:{key}"));
    assert!(
        !include_str!("layers.rs").contains("layer!(\"mail\", Common")
            && !include_str!("layers.rs").contains("layer!(\"mail\", Overlay"),
        "mail fixture is read-only in the sample tenant; outbound mail stays blocked"
    );
    assert!(
        !include_str!("layers.rs").contains("layer!(\"chat\", Common")
            && !include_str!("layers.rs").contains("layer!(\"chat\", Overlay"),
        "chat remains a client fixture, not seeded conversation rows"
    );
}

#[test]
fn project_pack_writes_the_typed_durable_snapshot_fixture() {
    let layers = include_str!("layers.rs");
    let work = include_str!("common/work.rs");
    let store = include_str!("store.rs");
    assert!(layers.contains("\"project_snapshots\""));
    assert!(work.contains("botproject::fixture::build_demo_fixture"));
    assert!(work.contains("fixture.project.revision = 1"));
    assert!(work.contains("INSERT INTO project_snapshots"));
    assert!(work.contains("ON CONFLICT (org_id) DO NOTHING"));
    assert!(work.contains("record(\n            conn,\n            run,\n            branch,\n            \"projects\",\n            \"project_snapshots\""));
    assert!(store.contains("table == \"project_snapshots\""));
}

#[test]
fn preview_declares_fixture_counts_and_excludes_account_spend() {
    // Counts observed on a clean branch with all common fixtures enabled.
    for (name, rows) in [
        ("products", 28),
        ("people", 27),
        ("tax", 8),
        ("hr", 38),
        ("projects", 4),
        ("translation", 11),
    ] {
        assert_eq!(
            MODULES
                .iter()
                .find(|m| m.name == name)
                .map(|m| m.planned_rows),
            Some(rows),
            "{name}"
        );
    }
    for name in ["people", "hr"] {
        assert_eq!(
            MODULES
                .iter()
                .find(|m| m.name == name)
                .map(|m| m.tables.len()),
            Some(10)
        );
    }
    assert!(!MODULES
        .iter()
        .any(|m| m.tables.contains(&"translation_spend")));
    assert!(!include_str!("common/workplace.rs").contains("INSERT INTO translation_spend"));
}
