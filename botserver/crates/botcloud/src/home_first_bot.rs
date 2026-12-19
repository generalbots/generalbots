//! Lead-with-new-bot home identity policy and shell fragment.
//!
//! The cloud home must not depend on browser storage to decide which bot is
//! the user's first/current bot or which bot is the newest additional one.
//! `list_bots` queries rows with the stable SQL order below and passes them
//! through [`enrich_list_payload`] (or [`enrich_bots`]) so every client sees
//! the same deterministic identity and ordering.
//!
//! Integration note: `api/catalog::list_bots` should select
//! `is_default_for_branch` and `created_at`, order by [`LIST_BOTS_ORDER_SQL`],
//! and return [`enrich_list_payload`] of its `{ "bots": [...] }` payload.
//! This module lives on `cloud_ui` so it can be compiled and tested without
//! touching the shared `lib.rs` / `api/mod.rs` files.

use axum::{
    http::header,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use uuid::Uuid;

/// Canonical SQL ordering for `GET /api/cloud/bots`.
///
/// `is_default_for_branch` is the signup/first bot; `created_at` then `id`
/// make the oldest-first order total and reproducible for sibling bots.
pub const LIST_BOTS_ORDER_SQL: &str =
    "ORDER BY is_default_for_branch DESC, created_at ASC, id ASC";

/// Row shape read by the enriched `list_bots` endpoint.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct BotListRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_active")]
    pub is_active: bool,
    #[serde(default)]
    pub is_default_for_branch: bool,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
}

fn default_active() -> bool {
    true
}

/// Deterministically identified bot returned by the cloud home/bots listing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HomeBot {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub is_default_for_branch: bool,
    pub created_at: Option<DateTime<Utc>>,
    /// The first/default bot: the one-click chat entry point.
    pub is_first_bot: bool,
    /// The current bot for the home lead card (always the first/default bot).
    pub is_current_bot: bool,
    /// Newest additional bot, identified without browser storage.
    pub is_newest_bot: bool,
    /// `"first"`, `"new"`, or `"bot"`.
    pub role: String,
    /// Zero-based position in the deterministic order.
    pub sort_order: usize,
}

fn order_bots(a: &BotListRow, b: &BotListRow) -> Ordering {
    b.is_default_for_branch
        .cmp(&a.is_default_for_branch)
        .then_with(|| match (a.created_at, b.created_at) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        })
        .then_with(|| a.id.cmp(&b.id))
        .then_with(|| a.slug.cmp(&b.slug))
        .then_with(|| a.name.cmp(&b.name))
}

/// Compares sibling bots by recency for the "newest additional bot" marker.
///
/// Missing timestamps sort last in [`order_bots`], so they are also treated as
/// the latest here; ties fall back to id, slug and name for a total order.
fn compare_recency(a: &BotListRow, b: &BotListRow) -> Ordering {
    match (a.created_at, b.created_at) {
        (Some(left), Some(right)) => left.cmp(&right),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
    .then_with(|| a.id.cmp(&b.id))
    .then_with(|| a.slug.cmp(&b.slug))
    .then_with(|| a.name.cmp(&b.name))
}

/// Sorts rows deterministically and marks the first/current and newest bots.
///
/// Exactly one row (when non-empty) is `is_first_bot`/`is_current_bot`; the
/// newest of the remaining rows is marked `is_newest_bot` (role `"new"`). No
/// client storage is consulted.
pub fn enrich_bots(mut rows: Vec<BotListRow>) -> Vec<HomeBot> {
    rows.sort_by(order_bots);
    let len = rows.len();
    let newest_index = if len > 1 {
        (1..len).max_by(|&left, &right| compare_recency(&rows[left], &rows[right]))
    } else {
        None
    };
    rows.into_iter()
        .enumerate()
        .map(|(index, row)| {
            let is_first = index == 0;
            let is_newest = newest_index == Some(index);
            let role = if is_first {
                "first"
            } else if is_newest {
                "new"
            } else {
                "bot"
            };
            HomeBot {
                id: row.id,
                name: row.name,
                slug: row.slug,
                description: row.description,
                is_active: row.is_active,
                is_default_for_branch: row.is_default_for_branch,
                created_at: row.created_at,
                is_first_bot: is_first,
                is_current_bot: is_first,
                is_newest_bot: is_newest,
                role: role.to_string(),
                sort_order: index,
            }
        })
        .collect()
}

/// Enriches a raw `GET /api/cloud/bots` JSON payload (`{ "bots": [...] }`).
///
/// Unknown/invalid rows are ignored rather than emitted unranked; a missing
/// `bots` array becomes an empty list.
pub fn enrich_list_payload(payload: &Value) -> Value {
    let rows = payload
        .get("bots")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let parsed: Vec<BotListRow> = rows
        .into_iter()
        .filter_map(|value| serde_json::from_value::<BotListRow>(value).ok())
        .collect();
    serde_json::json!({ "bots": enrich_bots(parsed) })
}

/// Accessible loading shell served by `GET /cloud/partials/home/bots`.
pub fn partial_html() -> &'static str {
    include_str!("../../../../botui/ui/cloud/partials/home/first-bot.html")
}

