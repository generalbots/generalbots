use super::common::{compile_regex, find_root, must_all, read_repo};
use super::module_keys_sim::{app_packs, modules, row_id, run_id};
use std::collections::HashMap;

#[test]
fn branch_module_key_deterministically_tag_every_sample_row() {
    let root = find_root();
    let module_source = read_repo(&root, "botserver/crates/botsampledata/src/branch/mod.rs");
    must_all(
        &module_source,
        &[
            "Uuid::new_v5(",
            "format!(\"{MARKER}:run:{branch_id}\")",
            "format!(\"{MARKER}:{branch_id}:{module}:{key}\")",
            "Uuid::NAMESPACE_OID",
            "pub fn run_id(branch_id: Uuid)",
            "pub fn row_id(branch_id: Uuid, module: &str, key: &str)",
            "branch_id.simple().to_string()[..8]",
        ],
        "sample data ids",
    );
    let branch = "70000000-0000-0000-0000-000000000003";
    let other = "70000000-0000-0000-0000-000000000099";
    assert_eq!(run_id(branch), "0589fd50-847d-587b-9e72-271e1e84be63");
    assert_eq!(
        row_id(branch, "pos", "latte"),
        "add912f6-f31f-50ae-80b7-08dada505bd1"
    );
    assert_eq!(
        row_id(branch, "products", "latte"),
        "db923250-43d0-5d73-86a2-1305a51cafd1"
    );
    assert_ne!(
        row_id(other, "pos", "latte"),
        row_id(branch, "pos", "latte")
    );
    assert_eq!(
        row_id(branch, "pos", "latte"),
        row_id(branch, "pos", "latte")
    );
}

