//! Port of botui/ui/suite/tests/webtest-route-contract/10_observe_surface.js.

use super::route_harness::{
    canonical, declared_gaps, inventory, inventory_files, route_registrations, rust_files,
    CATALOG_MOD, FIND_API,
};
use super::support::{count_matches, read, require_match, require_text};
use regex::Regex;
use std::collections::BTreeSet;

// The JS test pinned an absolute snapshot (5,138 files / 2,521 .route( calls /
// 9 .nest( calls / 232 router files). The tree has grown since; these floors
// keep the regression guard without breaking on every added router file.
#[test]
fn surface_counts_cover_router_sources() {
    let files = rust_files();
    let mut route_calls = 0usize;
    let mut nest_calls = 0usize;
    let mut route_files = 0usize;
    for rel in &files {
        let text = read(rel);
        route_calls += count_matches(&text, ".route(");
        nest_calls += count_matches(&text, ".nest(");
        if text.contains(".route(") {
            route_files += 1;
        }
    }
    assert!(files.len() >= 5138, "shipped router .rs file count: {}", files.len());
    assert!(route_calls >= 2521, "raw .route( call count: {route_calls}");
    assert!(nest_calls >= 9, "raw .nest( call count: {nest_calls}");
    assert!(route_files >= 232, "files containing .route(: {route_files}");
}

#[test]
fn parsed_registrations_cover_unique_method_path_pairs() {
    let registrations = route_registrations();
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    for registration in registrations {
        keys.insert(format!(
            "{} {}",
            registration.method,
            canonical(&registration.path)
        ));
        sources.insert(registration.source.clone());
    }
    assert!(
        registrations.len() >= 2876,
        "parsed registration count: {}",
        registrations.len()
    );
    assert!(
        keys.len() >= 2842,
        "unique method+path count: {}",
        keys.len()
    );
    assert!(!sources.is_empty(), "registrations have owning files");
}

#[test]
fn inventory_files_advertise_unique_api_endpoints() {
    let files = inventory_files();
    let entries = inventory();
    let keys: BTreeSet<String> = entries
        .iter()
        .map(|entry| format!("{} {}", entry.method, canonical(&entry.path)))
        .collect();
    assert!(
        files.len() >= 16,
        "inventory source file count: {}",
        files.len()
    );
    assert!(
        entries.len() >= 1352,
        "ApiEndpoint literal count: {}",
        entries.len()
    );
    assert_eq!(
        keys.len(),
        entries.len(),
        "unique catalog method+path count"
    );
}

#[test]
fn catalog_declares_owned_not_implemented_gaps() {
    let text = read(CATALOG_MOD);
    let marker = "NOT_IMPLEMENTED_ENDPOINTS: &[(&str, &str, &str)]";
    let marker_at = match text.find(marker) {
        Some(at) => at,
        None => {
            assert!(false, "declared-gap constant missing from api_catalog/mod.rs");
            return;
        }
    };
    let end = match text.get(marker_at..).and_then(|tail| tail.find("];")) {
        Some(at) => marker_at + at + 2,
        None => text.len(),
    };
    let block = match text.get(marker_at..end) {
        Some(value) => value,
        None => "",
    };
    let string_rx = match Regex::new(r#""([^"]*)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad quoted string regex: {error}");
            return;
        }
    };
    let strings = string_rx.find_iter(block).count();
    assert_eq!(strings % 3, 0, "declared gap triples");
    assert_eq!(strings / 3, 11, "declared gap count");
    assert_eq!(declared_gaps().len(), 11, "declared gaps parse to 11 owners");
}

#[test]
fn status_field_and_availability_filter_are_shipped() {
    let catalog = read(CATALOG_MOD);
    let find = read(FIND_API);
    require_text(&catalog, "pub enum EndpointStatus", "EndpointStatus enum");
    require_text(&catalog, "NotImplemented,", "NotImplemented variant");
    require_text(&catalog, "pub fn endpoint_status(", "endpoint_status resolver");
    require_text(&find, "ep.is_available()", "api.find availability filter");
    require_text(
        &find,
        ".filter(|ep| ep.is_available())",
        "api.find catalog filter",
    );
    require_match(
        &catalog,
        r"NOT_IMPLEMENTED_ENDPOINTS",
        "declared gaps constant present",
    );
}
