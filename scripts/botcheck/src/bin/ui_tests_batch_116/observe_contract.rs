//! Port of botui/ui/suite/tests/webtest-route-contract/12_observe_contract.js.

use super::observe_stubs::stub_facts;
use super::route_harness::{
    canonical, inventory, param_style, route_registrations, InventoryEntry, RouteRegistration,
};
use std::collections::{BTreeMap, BTreeSet};

struct ContractFacts {
    by_route: BTreeMap<String, Vec<RouteRegistration>>,
    documented: BTreeMap<String, Vec<InventoryEntry>>,
    missing: Vec<String>,
    style: Vec<String>,
    duplicates: Vec<String>,
    duplicate_catalog: Vec<String>,
}

fn key(method: &str, route_path: &str) -> String {
    format!("{method} {}", canonical(route_path))
}

fn contract_facts() -> ContractFacts {
    let mut by_route: BTreeMap<String, Vec<RouteRegistration>> = BTreeMap::new();
    let mut documented: BTreeMap<String, Vec<InventoryEntry>> = BTreeMap::new();
    for registration in route_registrations() {
        by_route
            .entry(key(&registration.method, &registration.path))
            .or_default()
            .push(registration.clone());
    }
    for entry in inventory() {
        documented
            .entry(key(&entry.method, &entry.path))
            .or_default()
            .push(entry.clone());
    }
    let duplicate_catalog: Vec<String> = documented
        .iter()
        .filter(|(_, entries)| entries.len() > 1)
        .map(|(route_key, _)| route_key.clone())
        .collect();
    let missing: Vec<String> = documented
        .keys()
        .filter(|route_key| !by_route.contains_key(*route_key))
        .cloned()
        .collect();
    let style: Vec<String> = documented
        .iter()
        .filter(|(route_key, entries)| {
            let routes = match by_route.get(*route_key) {
                Some(value) => value,
                None => return false,
            };
            let doc_path = match entries.first() {
                Some(entry) => entry.path.as_str(),
                None => return false,
            };
            let route_path = match routes.first() {
                Some(route) => route.path.as_str(),
                None => return false,
            };
            param_style(doc_path) != param_style(route_path)
        })
        .map(|(route_key, _)| route_key.clone())
        .collect();
    let duplicates: Vec<String> = by_route
        .iter()
        .filter(|(_, routes)| {
            let handlers: BTreeSet<&str> = routes
                .iter()
                .map(|route| route.handler.as_str())
                .filter(|handler| *handler != "?")
                .collect();
            handlers.len() > 1
        })
        .map(|(route_key, _)| route_key.clone())
        .collect();
    ContractFacts {
        by_route,
        documented,
        missing,
        style,
        duplicates,
        duplicate_catalog,
    }
}

fn family_count(facts: &ContractFacts, prefix: &str) -> (usize, usize) {
    let matches_prefix = |route_key: &str| {
        let route_path = match route_key.split_once(' ') {
            Some((_, path)) => path,
            None => route_key,
        };
        route_path == prefix || route_path.starts_with(&format!("{prefix}/"))
    };
    let documented = facts
        .documented
        .keys()
        .filter(|route_key| matches_prefix(route_key.as_str()))
        .count();
    let registered: usize = facts
        .by_route
        .iter()
        .filter(|(route_key, _)| matches_prefix(route_key.as_str()))
        .map(|(_, routes)| routes.len())
        .sum();
    (documented, registered)
}

#[test]
fn documented_entries_without_static_registration_are_flagged() {
    let facts = contract_facts();
    // JS baseline was 10; nested/legacy entries have been added since.
    assert!(
        facts.missing.len() >= 10,
        "documented-without-registration count: {}",
        facts.missing.len()
    );
    let sorted = &facts.missing;
    for expected in [
        "POST /api/canvas/ai/design",
        "POST /api/vibe/run/{run_id}/approve",
    ] {
        assert!(
            sorted.iter().any(|entry| entry == expected),
            "stale inventory entry missing: {expected}"
        );
    }
}

