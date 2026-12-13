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
    for blocked in ["mail", "campaigns", "automations", "store"] {
        let pack = APP_INVENTORY
            .iter()
            .find(|pack| pack.app == blocked)
            .unwrap_or_else(|| panic!("inventory misses blocked app {blocked}"));
        assert_eq!(pack.status, PackStatus::Blocked);
    }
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
