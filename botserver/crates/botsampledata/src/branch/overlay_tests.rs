//! Offline guards for the every-app layer taxonomy, the ten UAT vertical
//! overlays and the common app pack writers (#4662).

use super::*;
use std::collections::BTreeSet;
use uuid::Uuid;

const COMMON_FILES: &[&str] = &[
    include_str!("common/collab.rs"),
    include_str!("common/automations.rs"),
    include_str!("common/office.rs"),
    include_str!("common/analytics.rs"),
    include_str!("common/business.rs"),
    include_str!("common/business_extra.rs"),
    include_str!("common/work.rs"),
    include_str!("common/workplace.rs"),
    include_str!("common/platform.rs"),
    include_str!("common/extras.rs"),
];

#[test]
fn every_registry_app_has_one_explicit_layer_classification() {
    let mut apps = BTreeSet::new();
    for pack in APP_INVENTORY {
        assert!(apps.insert(pack.app), "duplicate inventory app {}", pack.app);
        let entry = classification_for(pack.app)
            .unwrap_or_else(|| panic!("{} has no layer classification", pack.app));
        match entry.layer {
            PackLayer::Blocked => {
                assert_eq!(pack.status, PackStatus::Blocked);
                assert_eq!(entry.module, "");
                assert!(entry.tables.is_empty());
            }
            PackLayer::ClientFixture => {
                assert_eq!(pack.status, PackStatus::Unsupported);
                assert_eq!(entry.module, "");
                assert!(entry.tables.is_empty());
            }
            PackLayer::Common | PackLayer::Overlay => {
                assert_eq!(pack.status, PackStatus::Supported);
                assert_eq!(entry.module, pack.module);
                let module = module_for(pack.app)
                    .unwrap_or_else(|| panic!("{} has no module", pack.app));
                assert_eq!(module.name, entry.module);
                assert_eq!(module.tables, entry.tables);
            }
        }
    }
    let mut classified = BTreeSet::new();
    for entry in APP_LAYERS {
        assert!(
            classified.insert(entry.app),
            "duplicate classification {}",
            entry.app
        );
        assert!(
            apps.contains(entry.app),
            "classification names unknown app {}",
            entry.app
        );
        assert!(!entry.reason.is_empty(), "{} has no reason", entry.app);
    }
    assert_eq!(classified.len(), APP_INVENTORY.len());
    for required in [
        "about", "automations", "docs", "drive", "integrations", "kyc", "mail", "memory",
        "monitoring", "sheet", "slides", "store", "tasks", "vault", "vision", "xrm",
    ] {
        assert!(apps.contains(required), "inventory misses {required}");
    }
}

#[test]
fn sample_inventory_covers_every_suite_registry_app() {
    // Keep the sample-data inventory in step with the suite's canonical app
    // registry. The inventory/classification checks above only compare the two
    // sample-data lists, so a newly registered UI app could otherwise be
    // missing from both and escape those guards.
    let registry = include_str!("../../../../../botui/ui/suite/js/window-manager/01_registry.js");
    let (_, entries) = registry
        .split_once("const APPS_REGISTRY = [")
        .expect("suite registry");
    let (entries, _) = entries.split_once("];").expect("end of suite registry");
    let mut registry_apps = BTreeSet::new();
    for line in entries.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let (app, _) = line
            .strip_prefix("{ id: \"")
            .and_then(|entry| entry.split_once('"'))
            .expect("unrecognized suite registry entry");
        assert!(registry_apps.insert(app), "duplicate suite app {app}");
    }
    assert!(
        !registry_apps.is_empty(),
        "no suite registry entries parsed"
    );
    // Tenant templates have a separate blocked classification even though
    // they are not a standalone launcher in the Suite registry.
    assert_eq!(
        classification_for("templates").unwrap().layer,
        PackLayer::Blocked
    );
    registry_apps.insert("templates");
    let inventory_apps: BTreeSet<&str> = APP_INVENTORY.iter().map(|pack| pack.app).collect();
    assert_eq!(
        registry_apps, inventory_apps,
        "suite registry and sample inventory diverged"
    );
}

