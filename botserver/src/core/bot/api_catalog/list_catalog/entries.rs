//! The rows `commands.list` answers with (#3104).
//!
//! Four sources feed one shape: the curated commands a chat turn can run, the
//! rich platform catalogs (migration importer, translation workspace), the
//! curated endpoint table and the auto-generated route inventory. The rich and
//! curated entries win over the inventory row for the same route, so a path is
//! described once, with its parameters, and never twice with less information.

use super::super::*;

/// Families named in the answer so a truncated result is still recoverable.
/// The catalog has ~200 first-path families (see `gen_api_reference`), so the
/// list names every one of them: a cap below the real count silently hid the
/// families sorting after it (`translation` disappeared from the guidance once
/// the route inventory grew past 96 families).
pub(super) const MAX_FAMILIES: usize = 220;

/// One row as the model reads it. Owned strings because the same shape covers
/// curated commands (`name`) and REST entries (`method` + `path`).
#[derive(Debug, Clone)]
pub(super) struct CatalogEntry {
    pub(super) kind: &'static str,
    pub(super) family: String,
    pub(super) name: Option<String>,
    pub(super) method: Option<String>,
    pub(super) path: Option<String>,
    pub(super) params: Vec<String>,
    pub(super) summary: String,
    pub(super) admin_only: bool,
}

impl CatalogEntry {
    /// Text a keyword query is scored against.
    pub(super) fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.kind,
            self.family,
            self.name.as_deref().unwrap_or(""),
            self.path.as_deref().unwrap_or(""),
            self.summary
        )
        .to_lowercase()
    }

    /// The row the model receives. `params` names are always present (an entry
    /// with none answers an empty array) so a caller never has to guess whether
    /// a field was dropped (#3104).
    pub(super) fn to_json(&self) -> Value {
        let mut row = json!({
            "kind": self.kind,
            "family": self.family,
            "params": self.params,
            "summary": self.summary,
            "admin_only": self.admin_only,
        });
        if let Some(name) = &self.name {
            row["name"] = json!(name);
        }
        if let Some(method) = &self.method {
            row["method"] = json!(method);
        }
        if let Some(path) = &self.path {
            row["path"] = json!(path);
        }
        row
    }

    /// Stable ordering: commands first, then by family and endpoint path.
    pub(super) fn sort_key(&self) -> (u8, String, String) {
        let rank = if self.kind == "command" { 0 } else { 1 };
        let record = self
            .path
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_default();
        (rank, self.family.clone(), record)
    }
}

/// The family a command name belongs to: `mail.send` → `mail`.
fn family_of_name(name: &str) -> String {
    name.split('.').next().unwrap_or(name).to_string()
}

/// The family an endpoint path belongs to: `/api/translation/jobs` →
/// `translation`, `/scim/v2/Me` → `scim`.
fn family_of_path(path: &str) -> String {
    let mut segments = path
        .trim_start_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty());
    let first = segments.next().unwrap_or("");
    let chosen = if first == "api" {
        segments.next().unwrap_or(first)
    } else {
        first
    };
    chosen.to_string()
}

/// Curated commands a chat turn can actually run.
fn command_entries() -> Vec<CatalogEntry> {
    commands_list()
        .iter()
        .filter(|cmd| super::super::chat_executable::is_chat_executable(cmd.name))
        .map(|cmd| CatalogEntry {
            kind: "command",
            family: family_of_name(cmd.name),
            name: Some(cmd.name.to_string()),
            method: None,
            path: None,
            params: cmd
                .params
                .iter()
                .map(|(name, _)| (*name).to_string())
                .collect(),
            summary: cmd.summary.to_string(),
            admin_only: cmd.admin_only,
        })
        .collect()
}

/// Rich platform entries (`migration`, `translation`) rendered by their own
/// tables: they carry the parameters, so they are the only description of those
/// paths.
fn platform_entries(values: Vec<Value>) -> Vec<CatalogEntry> {
    values.iter().filter_map(platform_entry).collect()
}