/// Axum response helper for the home bots fragment.
pub fn partial_response() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        partial_html(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uuid(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn ts(day: u32) -> Option<DateTime<Utc>> {
        chrono::DateTime::parse_from_rfc3339(&format!("2026-01-{day:02}T00:00:00Z"))
            .ok()
            .map(|value| value.with_timezone(&Utc))
    }

    fn row(n: u128, name: &str, default: bool, day: Option<u32>) -> BotListRow {
        BotListRow {
            id: uuid(n),
            name: name.to_string(),
            slug: format!("{name}-slug"),
            description: Some(format!("{name} description")),
            is_active: true,
            is_default_for_branch: default,
            created_at: day.and_then(ts),
        }
    }

    #[test]
    fn first_bot_is_default_then_earliest_and_stable_under_input_order() {
        let mut rows = vec![
            row(3, "newer", false, Some(3)),
            row(2, "older", false, Some(2)),
            row(1, "signup-bot", true, Some(4)),
        ];
        let forward = enrich_bots(rows.clone());
        rows.reverse();
        let reverse = enrich_bots(rows);

        assert_eq!(forward, reverse);
        assert_eq!(forward[0].id, uuid(1));
        assert_eq!(forward[0].name, "signup-bot");
        assert!(forward[0].is_first_bot);
        assert!(forward[0].is_current_bot);
        assert!(!forward[0].is_newest_bot);
        assert_eq!(forward[0].role, "first");
        assert_eq!(forward[0].sort_order, 0);

        assert_eq!(forward[1].id, uuid(2));
        assert_eq!(forward[2].id, uuid(3));
        assert_eq!(forward[2].role, "new");
        assert!(forward[2].is_newest_bot);
        assert!(!forward[2].is_first_bot);
        assert!(!forward[2].is_current_bot);
        assert_eq!(forward[2].sort_order, 2);
    }

    #[test]
    fn without_default_flag_earliest_created_bot_is_first() {
        let bots = enrich_bots(vec![
            row(9, "latest", false, Some(9)),
            row(7, "earliest", false, Some(7)),
            row(8, "middle", false, Some(8)),
        ]);
        assert_eq!(bots[0].id, uuid(7));
        assert!(bots[0].is_first_bot && bots[0].is_current_bot);
        assert_eq!(bots[1].id, uuid(8));
        assert_eq!(bots[2].id, uuid(9));
        assert!(bots[2].is_newest_bot);
    }

    #[test]
    fn missing_created_at_sorts_last_and_ties_break_by_id() {
        let bots = enrich_bots(vec![
            row(6, "no-date", false, None),
            row(5, "same-b", false, Some(1)),
            row(4, "same-a", false, Some(1)),
        ]);
        assert_eq!(bots[0].id, uuid(4));
        assert_eq!(bots[1].id, uuid(5));
        assert_eq!(bots[2].id, uuid(6));
        assert!(bots[2].is_newest_bot);
    }

    #[test]
    fn newest_additional_bot_is_selected_by_recency_not_last_row() {
        let bots = enrich_bots(vec![
            row(1, "default-early", true, Some(1)),
            row(2, "default-late", true, Some(5)),
            row(3, "sibling", false, Some(2)),
        ]);
        assert_eq!(bots[0].id, uuid(1));
        assert!(bots[0].is_first_bot && bots[0].is_current_bot);
        assert_eq!(bots[1].id, uuid(2));
        assert!(bots[1].is_newest_bot);
        assert_eq!(bots[1].role, "new");
        assert_eq!(bots[2].id, uuid(3));
        assert!(!bots[2].is_newest_bot);
        assert_eq!(bots[2].role, "bot");
        assert_eq!(
            bots.iter().filter(|bot| bot.is_first_bot).count(),
            1,
            "exactly one lead bot"
        );
        assert_eq!(
            bots.iter().filter(|bot| bot.is_newest_bot).count(),
            1,
            "exactly one newest additional bot"
        );
    }

    #[test]
    fn single_bot_is_first_and_current_but_not_new() {
        let bots = enrich_bots(vec![row(1, "solo", true, Some(1))]);
        assert_eq!(bots.len(), 1);
        assert!(bots[0].is_first_bot);
        assert!(bots[0].is_current_bot);
        assert!(!bots[0].is_newest_bot);
        assert_eq!(bots[0].role, "first");
    }

    #[test]
    fn list_bots_enriched_payload_has_deterministic_first_and_new_identity() {
        let payload = json!({
            "bots": [
                {
                    "id": uuid(30).to_string(),
                    "name": "Second Assistant",
                    "slug": "second",
                    "description": null,
                    "is_active": true,
                    "is_default_for_branch": false,
                    "created_at": "2026-02-02T00:00:00Z"
                },
                {
                    "id": uuid(10).to_string(),
                    "name": "First Assistant",
                    "slug": "first",
                    "description": "signup bot",
                    "is_active": true,
                    "is_default_for_branch": true,
                    "created_at": "2026-02-01T00:00:00Z"
                },
                {
                    "id": uuid(20).to_string(),
                    "name": "Middle Assistant",
                    "slug": "middle",
                    "description": null,
                    "is_active": true,
                    "is_default_for_branch": false,
                    "created_at": "2026-02-01T12:00:00Z"
                }
            ]
        });
        let enriched = enrich_list_payload(&payload);
        let bots = enriched["bots"].as_array().expect("bots array");
        assert_eq!(bots.len(), 3);
        assert_eq!(bots[0]["slug"], "first");
        assert_eq!(bots[0]["is_first_bot"], true);
        assert_eq!(bots[0]["is_current_bot"], true);
        assert_eq!(bots[0]["role"], "first");
        assert_eq!(bots[0]["sort_order"], 0);
        assert_eq!(bots[1]["slug"], "middle");
        assert_eq!(bots[1]["role"], "bot");
        assert_eq!(bots[2]["slug"], "second");
        assert_eq!(bots[2]["is_newest_bot"], true);
        assert_eq!(bots[2]["role"], "new");

        // Same payload in a different order returns the exact same identity.
        let mut reversed = payload.clone();
        let list = reversed["bots"].as_array_mut().expect("bots array");
        list.reverse();
        assert_eq!(enrich_list_payload(&reversed), enriched);
    }

    #[test]
    fn invalid_rows_are_not_emitted_unranked() {
        let payload = json!({
            "bots": [
                { "id": "not-a-uuid", "name": "broken" },
                {
                    "id": uuid(1).to_string(),
                    "name": "Valid",
                    "slug": "valid",
                    "is_active": true
                }
            ]
        });
        let enriched = enrich_list_payload(&payload);
        let bots = enriched["bots"].as_array().expect("bots array");
        assert_eq!(bots.len(), 1);
        assert_eq!(bots[0]["slug"], "valid");
        assert_eq!(bots[0]["is_first_bot"], true);
        assert_eq!(enrich_list_payload(&json!({})), json!({ "bots": [] }));
    }

    #[test]
    fn partial_html_is_an_accessible_loading_shell() {
        let html = partial_html();
        assert!(html.contains("data-cloud-home-first-bot"));
        assert!(html.contains("role=\"status\""));
        assert!(html.contains("aria-live=\"polite\""));
        assert!(html.contains("aria-busy=\"true\""));
        assert!(html.contains("<noscript>"));
        assert!(html.contains("/cloud/js/cloud-home-first-bot.js"));
        assert!(html.contains("/cloud/css/cloud-home-first-bot.css"));
    }

    #[test]
    fn js_home_module_keeps_identity_storage_free_and_accessible() {
        let js = include_str!("../../../../botui/ui/cloud/js/cloud-home-first-bot.js");
        assert!(!js.contains("localStorage"));
        assert!(!js.contains("sessionStorage"));
        assert!(js.contains("uniqueMarkedIndex"));
        assert!(js.contains("__proto__"));
        assert_eq!(
            js.matches("role=\"status\" aria-live=\"polite\" data-chfb-copy-status")
                .count(),
            2,
            "first bot and tile actions both expose a copy status region"
        );
    }

    #[test]
    fn css_home_shell_keeps_44px_touch_targets() {
        let css = include_str!("../../../../botui/ui/cloud/css/cloud-home-first-bot.css");
        assert!(!css.contains("min-block-size: 40px"));
        assert!(css.contains("min-block-size: 44px"));
    }

    #[test]
    fn list_bots_sql_order_matches_identity_policy() {
        assert_eq!(
            LIST_BOTS_ORDER_SQL,
            "ORDER BY is_default_for_branch DESC, created_at ASC, id ASC"
        );
    }
}
