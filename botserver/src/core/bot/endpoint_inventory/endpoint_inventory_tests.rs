//! Contract guard for the endpoint inventory (#2546).
//!
//! `api.find` advertises every route in `endpoint_inventory` plus the source
//! file that registers it. Nothing used to check either claim, so a module
//! split or a copy-pasted entry could rot the catalogue invisibly and the model
//! would keep being told about routes it cannot call.

use super::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Every entry that names a source file must still resolve to one.
#[test]
fn documented_source_files_still_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut broken = Vec::new();
    for endpoint in all_routes() {
        let Some(pointer) = source_pointer(endpoint.summary) else {
            continue;
        };
        if !resolves(root, pointer) {
            broken.push(format!(
                "{} {} -> {}",
                endpoint.method, endpoint.path, pointer
            ));
        }
    }
    assert!(
        broken.is_empty(),
        "{} documented endpoint(s) point at a source file that no longer exists:\n{}",
        broken.len(),
        broken.join("\n")
    );
}

/// `registered in crates/x/src/y.rs;` → `crates/x/src/y.rs`
fn source_pointer(summary: &str) -> Option<&str> {
    let rest = summary.split("registered in ").nth(1)?;
    let token = rest.split_whitespace().next()?;
    let cleaned = token.trim_end_matches([';', ',', '.']);
    cleaned.ends_with(".rs").then_some(cleaned)
}

/// A split module keeps the old pointer valid through its `mod.rs`.
fn resolves(root: &Path, pointer: &str) -> bool {
    let direct = root.join(pointer);
    if direct.exists() {
        return true;
    }
    let stem = PathBuf::from(pointer);
    match (stem.parent(), stem.file_stem()) {
        (Some(parent), Some(name)) => {
            let mut dir_module = parent.to_path_buf();
            dir_module.push(name);
            dir_module.push("mod.rs");
            root.join(dir_module).exists()
        }
        _ => false,
    }
}

/// Two entries for one method+path would make `api.find` contradictory and the
/// router ambiguous, so the catalogue must stay unique.
#[test]
fn no_duplicate_method_and_path() {
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    let mut duplicates = Vec::new();
    for endpoint in all_routes() {
        if !seen.insert((endpoint.method, endpoint.path)) {
            duplicates.push(format!("{} {}", endpoint.method, endpoint.path));
        }
    }
    assert!(
        duplicates.is_empty(),
        "duplicate endpoint(s) advertised to the LLM:\n{}",
        duplicates.join("\n")
    );
}

/// A path the LLM is told exists must look like a mounted route.
#[test]
fn every_path_is_absolute_and_every_method_is_known() {
    const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];
    for endpoint in all_routes() {
        assert!(
            endpoint.path.starts_with('/'),
            "{} is not an absolute path",
            endpoint.path
        );
        assert!(
            METHODS.contains(&endpoint.method),
            "{} {} uses an unknown method",
            endpoint.method,
            endpoint.path
        );
    }
}

/// #2906 — all four provider-CRUD routes are admin_guard-ed where they are
/// mounted, but only the two read-only catalog GETs were inventoried. Without
/// these rows the state-changing admin surface is invisible to auditors and to
/// `api.find`. Assert presence (one entry per method/path) and that every entry
/// carries the admin-only classification in its summary.
#[test]
fn provider_crud_routes_are_inventoried_and_admin_only() {
    const EXPECTED: &[(&str, &str)] = &[
        ("GET", "/api/apps/integrations/providers"),
        ("POST", "/api/apps/integrations/providers"),
        ("PUT", "/api/apps/integrations/providers/:id"),
        ("DELETE", "/api/apps/integrations/providers/:id"),
    ];
    for (method, path) in EXPECTED {
        let matches: Vec<_> = all_routes()
            .filter(|e| e.method == *method && e.path == *path)
            .collect();
        assert_eq!(
            matches.len(),
            1,
            "{method} {path} must appear exactly once in the inventory"
        );
        assert!(
            matches[0].summary.contains("admin-only"),
            "{method} {path} must be marked admin-only, got: {}",
            matches[0].summary
        );
    }
}

/// #3329 — `api.find` advertises the inventory to the model, so a retired
/// `/api/crm/*` tombstone must never be catalogued: every call would answer
/// `410 Gone`. Campaigns and lists ship under `/api/xrm/*`; tickets is its own
/// app on `/api/tickets` and never had an XRM prefix.
#[test]
fn inventory_advertises_only_canonical_campaign_list_and_ticket_routes() {
    let retired: Vec<String> = all_routes()
        .filter(|endpoint| endpoint.path.starts_with("/api/crm"))
        .map(|endpoint| format!("{} {}", endpoint.method, endpoint.path))
        .collect();
    assert!(
        retired.is_empty(),
        "the retired /api/crm prefix must not be advertised:\n{}",
        retired.join("\n")
    );

    for canonical in ["/api/xrm/campaigns", "/api/xrm/lists", "/api/tickets"] {
        assert_eq!(
            all_routes()
                .filter(|endpoint| endpoint.method == "GET" && endpoint.path == canonical)
                .count(),
            1,
            "GET {canonical} must be advertised exactly once"
        );
    }
}

/// #3329 — the inventory can only be honest if the advertised campaign and
/// list routes are mounted. Read the marketing router so a rename cannot leave
/// a catalog entry pointing at a path nothing registers.
#[test]
fn canonical_campaign_and_list_routes_are_registered() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let routes = root.join("crates/botmarketing/src/routes.rs");
    let text = std::fs::read_to_string(&routes)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", routes.display()));
    for expected in [".route(\"/api/xrm/campaigns\"", ".route(\"/api/xrm/lists\""] {
        assert!(
            text.contains(expected),
            "{} must register {expected}",
            routes.display()
        );
    }
    assert!(
        !text.contains(".route(\"/api/crm"),
        "{} must not mount a retired /api/crm route",
        routes.display()
    );
}
