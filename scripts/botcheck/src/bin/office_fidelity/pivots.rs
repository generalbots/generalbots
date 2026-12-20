//! Targeted XLSX pivot-cache and chart-sheet relationship checks (#4254).
//!
//! The generic package comparator already follows every relationship, but a
//! dropped workbook pivot-cache relationship or a chart sheet re-typed as a
//! worksheet needs an explicit, named diagnostic so #4247 fails for the right
//! reason instead of only reporting an opaque XML/relationship diff.

use super::package::{Delta, Package};
use std::collections::{BTreeMap, BTreeSet};

const WORKBOOK: &str = "xl/workbook.xml";

pub fn relationship_deltas(pkg: &Package) -> Vec<Delta> {
    let mut deltas = Vec::new();
    if pkg.kind != "xlsx" {
        return deltas;
    }
    validate_pivot_caches(pkg, &mut deltas);
    validate_chartsheets(pkg, &mut deltas);
    deltas
}

fn validate_pivot_caches(pkg: &Package, deltas: &mut Vec<Delta>) {
    let mut cache_map: BTreeMap<String, String> = BTreeMap::new();
    let mut linked_caches: BTreeSet<String> = BTreeSet::new();
    if let Some(workbook) = pkg.xml.get(WORKBOOK) {
        for node in workbook.descendants() {
            if node.local() != "pivotCache" {
                continue;
            }
            let cache_id = node.attr("cacheId").unwrap_or("").to_string();
            let rid = node.attr_any_ns("id").unwrap_or("");
            let Some(rel) = pkg.relationship(WORKBOOK, rid) else {
                deltas.push(Delta::new(
                    "pivot_cache",
                    WORKBOOK,
                    format!(
                        "missing cache relationship: workbook pivotCache cacheId={} references relationship {} which is absent from xl/_rels/workbook.xml.rels",
                        cache_id, rid
                    ),
                ));
                continue;
            };
            if rel.external {
                if rel.rel_type.ends_with("/pivotCacheDefinition") {
                    cache_map.insert(cache_id, "<external>".to_string());
                }
                continue;
            }
            if !rel.rel_type.ends_with("/pivotCacheDefinition") {
                deltas.push(Delta::new(
                    "pivot_cache",
                    WORKBOOK,
                    format!(
                        "missing cache relationship: workbook pivotCache cacheId={} relationship {} has type {} instead of /pivotCacheDefinition",
                        cache_id, rid, rel.rel_type
                    ),
                ));
                continue;
            }
            let Some(target) = rel.resolved.clone() else {
                deltas.push(Delta::new(
                    "pivot_cache",
                    WORKBOOK,
                    format!(
                        "missing cache relationship: workbook pivotCache cacheId={} relationship {} has no resolved target",
                        cache_id, rid
                    ),
                ));
                continue;
            };
            cache_map.insert(cache_id, target.clone());
            linked_caches.insert(target);
        }
    }
    for name in pkg.entries.keys() {
        if name.starts_with("xl/pivotTables/") && name.ends_with(".xml") {
            let cache_id = pkg
                .xml
                .get(name)
                .and_then(|root| root.attr("cacheId"))
                .unwrap_or("");
            if cache_id.is_empty() || !cache_map.contains_key(cache_id) {
                deltas.push(Delta::new(
                    "pivot_cache",
                    name,
                    format!(
                        "missing cache relationship: pivot table part {} references cacheId={} with no workbook pivotCacheDefinition relationship",
                        name,
                        if cache_id.is_empty() { "<missing>" } else { cache_id }
                    ),
                ));
            }
        }
    }
    for name in pkg.entries.keys() {
        if name.starts_with("xl/pivotCache/pivotCacheDefinition") && name.ends_with(".xml") {
            if !linked_caches.contains(name) {
                deltas.push(Delta::new(
                    "pivot_cache",
                    name,
                    format!(
                        "missing cache relationship: pivot cache definition part {} is not linked from xl/workbook.xml",
                        name
                    ),
                ));
            }
        }
    }
    let mut linked_records: BTreeSet<String> = BTreeSet::new();
    for map in pkg.rels.values() {
        for rel in map.values() {
            if rel.external || !rel.rel_type.ends_with("/pivotCacheRecords") {
                continue;
            }
            if let Some(target) = &rel.resolved {
                linked_records.insert(target.clone());
            }
        }
    }
    for name in pkg.entries.keys() {
        if name.starts_with("xl/pivotCache/pivotCacheRecords") && name.ends_with(".xml") {
            if !linked_records.contains(name) {
                deltas.push(Delta::new(
                    "pivot_cache",
                    name,
                    format!(
                        "missing cache relationship: pivot cache records part {} has no pivotCacheRecords relationship",
                        name
                    ),
                ));
            }
        }
    }
}

fn validate_chartsheets(pkg: &Package, deltas: &mut Vec<Delta>) {
    let mut linked_chartsheets: BTreeSet<String> = BTreeSet::new();
    if let Some(workbook) = pkg.xml.get(WORKBOOK) {
        for sheet in workbook.descendants() {
            if sheet.local() != "sheet" {
                continue;
            }
            let name = sheet.attr("name").unwrap_or("");
            let rid = sheet.attr_any_ns("id").unwrap_or("");
            let Some(rel) = pkg.relationship(WORKBOOK, rid) else {
                continue;
            };
            let target = rel.resolved.clone().unwrap_or_default();
            let rel_is_chartsheet = rel.rel_type.ends_with("/chartsheet");
            let target_is_chartsheet = target.starts_with("xl/chartsheets/")
                || pkg
                    .xml
                    .get(&target)
                    .is_some_and(|root| root.local() == "chartsheet");
            if target_is_chartsheet {
                linked_chartsheets.insert(target.clone());
                if !rel_is_chartsheet {
                    let got = rel.rel_type.rsplit('/').next().unwrap_or(&rel.rel_type);
                    deltas.push(Delta::new(
                        "chartsheet",
                        WORKBOOK,
                        format!(
                            "chart-sheet misclassification: workbook sheet \"{}\" relationship {} has type /{} targeting chart-sheet part {}; expected /chartsheet instead of /{}",
                            name, rid, got, target, got
                        ),
                    ));
                }
            } else if rel_is_chartsheet {
                deltas.push(Delta::new(
                    "chartsheet",
                    WORKBOOK,
                    format!(
                        "chart-sheet misclassification: workbook sheet \"{}\" relationship {} is /chartsheet but targets worksheet part {}",
                        name, rid, target
                    ),
                ));
            }
        }
    }
    for name in pkg.entries.keys() {
        if name.starts_with("xl/chartsheets/")
            && name.ends_with(".xml")
            && !name.contains("/_rels/")
            && !linked_chartsheets.contains(name)
        {
            deltas.push(Delta::new(
                "chartsheet",
                name,
                format!(
                    "chart-sheet misclassification: chartsheet part {} is not linked by a /chartsheet workbook relationship",
                    name
                ),
            ));
        }
    }
}
