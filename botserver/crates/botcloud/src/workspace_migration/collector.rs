//! Server-side workspace inventory collector (#4237).
//!
//! The migration plan must never trust an inventory supplied by the browser.
//! This module reads the real workspace scope from the Cloud database tables
//! (branches, workspace, bots, Drive objects, XRM records, roles/members,
//! scheduled automations and settings) and derives deterministic inventory
//! items, exclusions and unsupported-data records for a dry-run plan.

use super::inventory::{scan_for_secret, sha256_hex};
use super::model::*;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Timestamptz};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct CollectedInventory {
    pub items: Vec<InventoryItem>,
    pub exclusions: Vec<Exclusion>,
    pub unsupported: Vec<UnsupportedData>,
}

#[derive(QueryableByName)]
struct SourceRow {
    #[diesel(sql_type = Text)]
    key: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    updated_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    payload: String,
    #[diesel(sql_type = BigInt)]
    bytes: i64,
}

fn secret_bearing_key(key: &str) -> bool {
    let mut map = serde_json::Map::new();
    map.insert(key.to_string(), Value::String("non-empty".to_string()));
    scan_for_secret(&Value::Object(map)).is_some()
}

fn strip_secret_fields(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                if secret_bearing_key(&key) {
                    map.remove(&key);
                } else if let Some(child) = map.get_mut(&key) {
                    strip_secret_fields(child);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_secret_fields(item);
            }
        }
        _ => {}
    }
}

fn safe_metadata(table: &str, payload: &Value) -> Value {
    const SAFE_KEYS: &[&str] = &[
        "id",
        "name",
        "title",
        "slug",
        "domain",
        "status",
        "file_type",
        "mime_type",
        "scope",
        "role",
        "config_key",
        "enabled",
        "is_active",
        "origin",
        "provider",
        "resource_type",
        "store_item_id",
        "workspace_id",
        "bot_id",
        "category_slug",
    ];
    let mut metadata = serde_json::Map::new();
    metadata.insert("source_table".to_string(), Value::String(table.to_string()));
    if let Value::Object(map) = payload {
        for key in SAFE_KEYS {
            if let Some(value) = map.get(*key) {
                if !value.is_null() {
                    let clean = match value {
                        Value::String(text) if text.chars().count() > 160 => {
                            Value::String(text.chars().take(160).collect())
                        }
                        Value::Array(_) | Value::Object(_) => Value::Null,
                        other => other.clone(),
                    };
                    if !clean.is_null() {
                        metadata.insert((*key).to_string(), clean);
                    }
                }
            }
        }
    }
    Value::Object(metadata)
}

fn parse_payload(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap_or(Value::Null)
}

fn item_from_row(
    source: &SourceScope,
    category: InventoryCategory,
    key: String,
    table: &str,
    row: SourceRow,
    metadata_override: Option<Value>,
) -> InventoryItem {
    let mut payload = parse_payload(&row.payload);
    strip_secret_fields(&mut payload);
    let canonical = serde_json::to_vec(&payload).unwrap_or_default();
    let digest = sha256_hex(&canonical);
    let metadata = metadata_override.unwrap_or_else(|| safe_metadata(table, &payload));
    InventoryItem {
        category,
        key,
        digest,
        bytes: u64::try_from(row.bytes.max(0)).unwrap_or(0),
        version: Some("db".to_string()),
        updated_at: row.updated_at,
        owner_org_id: source.org_id,
        owner_branch_id: source.branch_id,
        owner_workspace_id: source.workspace_id,
        metadata,
    }
}

fn load_scope_org(conn: &mut PgConnection, sql: &str, org: Uuid) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .load::<SourceRow>(conn)
}

fn load_scope_one(
    conn: &mut PgConnection,
    sql: &str,
    org: Uuid,
    branch: Uuid,
) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<SourceRow>(conn)
}

