//! `commands.list` (#3104) — the command catalog on demand.
//!
//! The system prompt carries a shortlist of the catalog: a handful of named
//! commands plus the depth surfaces the deployment touched. In the live UAT the
//! model answered "which translation routes exist?" from that shortlist — it
//! named 5 of 16 translation routes and 3 of 5 migration routes, dropped the
//! path parameters, and then asserted that a declared route did not exist.
//!
//! The injected manifest is intentionally small, so this read-only command is
//! the way to enumerate it: one call, filtered by family or keyword, capped so
//! the answer stays a small JSON document the model can keep in context.
//!
//! The caller's role is applied here, once, before anything is returned: a
//! regular session never receives an admin-only row (catalog flag or the
//! deployment's `rbac_api_permissions` matrix), and the executor still refuses
//! the call when the model names a gated verb directly. The role is the one the
//! caller holds **in the target bot's tenant** (GHSA-x7gf-79ph-f85m), so an
//! admin of another tenant gets the regular-user answer.

use super::command_auth::TenantRole;
use super::*;

mod entries;
use entries::{distinct_families, visible_entries, CatalogEntry};

/// Rows in one answer: enough for a whole family (16 translation routes, 5
/// migration routes) and small enough to stay in context.
const DEFAULT_LIMIT: usize = 40;
/// Hard ceiling: a caller cannot ask for the whole 1000+ route surface.
const MAX_LIMIT: usize = 40;

/// The catalogue name answered here.
pub(super) fn handles(name: &str) -> bool {
    name == "commands.list"
}

/// Builds the answer for one `commands.list` call. Pure: the role filter, the
/// family/query filter, the cap and the JSON shape are all decided here so the
/// rules are testable without a database.
pub(super) fn catalog_answer(
    role: &str,
    family: Option<&str>,
    query: Option<&str>,
    limit: usize,
    endpoint_admin: &dyn Fn(&str, &str) -> bool,
) -> Value {
    let limit = limit.clamp(1, MAX_LIMIT);
    let visible = visible_entries(role, endpoint_admin);
    let available = visible.len();
    let all_families = distinct_families(visible.iter());
    let family = family
        .map(|value| value.trim().trim_start_matches('/').to_lowercase())
        .filter(|value| !value.is_empty());
    let tokens = query.map(tokens_of).unwrap_or_default();

    let mut matched: Vec<(i32, CatalogEntry)> = visible
        .into_iter()
        .filter(|entry| match family.as_deref() {
            Some(wanted) => entry.family == wanted,
            None => true,
        })
        .filter_map(|entry| {
            if tokens.is_empty() {
                return Some((0, entry));
            }
            let score = score_tokens(&entry.haystack(), &tokens);
            (score > 0).then_some((score, entry))
        })
        .collect();

    if tokens.is_empty() {
        matched.sort_by(|a, b| a.1.sort_key().cmp(&b.1.sort_key()));
    } else {
        matched.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.sort_key().cmp(&b.1.sort_key()))
        });
    }
    let matched_count = matched.len();
    let families = if matched_count == 0 {
        all_families
    } else {
        distinct_families(matched.iter().map(|(_, entry)| entry))
    };
    let shown: Vec<Value> = matched
        .into_iter()
        .take(limit)
        .map(|(_, entry)| entry.to_json())
        .collect();

    let mut answer = json!({
        "role": role,
        "available": available,
        "matched": matched_count,
        "shown": shown.len(),
        "truncated": matched_count > shown.len(),
        "families": families,
        "entries": shown,
    });
    if let Some(filter) = family {
        answer["family"] = json!(filter);
    }
    if matched_count == 0 {
        answer["hint"] = json!(
            "no entry matched; retry with one of the returned families, or call api.find with a domain word"
        );
    } else if matched_count > limit {
        answer["hint"] = json!(
            "the list was capped; narrow it with family={one of families} or query={domain words}"
        );
    }
    answer
}