#[test]
fn ten_uat_vertical_overlays_compose_over_common_modules_only() {
    let names: Vec<&str> = OVERLAYS.iter().map(|overlay| overlay.name).collect();
    assert_eq!(
        names,
        vec![
            "documents",
            "spreadsheets",
            "presentations",
            "canvas-design",
            "data-database",
            "media",
            "personal-productivity",
            "research-news",
            "code-automation",
            "business",
        ],
        "the ten UAT verticals are the only overlays; no eleventh vertical"
    );
    let mut ledger_modules = BTreeSet::new();
    let mut overlay_tables = BTreeSet::new();
    let mut common_table_owner = std::collections::BTreeMap::new();
    for module in MODULES {
        assert!(
            !module.name.starts_with("overlay:"),
            "common module {} must not reference a vertical",
            module.name
        );
        for table in module.tables {
            assert!(
                common_table_owner.insert(*table, module.name).is_none(),
                "duplicate table ownership for {table}"
            );
        }
    }
    for overlay in OVERLAYS {
        assert!(overlay.planned_rows > 0, "{} plans no rows", overlay.name);
        assert!(
            ledger_modules.insert(overlay.ledger_module),
            "duplicate overlay ledger module {}",
            overlay.ledger_module
        );
        assert!(
            overlay.ledger_module.starts_with("overlay:"),
            "{} is not tagged as overlay",
            overlay.name
        );
        assert!(!overlay.apps.is_empty(), "{} names no apps", overlay.name);
        assert!(!overlay.tables.is_empty(), "{} names no tables", overlay.name);
        assert!(!overlay.common_modules.is_empty());
        for app in overlay.apps {
            assert!(
                classification_for(app).is_some(),
                "overlay {} names unknown app {app}",
                overlay.name
            );
            if let Some(entry) = classification_for(app) {
                assert_ne!(
                    entry.layer,
                    PackLayer::Blocked,
                    "overlay {} must not name blocked app {app}",
                    overlay.name
                );
                if entry.layer == PackLayer::Overlay {
                    assert!(
                        OVERLAYS.iter().any(|other| other.apps.contains(app)),
                        "overlay-layer app {app} is not in any vertical"
                    );
                }
            }
        }
        for table in overlay.tables {
            assert!(
                overlay_tables.insert(*table),
                "table {table} is written by two vertical overlays"
            );
            let owner = common_table_owner
                .get(*table)
                .unwrap_or_else(|| panic!("overlay table {table} is not common-owned"));
            assert!(
                overlay.common_modules.contains(owner),
                "overlay {} writes {table} without composing over {owner}",
                overlay.name
            );
        }
        for module in overlay.common_modules {
            assert!(
                MODULES.iter().any(|entry| entry.name == *module),
                "overlay {} names unknown common module {module}",
                overlay.name
            );
        }
    }
    assert_eq!(OVERLAYS.len(), 10);
}

#[test]
fn products_pack_uses_the_canonical_catalog_fixture() {
    let common = include_str!("common/mod.rs");
    let layers = include_str!("layers.rs");

    assert!(
        common.contains("botproducts::fixtures::scoped_sample_catalog"),
        "the branch pack must use the Products fixture rather than a second catalog"
    );
    for table in ["services", "price_lists", "price_list_items"] {
        assert!(
            layers.contains(&format!("\"{table}\"")),
            "Products pack must declare {table} as an owned table"
        );
    }
}

#[test]
fn overlay_layer_apps_participate_in_a_vertical() {
    let overlay_apps: Vec<&str> = OVERLAYS
        .iter()
        .flat_map(|overlay| overlay.apps.iter().copied())
        .collect();
    for entry in APP_LAYERS {
        if entry.layer == PackLayer::Overlay {
            assert!(
                overlay_apps.contains(&entry.app),
                "overlay-classified app {} is absent from every vertical",
                entry.app
            );
        }
    }
    let layer_count = APP_LAYERS
        .iter()
        .filter(|entry| entry.layer == PackLayer::Overlay)
        .count();
    assert!(layer_count > 0, "at least one app uses the overlay layer");
}

#[test]
fn overlays_reuse_shared_writers_and_disable_only_their_ledger_rows() {
    let overlay_source = include_str!("overlays.rs");
    assert!(
        !overlay_source.contains("INSERT INTO"),
        "vertical overlays must not re-implement app seed writers"
    );
    assert!(overlay_source.contains("common::atomic"));
    assert!(overlay_source.contains("store::purge_module"));
    assert!(overlay_source.contains("overlay.ledger_module"));
    for entry in [
        "common::office::seed_documents_delta",
        "common::office::seed_spreadsheets_delta",
        "common::office::seed_presentations_delta",
        "common::platform::seed_canvas_delta",
        "common::analytics::seed_database_delta",
        "common::platform::seed_media_delta",
        "common::work::seed_tasks_delta",
        "common::business_extra::seed_research_delta",
        "common::work::seed_projects_delta",
        "common::extras::seed_business_delta",
    ] {
        assert!(overlay_source.contains(entry), "missing shared writer {entry}");
    }
    for overlay in OVERLAYS {
        assert_eq!(
            row_id(SAMPLE_BRANCH_ID, overlay.ledger_module, overlay.name),
            row_id(SAMPLE_BRANCH_ID, overlay.ledger_module, overlay.name)
        );
        assert_ne!(
            row_id(SAMPLE_BRANCH_ID, overlay.ledger_module, overlay.name),
            row_id(SAMPLE_BRANCH_ID, "office", overlay.name)
        );
        assert_ne!(
            row_id(SAMPLE_BRANCH_ID, overlay.ledger_module, overlay.name),
            row_id(
                Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099),
                overlay.ledger_module,
                overlay.name
            )
        );
    }
}