fn load_scope_org_ws(
    conn: &mut PgConnection,
    sql: &str,
    org: Uuid,
    workspace: Uuid,
) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(workspace)
        .load::<SourceRow>(conn)
}

fn load_scope_three(
    conn: &mut PgConnection,
    sql: &str,
    org: Uuid,
    branch: Uuid,
    workspace: Uuid,
) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(workspace)
        .load::<SourceRow>(conn)
}

fn load_scope_ws(
    conn: &mut PgConnection,
    sql: &str,
    workspace: Uuid,
) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(workspace)
        .load::<SourceRow>(conn)
}

fn load_scope_branch(
    conn: &mut PgConnection,
    sql: &str,
    branch: Uuid,
) -> QueryResult<Vec<SourceRow>> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<SourceRow>(conn)
}

/// Collects the actual workspace scope from the database. All rows are scoped
/// to the organization and branch named by `source`, and workspace-scoped
/// tables also require the workspace id. Secret-bearing configuration keys are
/// excluded from the copy and recorded as explicit exclusions instead of
/// leaking a raw value into the manifest.
pub fn collect_inventory(
    conn: &mut PgConnection,
    source: &SourceScope,
    _now: DateTime<Utc>,
) -> QueryResult<CollectedInventory> {
    let mut out = CollectedInventory::default();

    // Branches and the selected workspace row.
    let branches = load_scope_one(
        conn,
        "SELECT b.id::text AS key, b.updated_at AS updated_at, to_jsonb(b)::text AS payload, \
                octet_length(to_jsonb(b)::text)::bigint AS bytes \
         FROM branches b WHERE b.org_id = $1 AND b.id = $2 ORDER BY b.id",
        source.org_id,
        source.branch_id,
    )?;
    for row in branches {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Branches,
            format!("branch:{}", row.key),
            "branches",
            row,
            None,
        ));
    }
    let workspaces = load_scope_three(
        conn,
        "SELECT w.id::text AS key, w.updated_at AS updated_at, to_jsonb(w)::text AS payload, \
                octet_length(to_jsonb(w)::text)::bigint AS bytes \
         FROM cloud_workspaces w WHERE w.org_id = $1 AND w.branch_id = $2 AND w.id = $3 ORDER BY w.id",
        source.org_id,
        source.branch_id,
        source.workspace_id,
    )?;
    for row in workspaces {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Branches,
            format!("workspace:{}", row.key),
            "cloud_workspaces",
            row,
            None,
        ));
    }

    // Bots, published URLs and bot slug aliases.
    let bots = load_scope_one(
        conn,
        "SELECT b.id::text AS key, b.updated_at AS updated_at, to_jsonb(b)::text AS payload, \
                octet_length(to_jsonb(b)::text)::bigint AS bytes \
         FROM bots b WHERE b.org_id = $1 AND b.branch_id = $2 ORDER BY b.id",
        source.org_id,
        source.branch_id,
    )?;
    let mut slugs = Vec::new();
    for row in bots {
        let payload = parse_payload(&row.payload);
        if let Some(slug) = payload.get("slug").and_then(Value::as_str) {
            if !slug.trim().is_empty() {
                slugs.push((slug.trim().to_string(), row.key.clone()));
            }
        }
        out.items.push(item_from_row(
            source,
            InventoryCategory::Bots,
            format!("bot:{}", row.key),
            "bots",
            row,
            None,
        ));
    }
    for (slug, bot_id) in slugs {
        let digest = sha256_hex(format!("alias:{slug}:{bot_id}").as_bytes());
        out.items.push(InventoryItem {
            category: InventoryCategory::Aliases,
            key: format!("alias:{slug}:{bot_id}"),
            digest,
            bytes: slug.len() as u64,
            version: Some("db".to_string()),
            updated_at: None,
            owner_org_id: source.org_id,
            owner_branch_id: source.branch_id,
            owner_workspace_id: source.workspace_id,
            metadata: json!({"source_table": "bots", "slug": slug, "bot_id": bot_id}),
        });
    }
    let domains = load_scope_one(
        conn,
        "SELECT d.id::text AS key, d.updated_at AS updated_at, to_jsonb(d)::text AS payload, \
                octet_length(to_jsonb(d)::text)::bigint AS bytes \
         FROM bot_domains d \
         WHERE d.branch_id = $2 AND (d.org_id = $1 OR d.org_id IS NULL) \
           AND d.bot_id IN (SELECT id FROM bots WHERE org_id = $1 AND branch_id = $2) \
         ORDER BY d.id",
        source.org_id,
        source.branch_id,
    )?;
    for row in domains {
        let payload = parse_payload(&row.payload);
        let domain = payload
            .get("domain")
            .and_then(Value::as_str)
            .unwrap_or(row.key.as_str())
            .to_string();
        out.items.push(item_from_row(
            source,
            InventoryCategory::PublishedUrls,
            format!("url:{domain}:{}", row.key),
            "bot_domains",
            row,
            None,
        ));
    }

    // Members and roles: workspace members plus organization role bindings.
    let workspace_members = load_scope_ws(
        conn,
        "SELECT m.id::text AS key, NULL::timestamptz AS updated_at, \
                to_jsonb(m)::text AS payload, octet_length(to_jsonb(m)::text)::bigint AS bytes \
         FROM workspace_members m WHERE m.workspace_id = $1 ORDER BY m.id",
        source.workspace_id,
    )?;
    for row in workspace_members {
        out.items.push(item_from_row(
            source,
            InventoryCategory::MembersRoles,
            format!("member:workspace:{}", row.key),
            "workspace_members",
            row,
            None,
        ));
    }
    let org_members = load_scope_org(
        conn,
        "SELECT m.id::text AS key, m.joined_at AS updated_at, to_jsonb(m)::text AS payload, \
                octet_length(to_jsonb(m)::text)::bigint AS bytes \
         FROM user_organizations m WHERE m.org_id = $1 ORDER BY m.id",
        source.org_id,
    )?;
    for row in org_members {
        out.items.push(item_from_row(
            source,
            InventoryCategory::MembersRoles,
            format!("member:org:{}", row.key),
            "user_organizations",
            row,
            None,
        ));
    }

    // Drive objects (branch scoped). A symlink/device row is recorded as
    // unsupported instead of being silently omitted.
    let drive = load_scope_branch(
        conn,
        "SELECT d.id::text AS key, d.updated_at AS updated_at, to_jsonb(d)::text AS payload, \
                octet_length(to_jsonb(d)::text)::bigint AS bytes \
         FROM drive_files d WHERE d.branch_id = $1 ORDER BY d.file_path, d.id",
        source.branch_id,
    )?;
    for row in drive {
        let payload = parse_payload(&row.payload);
        let file_type = payload
            .get("file_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(file_type.as_str(), "symlink" | "device" | "socket") {
            out.unsupported.push(UnsupportedData {
                category: InventoryCategory::DriveObjects,
                key: format!("drive:{}", row.key),
                reason: format!("unsupported drive object type `{file_type}`"),
                owner: "customer_owner".to_string(),
            });
            continue;
        }
        let file_path = payload
            .get("file_path")
            .and_then(Value::as_str)
            .unwrap_or(row.key.as_str())
            .to_string();
        out.items.push(item_from_row(
            source,
            InventoryCategory::DriveObjects,
            format!("drive:{file_path}:{}", row.key),
            "drive_files",
            row,
            None,
        ));
    }

    // Structured workspace resources.
    let resources = load_scope_org_ws(
        conn,
        "SELECT r.id::text AS key, r.updated_at AS updated_at, to_jsonb(r)::text AS payload, \
                octet_length(to_jsonb(r)::text)::bigint AS bytes \
         FROM workspace_resources r WHERE r.org_id = $1 AND r.workspace_id = $2 ORDER BY r.id",
        source.org_id,
        source.workspace_id,
    )?;
    for row in resources {
        out.items.push(item_from_row(
            source,
            InventoryCategory::StructuredRecords,
            format!("resource:{}", row.key),
            "workspace_resources",
            row,
            None,
        ));
    }

    // XRM records scoped to the branch.
    for (table, prefix) in [
        ("xrm_contacts", "contact"),
        ("xrm_accounts", "account"),
        ("xrm_deals", "deal"),
        ("xrm_leads", "lead"),
        ("xrm_opportunities", "opportunity"),
        ("xrm_activities", "activity"),
    ] {
        let sql = format!(
            "SELECT x.id::text AS key, {timestamp} AS updated_at, to_jsonb(x)::text AS payload, \
                    octet_length(to_jsonb(x)::text)::bigint AS bytes \
             FROM {table} x WHERE x.org_id = $1 AND x.branch_id = $2 ORDER BY x.id",
            timestamp = if table == "xrm_activities" {
                "x.created_at"
            } else {
                "x.updated_at"
            }
        );
        let rows = load_scope_one(conn, &sql, source.org_id, source.branch_id)?;
        for row in rows {
            out.items.push(item_from_row(
                source,
                InventoryCategory::Xrm,
                format!("xrm:{prefix}:{}", row.key),
                table,
                row,
                None,
            ));
        }
    }

    // Conversations.
    let sessions = load_scope_branch(
        conn,
        "SELECT s.id::text AS key, s.updated_at AS updated_at, to_jsonb(s)::text AS payload, \
                octet_length(to_jsonb(s)::text)::bigint AS bytes \
         FROM user_sessions s WHERE s.branch_id = $1 ORDER BY s.id",
        source.branch_id,
    )?;
    for row in sessions {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Conversations,
            format!("chat:session:{}", row.key),
            "user_sessions",
            row,
            None,
        ));
    }

    // Scheduled and automation objects.
    let automations = load_scope_branch(
        conn,
        "SELECT a.id::text AS key, a.created_at AS updated_at, to_jsonb(a)::text AS payload, \
                octet_length(to_jsonb(a)::text)::bigint AS bytes \
         FROM system_automations a WHERE a.branch_id = $1 ORDER BY a.id",
        source.branch_id,
    )?;
    for row in automations {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Automations,
            format!("cron:{}", row.key),
            "system_automations",
            row,
            None,
        ));
    }
    let schedules = load_scope_one(
        conn,
        "SELECT s.id::text AS key, s.updated_at AS updated_at, to_jsonb(s)::text AS payload, \
                octet_length(to_jsonb(s)::text)::bigint AS bytes \
         FROM agent_schedules s \
         WHERE s.branch_id = $2 AND (s.org_id = $1 OR s.org_id IS NULL) ORDER BY s.id",
        source.org_id,
        source.branch_id,
    )?;
    for row in schedules {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Automations,
            format!("schedule:agent:{}", row.key),
            "agent_schedules",
            row,
            None,
        ));
    }
    let scheduled_emails = load_scope_branch(
        conn,
        "SELECT e.id::text AS key, e.scheduled_at AS updated_at, to_jsonb(e)::text AS payload, \
                octet_length(to_jsonb(e)::text)::bigint AS bytes \
         FROM scheduled_emails e WHERE e.branch_id = $1 ORDER BY e.id",
        source.branch_id,
    )?;
    for row in scheduled_emails {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Automations,
            format!("schedule:email:{}", row.key),
            "scheduled_emails",
            row,
            None,
        ));
    }
    let scheduled_meetings = load_scope_branch(
        conn,
        "SELECT m.id::text AS key, m.updated_at AS updated_at, to_jsonb(m)::text AS payload, \
                octet_length(to_jsonb(m)::text)::bigint AS bytes \
         FROM scheduled_meetings m WHERE m.branch_id = $1 ORDER BY m.id",
        source.branch_id,
    )?;
    for row in scheduled_meetings {
        out.items.push(item_from_row(
            source,
            InventoryCategory::Automations,
            format!("schedule:meeting:{}", row.key),
            "scheduled_meetings",
            row,
            None,
        ));
    }

    // Model settings and integrations live in bot_configuration. Secret-bearing
    // keys are explicitly excluded; the manifest keeps only the configuration
    // key and a content digest, never the value.
    let configs = load_scope_branch(
        conn,
        "SELECT c.id::text AS key, c.updated_at AS updated_at, to_jsonb(c)::text AS payload, \
                octet_length(to_jsonb(c)::text)::bigint AS bytes \
         FROM bot_configuration c WHERE c.branch_id = $1 ORDER BY c.bot_id, c.config_key, c.id",
        source.branch_id,
    )?;
    for row in configs {
        let payload = parse_payload(&row.payload);
        let config_key = payload
            .get("config_key")
            .and_then(Value::as_str)
            .unwrap_or(row.key.as_str())
            .to_string();
        let bot_id = payload
            .get("bot_id")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        if secret_bearing_key(&config_key) {
            out.exclusions.push(Exclusion {
                category: InventoryCategory::Integrations,
                key: format!("config:{bot_id}:{config_key}"),
                reason: "secret-bearing setting stays in the approved secret store; rebind with a credential binding".to_string(),
            });
            continue;
        }
        let normalized = config_key.to_ascii_lowercase();
        let category = if normalized.contains("model")
            || normalized.contains("llm")
            || normalized.contains("provider")
            || normalized.contains("context")
            || normalized.contains("ai")
        {
            InventoryCategory::ModelSettings
        } else {
            InventoryCategory::Integrations
        };
        let key_prefix = match category {
            InventoryCategory::ModelSettings => "model",
            _ => "integration",
        };
        let metadata = json!({
            "source_table": "bot_configuration",
            "config_key": config_key,
            "bot_id": bot_id,
        });
        out.items.push(item_from_row(
            source,
            category,
            format!("{key_prefix}:{bot_id}:{config_key}:{}", row.key),
            "bot_configuration",
            row,
            Some(metadata),
        ));
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_metadata_never_carries_values_or_secret_fields() {
        let payload = json!({
            "id": "abc",
            "email": "private@example.test",
            "config_key": "llm.api_key",
            "config_value": "raw-secret-value",
            "token": "raw-token",
            "name": "Workspace",
            "status": "active"
        });
        let metadata = safe_metadata("bot_configuration", &payload);
        let text = metadata.to_string();
        assert!(text.contains("Workspace"));
        assert!(text.contains("active"));
        assert!(!text.contains("raw-secret-value"));
        assert!(!text.contains("raw-token"));
        assert!(!text.contains("private@example.test"));
        assert_eq!(scan_for_secret(&metadata), None);
    }

    #[test]
    fn secret_config_keys_are_recognized_but_references_are_allowed() {
        assert!(secret_bearing_key("llm.api_key"));
        assert!(secret_bearing_key("smtp_password"));
        assert!(secret_bearing_key("clientSecret"));
        assert!(!secret_bearing_key("llm.model"));
        assert!(!secret_bearing_key("secret_ref"));
        assert!(!secret_bearing_key("credential_path"));
    }

    #[test]
    fn stripping_removes_nested_secret_fields_from_digests() {
        let mut value = json!({
            "id": "1",
            "nested": {"password": "raw", "label": "keep"},
            "items": [{"access_token": "raw-token", "name": "ok"}]
        });
        strip_secret_fields(&mut value);
        let text = value.to_string();
        assert!(!text.contains("raw"));
        assert!(text.contains("keep"));
        assert!(text.contains("ok"));
    }
}