/// The chat command. Reads `family`, `query` and `limit`; the caller's role in
/// the target bot's tenant is resolved once and the deployment matrix is read
/// once for the whole answer. `bot_id` is the bot the session runs for, so a
/// tenant-A admin sees the regular-user catalog of a tenant-B bot.
pub(super) fn execute(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_id: Uuid,
    obj: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    let role = TenantRole::resolve(state, user_id, bot_id);
    let family = obj.get("family").and_then(Value::as_str);
    let query = obj.get("query").and_then(Value::as_str);
    let limit = obj
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(DEFAULT_LIMIT);
    let endpoint_admin = |method: &str, path: &str| role.denies_endpoint(method, path);
    Ok(catalog_answer(
        role.role(),
        family,
        query,
        limit,
        &endpoint_admin,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No deployment matrix in the pure tests: only the catalog flags filter.
    fn no_matrix(_method: &str, _path: &str) -> bool {
        false
    }

    fn answer(role: &str, family: Option<&str>, query: Option<&str>) -> Value {
        catalog_answer(role, family, query, DEFAULT_LIMIT, &no_matrix)
    }

    fn rows(answer: &Value) -> Vec<Value> {
        answer["entries"].as_array().cloned().unwrap_or_default()
    }

    /// The command is in the catalogue, chat can run it, and it is not gated.
    #[test]
    fn the_command_is_registered_and_executable() {
        let command = command_by_name("commands.list").expect("commands.list is declared");
        assert!(!command.admin_only, "enumerating the catalogue is a read");
        assert!(
            super::super::chat_executable::is_chat_executable("commands.list"),
            "commands.list must be reachable from a chat turn"
        );
        assert!(handles("commands.list"));
        assert!(!handles("commands.exec"));
    }

    /// #3104 — a whole family comes back with its parameters, not the five-row
    /// shortlist the prompt carries. This is the gap the live UAT found.
    #[test]
    fn the_family_filter_returns_the_whole_family_with_params() {
        let answer = answer("admin", Some("translation"), None);
        let rows = rows(&answer);
        assert_eq!(rows.len(), 16, "every translation route is listed");
        assert_eq!(answer["matched"].as_u64(), Some(16));
        assert_eq!(answer["truncated"].as_bool(), Some(false));
        assert!(rows
            .iter()
            .all(|row| row["family"] == "translation" && row["kind"] == "endpoint"));
        let create = rows
            .iter()
            .find(|row| row["method"] == "POST" && row["path"] == "/api/translation/jobs")
            .expect("the draft route is listed");
        for param in ["text", "title", "target_language", "glossary_ids"] {
            assert!(
                create["params"]
                    .as_array()
                    .is_some_and(|params| params.iter().any(|value| value.as_str() == Some(param))),
                "the draft route lost its {param} parameter"
            );
        }
    }

    /// The importer family is complete as well, including the two reads the
    /// shortlist dropped.
    #[test]
    fn every_migration_route_is_listed() {
        let answer = answer("admin", Some("migration"), None);
        let rows = rows(&answer);
        assert_eq!(rows.len(), 5, "every importer route is listed");
        assert!(
            rows.iter()
                .any(|row| row["path"] == "/api/migration/imports"),
            "/api/migration/imports missing from commands.list"
        );
    }

    /// #3104 — the admin filter. The two importer writes are administrator-only
    /// in the catalog, and a deployment row hides a route for a regular user
    /// even when the catalog itself does not flag it.
    #[test]
    fn the_admin_filter_hides_writes_for_a_non_admin() {
        let admin = answer("admin", Some("migration"), None);
        assert!(
            rows(&admin)
                .iter()
                .any(|row| row["path"] == "/api/migration/import" && row["method"] == "POST"),
            "an admin sees the importer write"
        );

        let user = answer("user", Some("migration"), None);
        assert!(
            rows(&user)
                .iter()
                .all(|row| row["admin_only"].as_bool() != Some(true)),
            "a non-admin never receives an admin-only row"
        );
        assert!(
            rows(&user)
                .iter()
                .all(|row| row["path"] != "/api/migration/import"),
            "the importer write is hidden from a non-admin"
        );
        assert_eq!(
            rows(&user).len(),
            3,
            "a non-admin keeps the three importer reads"
        );

        // A deployment that gates a whole prefix hides it too.
        let gated = |_method: &str, path: &str| path.starts_with("/api/translation");
        let gated_answer = catalog_answer("user", Some("translation"), None, DEFAULT_LIMIT, &gated);
        assert_eq!(gated_answer["shown"].as_u64(), Some(0));
        assert!(rows(&gated_answer).is_empty());
    }

    /// A keyword narrows the list to the matching entries.
    #[test]
    fn the_query_filter_narrows_the_list() {
        let answer = answer("admin", Some("translation"), Some("glossaries"));
        let rows = rows(&answer);
        assert!(!rows.is_empty());
        assert!(rows.len() < 16, "the query narrowed the family");
        assert!(
            rows.iter().all(|row| {
                let text = format!(
                    "{} {}",
                    row["path"].as_str().unwrap_or_default(),
                    row["summary"].as_str().unwrap_or_default()
                );
                text.to_lowercase().contains("glossar")
            }),
            "only entries that mention glossaries match"
        );
    }

    /// The answer is capped and says so, with the families that would help the
    /// next call; the JSON shape is stable.
    #[test]
    fn the_answer_is_capped_and_keeps_its_shape() {
        let answer = catalog_answer("admin", None, None, 5, &no_matrix);
        assert_eq!(answer["shown"].as_u64(), Some(5));
        assert!(answer["matched"]
            .as_u64()
            .is_some_and(|matched| matched > 5));
        assert_eq!(answer["truncated"].as_bool(), Some(true));
        assert!(answer["hint"].is_string());
        assert!(answer["families"]
            .as_array()
            .is_some_and(|families| !families.is_empty()));
        assert_eq!(answer["role"].as_str(), Some("admin"));
        // Curated commands come first: an unfiltered "list commands" must lead
        // with the commands a turn can actually run, not with inventory rows.
        assert_eq!(rows(&answer)[0]["kind"].as_str(), Some("command"));
        for row in rows(&answer) {
            assert!(row["kind"].is_string());
            assert!(row["family"].is_string());
            assert!(row["params"].is_array(), "params always present");
            assert!(row["summary"].is_string());
            assert!(row["admin_only"].is_boolean());
        }
        // A caller cannot ask for more than the ceiling.
        let huge = catalog_answer("admin", None, None, 10_000, &no_matrix);
        assert_eq!(huge["shown"].as_u64(), Some(MAX_LIMIT as u64));
    }

    /// An unknown family answers guidance instead of an empty list, and names
    /// the families that do exist.
    #[test]
    fn an_unknown_family_answers_guidance() {
        let answer = answer("admin", Some("no-such-family"), None);
        assert_eq!(answer["matched"].as_u64(), Some(0));
        assert!(rows(&answer).is_empty());
        assert!(answer["hint"].is_string());
        assert!(answer["families"]
            .as_array()
            .is_some_and(|families| families.iter().any(|family| family == "translation")));
    }
}