#[test]
fn re_running_enable_is_idempotent_and_branches_never_share_rows() {
    let root = find_root();
    let seed = read_repo(&root, "botserver/crates/botsampledata/src/branch/seed.rs");
    let store = read_repo(&root, "botserver/crates/botsampledata/src/branch/store.rs");
    let branch = "70000000-0000-0000-0000-000000000003";
    let other = "70000000-0000-0000-0000-000000000099";
    let mut first = vec![run_id(branch)];
    let mut second = vec![run_id(branch)];
    let modules = ["pos", "products", "people", "calendar", "tickets", "billing"];
    let keys = [
        "latte",
        "order-1",
        "customer-1",
        "event-1",
        "ticket-1",
        "invoice-1",
    ];
    for module in modules {
        for key in keys {
            first.push(row_id(branch, module, key));
            second.push(row_id(branch, module, key));
        }
    }
    assert_eq!(first, second);
    let others = keys
        .iter()
        .map(|key| row_id(other, "pos", key))
        .collect::<Vec<_>>();
    for id in &first[1..] {
        assert!(!others.contains(id));
    }
    assert_ne!(run_id(other), run_id(branch));
    assert!(seed.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(store.contains("ON CONFLICT (marker, branch_id) DO UPDATE"));
}

#[test]
fn inventory_names_every_app_and_blocks_every_outbound_surface() {
    let root = find_root();
    let inventory = read_repo(
        &root,
        "botserver/crates/botsampledata/src/branch/inventory.rs",
    );
    let packs = app_packs(&inventory);
    assert!(packs.len() > 60);
    for (index, pack) in packs.iter().enumerate() {
        assert!(
            packs.iter().position(|p| p.app == pack.app) == Some(index)
                && packs.iter().rposition(|p| p.app == pack.app) == Some(index),
            "{} appears once",
            pack.app
        );
    }
    for app in ["pos", "products", "people", "xrm", "calendar", "tickets", "billing"] {
        assert!(packs.iter().any(|p| p.app == app), "inventory includes {app}");
    }
    for app in ["mail", "campaigns", "store"] {
        let pack = match packs.iter().find(|p| p.app == app) {
            Some(pack) => pack,
            None => {
                assert!(false, "{app} is inventoried");
                continue;
            }
        };
        assert_eq!(pack.status, "Blocked", "{app} is blocked");
        assert_eq!(pack.module, "", "{app} has no module");
    }
    let automations = match packs.iter().find(|p| p.app == "automations") {
        Some(pack) => pack,
        None => {
            assert!(false, "automations is inventoried");
            return;
        }
    };
    assert_eq!(automations.status, "Supported", "automations has an inactive fixture pack");
    assert_eq!(automations.module, "automations", "automations names its module");
    for pack in &packs {
        if pack.status == "Supported" {
            assert!(!pack.module.is_empty(), "{} names its pack", pack.app);
        } else {
            assert_eq!(pack.module, "", "{} cannot claim a pack", pack.app);
        }
    }
}

#[test]
fn supported_packs_map_back_to_modules_and_unsupported_do_not() {
    let root = find_root();
    let inventory = read_repo(
        &root,
        "botserver/crates/botsampledata/src/branch/inventory.rs",
    );
    let mods = modules(&inventory);
    let packs = app_packs(&inventory);
    let table_re = compile_regex(r"^[a-z0-9_]+$");
    let mut owners: HashMap<String, String> = HashMap::new();
    for module in &mods {
        assert!(!module.name.is_empty());
        assert!(module.planned > 0, "{} previews a nonzero plan", module.name);
        assert!(!module.apps.is_empty(), "{} names an app", module.name);
        for table in &module.tables {
            assert!(table_re.is_match(table), "safe table {table}");
            assert!(owners.insert(table.clone(), module.name.clone()).is_none());
        }
        for app in &module.apps {
            let pack = match packs.iter().find(|p| p.app == *app) {
                Some(pack) => pack,
                None => {
                    assert!(false, "{} names inventoried app {app}", module.name);
                    continue;
                }
            };
            assert_eq!(pack.module, module.name);
            assert_eq!(pack.status, "Supported", "{app} is supported");
        }
    }
    for pack in packs.iter().filter(|p| p.status != "Supported") {
        assert!(
            !mods.iter().any(|m| m.apps.contains(&pack.app)),
            "{} must not be claimed by a seed pack",
            pack.app
        );
    }
    let pos = match mods.iter().find(|m| m.name == "pos") {
        Some(module) => module,
        None => {
            assert!(false, "pos module");
            return;
        }
    };
    let products = match mods.iter().find(|m| m.name == "products") {
        Some(module) => module,
        None => {
            assert!(false, "products module");
            return;
        }
    };
    assert!(pos.apps.contains(&"pos".to_string()));
    assert!(pos.tables.contains(&"pos_products".to_string()));
    assert!(pos.tables.contains(&"pos_orders".to_string()));
    assert!(products.tables.contains(&"product_prices".to_string()));
    assert!(products.tables.contains(&"product_stock".to_string()));
}

#[test]
fn pos_pack_includes_products_prices_stock_customers_orders_and_return() {
    let root = find_root();
    let seed = read_repo(&root, "botserver/crates/botsampledata/src/branch/seed.rs");
    assert!(compile_regex(r#""latte",\s*"LATTE",\s*"Sample Latte",\s*4\.50_f64,\s*40_i64"#)
        .is_match(&seed));
    assert!(seed.contains("\"croissant\"") && seed.contains("\"beans\""));
    assert!(seed.contains("sample-cash"));
    assert!(seed.contains("'returned'") && seed.contains("sample-return"));
    assert!(seed.contains("-4.50"));
    must_all(
        &seed,
        &[
            "INSERT INTO pos_orders",
            "INSERT INTO product_prices",
            "INSERT INTO product_stock",
            "INSERT INTO xrm_contacts",
            "ana.sample@example.com",
        ],
        "seed inserts",
    );
    assert!(compile_regex(r#""customer-1",\s*"Ana""#)
        .is_match(&seed));
}

#[test]
fn every_seed_insert_is_idempotent_and_registered_in_ledger() {
    let root = find_root();
    let seed = read_repo(&root, "botserver/crates/botsampledata/src/branch/seed.rs");
    let store = read_repo(&root, "botserver/crates/botsampledata/src/branch/store.rs");
    let migration = read_repo(
        &root,
        "botserver/migrations/6.9.42-sample-data-registry/up.sql",
    );
    let re = compile_regex(r#""INSERT INTO (\w+)[\s\S]*?""#);
    let inserts = re.captures_iter(&seed).collect::<Vec<_>>();
    assert_eq!(inserts.len(), 14, "all seed inserts are accounted for");
    for caps in &inserts {
        let sql = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        assert!(sql.contains("ON CONFLICT"), "insert is idempotent");
    }
    let ledger_calls = seed.matches("super::store::record_object(").count();
    assert_eq!(ledger_calls, inserts.len());
    must_all(
        &migration,
        &[
            "CREATE TABLE IF NOT EXISTS sample_data_runs",
            "UNIQUE (marker, branch_id)",
            "CREATE TABLE IF NOT EXISTS sample_data_objects",
            "seed_run UUID NOT NULL",
            "branch_id UUID NOT NULL",
            "module TEXT NOT NULL",
            "table_name TEXT NOT NULL",
            "row_id UUID NOT NULL",
            "row_hash TEXT",
            "UNIQUE (table_name, row_id)",
        ],
        "sample data migration",
    );
    must_all(
        &store,
        &[
            "INSERT INTO sample_data_objects",
            "ON CONFLICT (table_name, row_id) DO NOTHING",
            "SELECT md5(to_jsonb(t)::text) AS hash",
        ],
        "sample data store",
    );
}

#[test]
fn disable_removes_only_branch_rows_and_reports_conflicts() {
    let root = find_root();
    let store = read_repo(&root, "botserver/crates/botsampledata/src/branch/store.rs");
    let cli = read_repo(&root, "botserver/crates/botsampledata/src/branch/cli.rs");
    let select_re = compile_regex(
        r"sample_data_objects[\s\S]{0,160}WHERE marker = \$1 AND branch_id = \$2",
    );
    assert!(select_re.is_match(&store));
    must_all(
        &store,
        &[
            "ledger.sort_by_key(|row| table_rank(&row.table_name))",
            "fn table_rank(table: &str) -> u8",
            "\"product_prices\" | \"product_stock\" | \"product_variations\" => 0",
            "!force && entry.row_hash.as_deref() != Some(hash.as_str())",
            "skipped.push(format!(\"edited: {}/{}\"",
            "fn delete_row(conn: &mut PgConnection, table: &str, row_id: Uuid)",
            "DELETE FROM {table} WHERE id = $1",
            "fn safe_table(name: &str)",
            "let status = if skipped.is_empty()",
            "\"disabled_with_conflicts\"",
            "DELETE FROM sample_data_objects WHERE id = $1",
        ],
        "sample data cleanup",
    );
    let referenced = compile_regex(r#"skipped\.push\(format!\([\s\S]{0,90}"referenced:"#);
    assert!(referenced.is_match(&store));
    assert!(cli.contains("--force"));
    assert_eq!(store.matches("DELETE FROM").count(), 2);
}

#[test]
fn preview_counts_dependencies_enable_requires_yes_status_audits_actor() {
    let root = find_root();
    let cli = read_repo(&root, "botserver/crates/botsampledata/src/branch/cli.rs");
    let module_source = read_repo(&root, "botserver/crates/botsampledata/src/branch/mod.rs");
    let main_body = read_repo(&root, "botserver/src/main_body.rs");
    for command in ["preview", "enable", "disable", "status"] {
        let pattern = format!("\"{command}\" =>");
        assert!(cli.contains(&pattern), "CLI command {command}");
    }
    must_all(
        &cli,
        &[
            "--branch needs a UUID",
            "Uuid::parse_str(value)",
            "if !options.yes",
            "Refusing to seed branch",
            "module.planned_rows",
            "module.tables.join(\", \")",
            "Unsupported apps are listed, not silently ignored",
            "PackStatus::Blocked",
            "PackStatus::Unsupported",
            "--actor",
            "\"cli\".to_string()",
            "enabled_by: {}",
            "disabled_by: {actor}",
            "banner: {}",
        ],
        "sample data CLI",
    );
    must_all(
        &module_source,
        &["pub const BANNER", "DEMO DATA: rows are tagged gb-sample"],
        "demo banner",
    );
    assert!(main_body.contains("botsampledata::branch::cli::run"));
    assert!(main_body.contains("#[cfg(feature = \"sampledata\")]"));
}
