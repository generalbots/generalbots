//! Parent (alignment) resolution and undo scoping for the goals import (#3214).
//!
//! A `parent` cell may name another row of the same document, a previously
//! imported objective or an existing objective id. Resolution happens after
//! every row has an id, so a parent declared below its child still resolves.

use super::import_model::ObjectiveMatch;
use super::import_parse::{normalise_key_text, objective_source_key};
use super::import_plan_rows::PreparedRow;
use super::*;
use std::collections::HashMap;

pub(crate) fn unique_title_ids(
    rows: &[PreparedRow],
    existing: &[ObjectiveMatch],
) -> HashMap<String, Vec<Uuid>> {
    let mut titles: HashMap<String, Vec<Uuid>> = HashMap::new();
    for row in rows.iter().filter(|row| row.errors.is_empty()) {
        titles
            .entry(normalise_key_text(&row.title))
            .or_default()
            .push(row.id);
    }
    for stored in existing {
        titles
            .entry(normalise_key_text(&stored.title))
            .or_default()
            .push(stored.id);
    }
    for ids in titles.values_mut() {
        ids.sort_unstable();
        ids.dedup();
    }
    titles
}

pub(crate) fn resolve_parent(
    raw: &str,
    period: &str,
    content_ids: &HashMap<String, Uuid>,
    external_ids: &HashMap<String, Uuid>,
    title_ids: &HashMap<String, Vec<Uuid>>,
    existing_ids: &[Uuid],
) -> Result<Uuid, String> {
    // #3255 — an export names the parent by the parent's `external_id`, which
    // is the objective UUID text. Resolve that first, so a UUID-shaped external
    // id of a row created in this same document still matches.
    if let Some(id) = external_ids.get(&normalise_key_text(raw)) {
        return Ok(*id);
    }
    if let Ok(id) = Uuid::parse_str(raw.trim()) {
        return if existing_ids.contains(&id) {
            Ok(id)
        } else {
            Err(format!("parent objective not found: {raw}"))
        };
    }
    if let Some(id) = content_ids.get(&objective_source_key(None, raw, period)) {
        return Ok(*id);
    }
    match title_ids.get(&normalise_key_text(raw)) {
        Some(ids) if ids.len() == 1 => Ok(ids[0]),
        Some(_) => Err(format!(
            "parent \"{raw}\" matches more than one objective; use an external_id"
        )),
        None => Err(format!("parent objective not found: {raw}")),
    }
}
