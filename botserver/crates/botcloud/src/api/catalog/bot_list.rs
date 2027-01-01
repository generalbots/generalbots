//! Bot list SQL selection and Home identity enrichment (#4231/#4232).
//!
//! `GET /api/cloud/bots` keeps its existing API fields while adding the
//! shared first/current/newest identity markers from `home_first_bot`.

use crate::cloud_ui::home_first_bot::{enrich_list_payload, LIST_BOTS_ORDER_SQL};
use serde_json::Value;
use uuid::Uuid;

// #4232 — include the latest additional-bot provisioning state without
// changing the existing list contract. Pending tiles can be recovered by
// creation ID after a refresh; failed tiles offer the same-ID retry.
const BOT_LIST_SELECT: &str = "SELECT b.id, b.name, branch.org_id, b.created_at, COALESCE(b.slug, '') AS slug, b.description, COALESCE(b.is_active, false) AS is_active, \
    b.is_public, b.is_default_for_branch, p.id AS creation_id, p.status AS provisioning_status, b.branch_id \
    FROM bots b LEFT JOIN branches branch ON branch.id = b.branch_id LEFT JOIN LATERAL ( \
        SELECT id, status FROM cloud_bot_provisions WHERE bot_id = b.id \
        ORDER BY created_at DESC LIMIT 1 \
    ) p ON true";

pub(super) fn query(branch: Option<Uuid>) -> String {
    // Wrap the joined row so the shared ordering policy can use its canonical
    // unqualified column names without colliding with branches/provision ids.
    let listed = format!("SELECT * FROM ({BOT_LIST_SELECT}) AS listed");
    match branch {
        Some(branch_id) => format!("{listed} WHERE branch_id = $1 {LIST_BOTS_ORDER_SQL}"),
        None => format!("{listed} {LIST_BOTS_ORDER_SQL}"),
    }
}

pub(super) fn enrich(rows: Vec<Value>) -> Value {
    // Enrichment adds identity/role fields; keep the existing API fields that
    // the Cloud workspace filter and provisioning tiles rely on.
    let mut extras: std::collections::HashMap<String, serde_json::Map<String, Value>> =
        std::collections::HashMap::new();
    for row in &rows {
        let Some(id) = row.get("id").and_then(Value::as_str) else {
            continue;
        };
        let mut passthrough = serde_json::Map::new();
        for key in ["org_id", "is_public", "creation_id", "provisioning_status"] {
            if let Some(value) = row.get(key) {
                passthrough.insert(key.to_string(), value.clone());
            }
        }
        extras.insert(id.to_string(), passthrough);
    }
    let mut enriched = enrich_list_payload(&serde_json::json!({ "bots": rows }));
    if let Some(bots) = enriched
        .get_mut("bots")
        .and_then(Value::as_array_mut)
    {
        for bot in bots {
            let Some(id) = bot.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(passthrough) = extras.get(id) else {
                continue;
            };
            let Some(target) = bot.as_object_mut() else {
                continue;
            };
            for (key, value) in passthrough {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    enriched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_query_uses_the_shared_identity_order_not_name() {
        let query = query(Some(Uuid::nil()));
        assert!(query.contains(LIST_BOTS_ORDER_SQL));
        assert!(!query.contains("ORDER BY b.name"));
        assert!(query.contains("WHERE branch_id = $1"));
    }

    #[test]
    fn enrichment_marks_first_and_new_second_bot_and_keeps_workspace_fields() {
        let org = Uuid::new_v4();
        let payload = enrich(vec![
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000002",
                "name": "Second",
                "slug": "second",
                "org_id": org,
                "is_public": true,
                "is_default_for_branch": false,
                "is_active": true,
                "created_at": "2026-01-02T00:00:00Z",
                "creation_id": "00000000-0000-0000-0000-000000000022",
                "provisioning_status": "ready"
            }),
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000001",
                "name": "First",
                "slug": "first",
                "org_id": org,
                "is_public": false,
                "is_default_for_branch": true,
                "is_active": true,
                "created_at": "2026-01-01T00:00:00Z"
            }),
        ]);
        let bots = payload["bots"].as_array().expect("bots array");
        assert_eq!(bots.len(), 2);
        assert_eq!(bots[0]["slug"], "first");
        assert_eq!(bots[0]["is_first_bot"], true);
        assert_eq!(bots[0]["role"], "first");
        assert_eq!(bots[0]["org_id"], serde_json::json!(org));
        assert_eq!(bots[1]["slug"], "second");
        assert_eq!(bots[1]["is_newest_bot"], true);
        assert_eq!(bots[1]["role"], "new");
        assert_eq!(bots[1]["org_id"], serde_json::json!(org));
        assert_eq!(bots[1]["is_public"], true);
        assert_eq!(bots[1]["provisioning_status"], "ready");
    }
}