#[test]
fn common_pack_writes_are_idempotent_ledgered_atomic_and_offline() {
    let seed = include_str!("seed.rs");
    let common_mod = include_str!("common/mod.rs");
    for module in MODULES {
        let is_legacy = ["pos", "products", "people", "calendar", "tickets", "billing"]
            .contains(&module.name);
        let source = if is_legacy { seed } else { common_mod };
        assert!(
            source.contains(&format!("\"{}\"", module.name)),
            "module {} has no seed dispatch",
            module.name
        );
    }
    assert!(common_mod.contains("conn.transaction::<usize, AtomicError, _>"));
    assert!(common_mod.contains("task(conn).map_err(AtomicError)"));
    assert!(!common_mod.contains("sql_query(\"SAVEPOINT"));
    for source in COMMON_FILES {
        assert!(source.contains("ON CONFLICT (id) DO NOTHING"));
        assert!(source.contains("record("));
        for forbidden in [
            "unwrap(",
            "expect(",
            "panic!(",
            "todo!(",
            "unimplemented!(",
            "reqwest",
            "smtp",
            "std::process",
            "Command::new",
            "http://",
            "https://",
        ] {
            assert!(
                !source.contains(forbidden),
                "common pack source must not contain {forbidden}"
            );
        }
    }
}

#[test]
fn vertical_overlay_labels_are_localized_for_ten_locales() {
    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let mut english = BTreeSet::new();
    for overlay in OVERLAYS {
        assert!(english.insert(overlay.label.en), "duplicate label");
        assert!(overlay.label_key.starts_with("sample-overlay-"));
        for locale in locales {
            let label = overlay.label.for_locale(locale);
            assert!(
                !label.trim().is_empty(),
                "overlay {} has an empty label for {locale}",
                overlay.name
            );
        }
    }
    let catalogs = [
        include_str!("../../../../../botlib/locales/en/sample.ftl"),
        include_str!("../../../../../botlib/locales/it/sample.ftl"),
        include_str!("../../../../../botlib/locales/ru/sample.ftl"),
        include_str!("../../../../../botlib/locales/pt-BR/sample.ftl"),
        include_str!("../../../../../botlib/locales/es/sample.ftl"),
        include_str!("../../../../../botlib/locales/fr/sample.ftl"),
        include_str!("../../../../../botlib/locales/de/sample.ftl"),
        include_str!("../../../../../botlib/locales/ja/sample.ftl"),
        include_str!("../../../../../botlib/locales/ko/sample.ftl"),
        include_str!("../../../../../botlib/locales/zh-CN/sample.ftl"),
    ];
    for overlay in OVERLAYS {
        for catalog in catalogs {
            let key = format!("{} = ", overlay.label_key);
            assert!(
                catalog.lines().any(|line| line.starts_with(&key)),
                "locale catalog is missing {}",
                overlay.label_key
            );
        }
    }
    let documents = overlay_for("documents").unwrap_or_else(|| panic!("documents overlay"));
    assert_ne!(documents.label.for_locale("en"), documents.label.for_locale("pt-BR"));
    assert_ne!(documents.label.for_locale("en"), documents.label.for_locale("zh-CN"));
    assert_eq!(documents.label.for_locale("pt"), documents.label.pt_br);
    assert_eq!(documents.label.for_locale("zh"), documents.label.zh_cn);
    assert_eq!(documents.label.for_locale("unknown"), documents.label.en);
}

#[test]
fn sample_docs_counts_match_the_common_inventory_and_overlay_plan() {
    let common_rows: usize = MODULES.iter().map(|module| module.planned_rows).sum();
    let overlay_rows: usize = OVERLAYS.iter().map(|overlay| overlay.planned_rows).sum();
    assert_eq!(MODULES.len(), 35, "common module count");
    assert_eq!(common_rows, 330, "common planned rows");
    assert_eq!(OVERLAYS.len(), 10, "vertical overlay count");
    assert_eq!(overlay_rows, 10, "overlay planned rows");
    let total = common_rows + overlay_rows;
    let sample = include_str!("../../../../../botbook/src/07-user-interface/apps/sample.md");
    let uat = include_str!("../../../../../UAT.md");
    assert!(sample.contains(&format!(
        "registers {common_rows} records across\n{} modules",
        MODULES.len()
    )));
    assert!(sample.contains(&format!("total to {total}")));
    assert!(sample.contains(&format!("leaves {}", total - 1)));
    assert!(uat.contains(&format!(
        "Expect {common_rows} common entries in {} modules",
        MODULES.len()
    )));
    assert!(uat.contains(&format!("({total} total)")));
    assert!(uat.contains(&format!("all {} counts", MODULES.len() + OVERLAYS.len())));
}

#[test]
fn boot_lists_seed_never_reactivates_a_disabled_sample_run() {
    let source = include_str!("mod.rs");
    assert!(source.contains("demo.branch_id != SAMPLE_BRANCH_ID"));
    assert!(source.contains("ON CONFLICT (marker, branch_id) DO NOTHING"));
    assert!(source.contains("status = 'enabled' FOR UPDATE"));
    assert!(!source.contains("DO UPDATE SET \\\n             status = 'enabled'"));
}
