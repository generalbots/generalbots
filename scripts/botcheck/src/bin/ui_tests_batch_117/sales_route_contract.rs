use super::support::{forbid_text, repo_root, require_text};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const RETIRED: &str = "/api/sales";
const CANONICAL_PREFIX: &str = "/api/xrm/";
const TOMBSTONE: &str = "botserver/crates/botxrm/src/routes_sales.rs";
const RBAC_ADMIN: &str =
    "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs";
const RBAC_TYPES: &str = "botserver/crates/botsecurity-auth/src/rbac_middleware/types.rs";
const PUBLIC_ROUTES: &str =
    "botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs";
const SERVER_LAYERS: &str = "botserver/src/main_module/server/server_layers.rs";

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|window| window == needle)
}

fn walk(dir: &Path, own_wrapper: &Path, hits: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "target" || name == "node_modules" || name == ".git" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            walk(&path, own_wrapper, hits);
            continue;
        }
        if path == own_wrapper {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if contains_bytes(&bytes, RETIRED.as_bytes()) {
            hits.push(path.display().to_string());
        }
    }
}

#[test]
fn tombstone_answers_410_gone_with_canonical_hint() {
    let tombstone = super::support::read(TOMBSTONE);
    require_text(&tombstone, "StatusCode::GONE", "no StatusCode::GONE");
    require_text(&tombstone, "\"status\": 410", "no 410 status field in gone body");
    require_text(
        &tombstone,
        "\"canonical\": canonical",
        "gone body omits canonical hint",
    );
    require_text(
        &tombstone,
        "\"message\": format!",
        "gone body omits migration message",
    );
}

#[test]
fn all_seven_retired_paths_are_mounted_as_tombstones() {
    let tombstone = super::support::read(TOMBSTONE);
    let handler_re = match Regex::new(
        r#"gone_handler!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*,\s*"([^"]+)"\s*\)"#,
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "handler regex: {error}");
            return;
        }
    };
    let mut handlers: BTreeMap<String, String> = BTreeMap::new();
    for caps in handler_re.captures_iter(&tombstone) {
        let name = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let canonical = match caps.get(2) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        handlers.insert(name, canonical);
    }

    let route_re = match Regex::new(
        r#"\.route\(\s*"(/api/sales/[^"]+)"\s*,\s*any\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)"#,
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "route regex: {error}");
            return;
        }
    };
    let mut mounted: Vec<String> = Vec::new();
    for caps in route_re.captures_iter(&tombstone) {
        let path = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let handler = match caps.get(2) {
            Some(value) => value.as_str(),
            None => continue,
        };
        let canonical = match handlers.get(handler) {
            Some(value) => value,
            None => {
                assert!(false, "route {path} has no gone_handler! canonical");
                continue;
            }
        };
        assert!(
            canonical.starts_with(CANONICAL_PREFIX),
            "retired {path} maps outside {CANONICAL_PREFIX}: {canonical}"
        );
        mounted.push(path);
    }
    assert_eq!(mounted.len(), 7, "expected 7 tombstones, found {}", mounted.len());
    let unique: BTreeSet<&String> = mounted.iter().collect();
    assert_eq!(
        unique.len(),
        7,
        "duplicate retired paths in routes_sales.rs"
    );
}

#[test]
fn rbac_keeps_retired_prefix_permitted() {
    let rbac = super::support::read(RBAC_ADMIN);
    let rbac_types = super::support::read(RBAC_TYPES);
    require_text(
        &rbac_types,
        "default_deny: true",
        "RBAC default_deny changed - recheck this guard",
    );
    for method in ["GET", "POST", "PUT", "DELETE"] {
        let expected = format!(
            "RoutePermission::new(\"/api/sales/**\", \"{method}\""
        );
        require_text(&rbac, &expected, "missing RBAC permission");
    }
    require_text(
        &rbac,
        "default_deny would turn the migration",
        "the #2540 rationale comment for the retired prefix was lost",
    );
}

#[test]
fn auth_middleware_wraps_whole_app_and_prefix_stays_authenticated() {
    let server_layers = super::support::read(SERVER_LAYERS);
    require_text(
        &server_layers,
        "auth_middleware_with_providers",
        "global auth middleware no longer applied in server_layers.rs",
    );
    let public_routes = super::support::read(PUBLIC_ROUTES);
    forbid_text(
        &public_routes,
        RETIRED,
        "retired prefix was made anonymous - that would weaken auth",
    );
}

#[test]
fn no_first_party_suite_ui_references_retired_prefix() {
    let root = repo_root();
    let ui = root.join("botui/ui");
    let own_wrapper = root.join("botui/ui/suite/tests/webtest-sales-route-contract.js");
    let mut hits: Vec<String> = Vec::new();
    walk(&ui, &own_wrapper, &mut hits);
    assert!(hits.is_empty(), "first-party references: {}", hits.join(", "));
}