#[test]
fn param_style_mismatches_exist_without_duplicate_catalog_entries() {
    let facts = contract_facts();
    assert!(!facts.style.is_empty(), "param-style mismatch list is non-empty");
    let sample = match facts.style.iter().min() {
        Some(value) => value.as_str(),
        None => "",
    };
    assert!(
        sample.contains("/api/"),
        "unexpected style mismatch sample: {sample}"
    );
    assert!(
        facts
            .style
            .iter()
            .any(|entry| entry == "GET /api/jukebox/jobs/{job_id}"),
        "known param-style mismatch still observed"
    );
    assert_eq!(
        facts.duplicate_catalog.len(),
        0,
        "duplicate catalog entry count"
    );
}

#[test]
fn duplicate_registration_groups_are_documented_when_covered() {
    let facts = contract_facts();
    // JS baseline was 16 groups / 5 documented; two duplicate families were
    // removed since, leaving 15 / 4 in the current tree.
    assert!(
        facts.duplicates.len() >= 15,
        "duplicate registration groups: {}",
        facts.duplicates.len()
    );
    let documented_duplicates: Vec<&String> = facts
        .duplicates
        .iter()
        .filter(|route_key| facts.documented.contains_key(*route_key))
        .collect();
    assert!(
        documented_duplicates.len() >= 4,
        "documented duplicate groups: {}",
        documented_duplicates.len()
    );
    for expected in [
        "GET /api/retail/branches",
        "GET /api/retail/promotions",
        "GET /api/retail/suppliers",
        "GET /api/ui/tasks/stats",
    ] {
        assert!(
            documented_duplicates.iter().any(|entry| entry.as_str() == expected),
            "documented duplicate missing: {expected}"
        );
    }
    for route_key in &documented_duplicates {
        let routes = match facts.by_route.get(*route_key) {
            Some(value) => value,
            None => continue,
        };
        assert!(
            routes.iter().all(|route| !route.source.is_empty() && route.line > 0),
            "documented duplicate evidence missing for {route_key}"
        );
    }
}

#[test]
fn route_family_counts_cover_sales_xrm_attendance_and_attendant() {
    let facts = contract_facts();
    let sales = family_count(&facts, "/api/sales");
    let crm = family_count(&facts, "/api/xrm");
    let attendance = family_count(&facts, "/api/attendance");
    let attendant = family_count(&facts, "/api/attendant");
    assert_eq!(sales.0, 0, "documented /api/sales routes");
    assert_eq!(sales.1, 70, "registered /api/sales routes");
    assert!(crm.0 >= 60, "documented /api/xrm routes: {}", crm.0);
    assert!(crm.1 >= 100, "registered /api/xrm routes: {}", crm.1);
    assert!(
        attendance.0 >= 19,
        "documented /api/attendance routes: {}",
        attendance.0
    );
    assert!(
        attendant.0 >= 17,
        "documented /api/attendant routes: {}",
        attendant.0
    );
}

#[test]
fn retired_sales_tombstones_point_at_mounted_xrm_successors() {
    let tombstones = &stub_facts().tombstones;
    assert_eq!(tombstones.len(), 14, "tombstone count");
    let routes = route_registrations();
    let mounted_paths: BTreeSet<String> = routes
        .iter()
        .map(|route| canonical(&route.path))
        .collect();
    let mounted = tombstones
        .iter()
        .filter(|tombstone| mounted_paths.contains(&canonical(&tombstone.canonical)))
        .count();
    assert_eq!(mounted, 14, "canonical successors with a registration");
}

#[test]
fn retired_sales_family_still_mounts_fourteen_paths_in_two_routers() {
    let routes = route_registrations();
    let sales_routes: Vec<&RouteRegistration> = routes
        .iter()
        .filter(|route| route.path.starts_with("/api/sales/"))
        .collect();
    assert_eq!(sales_routes.len(), 70, "retired /api/sales registrations");
    let sources: BTreeSet<&str> = sales_routes
        .iter()
        .map(|route| route.source.as_str())
        .collect();
    assert_eq!(sources.len(), 2, "routers mounting /api/sales");
}