fn platform_entry(value: &Value) -> Option<CatalogEntry> {
    let method = value.get("method").and_then(Value::as_str)?;
    let path = value.get("path").and_then(Value::as_str)?;
    let params: Vec<String> = value
        .get("params")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(CatalogEntry {
        kind: "endpoint",
        family: family_of_path(path),
        name: None,
        method: Some(method.to_string()),
        path: Some(path.to_string()),
        params,
        summary: value
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        admin_only: value
            .get("admin_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Endpoint rows from a plain inventory table (no parameters declared there).
fn plain_endpoint(method: &str, path: &str, summary: &str) -> CatalogEntry {
    CatalogEntry {
        kind: "endpoint",
        family: family_of_path(path),
        name: None,
        method: Some(method.to_string()),
        path: Some(path.to_string()),
        params: Vec::new(),
        summary: summary.to_string(),
        admin_only: false,
    }
}

/// The whole catalogue, deduplicated: a rich platform entry wins over the bare
/// inventory row for the same route, and the curated endpoint table wins over
/// the auto-generated inventory.
fn catalog_entries() -> Vec<CatalogEntry> {
    let mut entries = command_entries();
    entries.extend(platform_entries(migration_catalog()));
    entries.extend(platform_entries(translation_catalog()));

    let mut seen: std::collections::HashSet<(String, String)> = entries
        .iter()
        .filter_map(|entry| match (&entry.method, &entry.path) {
            (Some(method), Some(path)) => Some((method.to_uppercase(), canonical_path(path))),
            _ => None,
        })
        .collect();

    for endpoint in all_endpoints() {
        let key = (
            endpoint.method.to_uppercase(),
            canonical_path(endpoint.path),
        );
        if seen.insert(key) {
            entries.push(plain_endpoint(
                endpoint.method,
                endpoint.path,
                endpoint.summary,
            ));
        }
    }
    for endpoint in crate::core::bot::endpoint_inventory::all_routes() {
        let key = (
            endpoint.method.to_uppercase(),
            canonical_path(endpoint.path),
        );
        if seen.insert(key) {
            entries.push(plain_endpoint(
                endpoint.method,
                endpoint.path,
                endpoint.summary,
            ));
        }
    }
    entries
}

/// The catalogue filtered by the caller's role. `endpoint_admin` answers the
/// deployment matrix (`rbac_api_permissions`) for a route; the catalog's own
/// `admin_only` flag is applied here as well.
pub(super) fn visible_entries(
    role: &str,
    endpoint_admin: &dyn Fn(&str, &str) -> bool,
) -> Vec<CatalogEntry> {
    let is_admin = role == crate::security::user_role::ROLE_ADMIN;
    catalog_entries()
        .into_iter()
        .filter(|entry| !entry.admin_only || is_admin)
        .filter(|entry| match (&entry.method, &entry.path) {
            (Some(method), Some(path)) => is_admin || !endpoint_admin(method, path),
            _ => true,
        })
        .collect()
}

/// Distinct families of the given rows, sorted and capped.
pub(super) fn distinct_families<'a>(
    entries: impl Iterator<Item = &'a CatalogEntry>,
) -> Vec<String> {
    let mut families: Vec<String> = entries.map(|entry| entry.family.clone()).collect();
    families.sort();
    families.dedup();
    families.truncate(MAX_FAMILIES);
    families
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Family derivation is shared by names and paths.
    #[test]
    fn families_come_from_the_name_or_the_first_path_segment() {
        assert_eq!(family_of_name("mail.send"), "mail");
        assert_eq!(family_of_path("/api/translation/jobs"), "translation");
        assert_eq!(family_of_path("/api/migration/imports"), "migration");
        assert_eq!(family_of_path("/scim/v2/Me"), "scim");
    }

    /// The real catalogue keeps every rich route, so the family list the model
    /// is handed matches what `api.exec` can reach.
    #[test]
    fn the_rich_platform_tables_supply_their_routes() {
        let entries = catalog_entries();
        let endpoints: Vec<&CatalogEntry> = entries
            .iter()
            .filter(|entry| entry.kind == "endpoint")
            .collect();
        assert!(
            endpoints
                .iter()
                .any(|entry| entry.family == "translation" && !entry.params.is_empty()),
            "translation routes lost their parameters"
        );
        assert!(
            endpoints
                .iter()
                .any(|entry| entry.path.as_deref() == Some("/api/migration/imports")),
            "the importer history route is missing"
        );
        // A route is described once: the rich entry suppresses the inventory row.
        let mut seen = std::collections::HashSet::new();
        for entry in &endpoints {
            let key = (
                entry.method.clone().unwrap_or_default(),
                entry.path.clone().unwrap_or_default(),
            );
            assert!(seen.insert(key.clone()), "{key:?} is listed twice");
        }
    }
}
