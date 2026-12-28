//! Deterministic, idempotent Vault sample fixture (#4784).
//!
//! The fixture seeds metadata-only credentials, a share and audit history in
//! the caller's organization. No secret values enter the database: one reveal
//! target may receive a generated synthetic value written only to Vault KV
//! when the secrets manager is healthy. Re-running never duplicates rows.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Array, Bool, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botcoresecrets::SecretsManager;
use botsecurity::auth::AuthenticatedUser;

use super::models::{
    audit, caller_org, db_error, error, request_ip, vault_path_for, ApiError, AuditEvent,
};

pub const REVEAL_KEY: &str = "reveal-target";

#[derive(Debug, Clone, Copy)]
pub struct FixtureItemSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub environment: &'static str,
    pub username: Option<&'static str>,
    pub url: Option<&'static str>,
    pub notes: &'static str,
    pub status: &'static str,
    pub tags: &'static [&'static str],
}

pub const FIXTURE_ITEMS: &[FixtureItemSpec] = &[
    FixtureItemSpec {
        key: "mail-gateway",
        name: "Sample Mail Gateway",
        category: "service",
        environment: "prod",
        username: Some("sample-mail-user"),
        url: Some("https://mail.example.test"),
        notes: "Synthetic sample credential metadata; values stay in Vault.",
        status: "active",
        tags: &["sample", "mail"],
    },
    FixtureItemSpec {
        key: "llm-provider",
        name: "Sample LLM Provider",
        category: "llm",
        environment: "staging",
        username: Some("sample-llm-user"),
        url: Some("https://llm.example.test/v1"),
        notes: "Synthetic sample provider metadata.",
        status: "active",
        tags: &["sample", "llm"],
    },
    FixtureItemSpec {
        key: "billing-portal",
        name: "Sample Billing Portal",
        category: "finance",
        environment: "prod",
        username: Some("sample-billing-user"),
        url: Some("https://billing.example.test"),
        notes: "Synthetic sample finance record needing review.",
        status: "expired",
        tags: &["sample", "finance"],
    },
    FixtureItemSpec {
        key: "legacy-archive",
        name: "Sample Legacy Archive",
        category: "other",
        environment: "test",
        username: None,
        url: None,
        notes: "Synthetic archived sample metadata.",
        status: "archived",
        tags: &["sample", "archive"],
    },
    FixtureItemSpec {
        key: REVEAL_KEY,
        name: "Sample Reveal Target",
        category: "app",
        environment: "test",
        username: Some("sample-reveal-user"),
        url: Some("https://app.example.test"),
        notes: "Synthetic reveal target; any secret value lives only in Vault.",
        status: "active",
        tags: &["sample", "reveal"],
    },
];

pub const FIXTURE_SHARES: &[(&str, &str)] = &[
    ("mail-gateway", "viewer"),
    ("llm-provider", "revealer"),
];

#[derive(Debug, QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

#[derive(Debug)]
pub struct SeedOutcome {
    pub items_inserted: usize,
    pub items_existing: usize,
    pub shares_inserted: usize,
    pub events_inserted: usize,
    pub share_target: Option<Uuid>,
}

pub fn fixture_item_id(org: Uuid, branch: Option<Uuid>, key: &str) -> Uuid {
    let branch_key = branch.map(|id| id.to_string()).unwrap_or_else(|| "none".to_string());
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("vault-fixture:{org}:{branch_key}:{key}").as_bytes(),
    )
}

pub(crate) fn fixture_metadata(spec: &FixtureItemSpec) -> Value {
    if spec.category == "llm" {
        return json!({
            "fixture": "vault-sample",
            "key": spec.key,
            "provider": "sample-llm",
            "base_url": "https://llm.example.test/v1",
            "models": ["sample-small"],
            "default_model": "sample-small",
        });
    }
    json!({ "fixture": "vault-sample", "key": spec.key })
}

fn find_share_target(
    conn: &mut PgConnection,
    org: Uuid,
    owner: Uuid,
) -> Result<Option<Uuid>, String> {
    let rows: Vec<IdRow> = diesel::sql_query(
        "SELECT user_id AS id FROM user_organizations \
         WHERE org_id = $1 AND user_id <> $2 ORDER BY user_id ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(owner)
    .load(conn)
    .map_err(|e| format!("share target lookup failed: {e}"))?;
    Ok(rows.into_iter().next().map(|row| row.id))
}

fn insert_fixture_event(
    conn: &mut PgConnection,
    item_id: Uuid,
    org: Uuid,
    actor: Uuid,
    action: &str,
    reason: Option<&str>,
    fixture_key: &str,
    metadata: Value,
) -> Result<usize, diesel::result::Error> {
    diesel::sql_query(
        "INSERT INTO vault_item_events \
         (item_id, org_id, actor_user_id, action, allowed, reason, metadata) \
         SELECT $1, $2, $3, $4, TRUE, $5, $6 \
         WHERE NOT EXISTS ( \
           SELECT 1 FROM vault_item_events \
           WHERE item_id = $1 AND org_id = $2 AND metadata ->> 'fixture_key' = $7 \
         )",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(actor)
    .bind::<Text, _>(action)
    .bind::<Nullable<Text>, _>(reason.map(str::to_string))
    .bind::<Jsonb, _>(metadata)
    .bind::<Text, _>(fixture_key)
    .execute(conn)
}

pub fn seed_fixture_db(
    conn: &mut PgConnection,
    org: Uuid,
    branch: Option<Uuid>,
    owner: Uuid,
) -> Result<SeedOutcome, String> {
    let mut items_inserted = 0usize;
    let mut items_existing = 0usize;
    let mut shares_inserted = 0usize;
    let mut events_inserted = 0usize;

    for spec in FIXTURE_ITEMS {
        let id = fixture_item_id(org, branch, spec.key);
        let path = vault_path_for(id);
        let tags: Vec<Option<String>> = spec.tags.iter().map(|tag| Some((*tag).to_string())).collect();
        let changed = diesel::sql_query(
            "INSERT INTO vault_items \
             (id, org_id, branch_id, owner_user_id, name, category, environment, \
              username, url, notes, status, credential_version, tags, metadata, vault_path, \
              secret_present) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 1, $12, $13, $14, FALSE) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(org)
        .bind::<Nullable<SqlUuid>, _>(branch)
        .bind::<SqlUuid, _>(owner)
        .bind::<Text, _>(spec.name)
        .bind::<Text, _>(spec.category)
        .bind::<Text, _>(spec.environment)
        .bind::<Nullable<Text>, _>(spec.username.map(str::to_string))
        .bind::<Nullable<Text>, _>(spec.url.map(str::to_string))
        .bind::<Text, _>(spec.notes)
        .bind::<Text, _>(spec.status)
        .bind::<Nullable<Array<Nullable<Text>>>, _>(if tags.is_empty() { None } else { Some(tags) })
        .bind::<Jsonb, _>(fixture_metadata(spec))
        .bind::<Text, _>(&path)
        .execute(conn)
        .map_err(|e| format!("fixture item {} failed: {e}", spec.key))?;
        if changed > 0 {
            items_inserted += 1;
        } else {
            items_existing += 1;
        }

        let fixture_key = format!("create:{}", spec.key);
        events_inserted += insert_fixture_event(
            conn,
            id,
            org,
            owner,
            "create",
            None,
            &fixture_key,
            json!({ "fixture_key": fixture_key.clone(), "category": spec.category }),
        )
        .map_err(|e| format!("fixture event {} failed: {e}", spec.key))?;
    }

    let share_target = find_share_target(conn, org, owner)?;
    if let Some(target) = share_target {
        for &(key, role) in FIXTURE_SHARES {
            let item_id = fixture_item_id(org, branch, key);
            let changed = diesel::sql_query(
                "INSERT INTO vault_item_shares (item_id, user_id, role) VALUES ($1, $2, $3) \
                 ON CONFLICT (item_id, user_id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(item_id)
            .bind::<SqlUuid, _>(target)
            .bind::<Text, _>(role)
            .execute(conn)
            .map_err(|e| format!("fixture share {key} failed: {e}"))?;
            if changed > 0 {
                shares_inserted += 1;
            }
            let fixture_key = format!("share:{key}");
            events_inserted += insert_fixture_event(
                conn,
                item_id,
                org,
                owner,
                "share",
                None,
                &fixture_key,
                json!({
                    "fixture_key": fixture_key.clone(),
                    "target_user_id": target,
                    "role": role,
                }),
            )
            .map_err(|e| format!("fixture share event {key} failed: {e}"))?;
        }
    }

    Ok(SeedOutcome {
        items_inserted,
        items_existing,
        shares_inserted,
        events_inserted,
        share_target,
    })
}

fn resolve_branch(conn: &mut PgConnection, org: Uuid) -> Result<Option<Uuid>, diesel::result::Error> {
    let rows: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM branches WHERE org_id = $1 ORDER BY created_at ASC, id ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(org)
    .load(conn)?;
    Ok(rows.into_iter().next().map(|row| row.id))
}

fn item_secret_present(
    conn: &mut PgConnection,
    org: Uuid,
    item_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let rows: Vec<BoolRow> = diesel::sql_query(
        "SELECT secret_present AS present FROM vault_items WHERE id = $1 AND org_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org)
    .load(conn)?;
    Ok(rows.into_iter().next().map(|row| row.present).unwrap_or(false))
}

/// Seeds the dedicated sample tenant when it already exists (called from the
/// sampledata boot hook). Returns `Ok(None)` when no sample tenant is present.
pub fn seed_sample_tenant(conn: &mut PgConnection) -> Result<Option<SeedOutcome>, String> {
    let orgs: Vec<IdRow> = diesel::sql_query(
        "SELECT org_id AS id FROM organizations WHERE slug = 'sample' ORDER BY created_at ASC LIMIT 1",
    )
    .load(conn)
    .map_err(|e| format!("sample organization lookup failed: {e}"))?;
    let Some(org) = orgs.into_iter().next().map(|row| row.id) else {
        return Ok(None);
    };
    let owners: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM users WHERE lower(email) = 'user@sample.com' LIMIT 1",
    )
    .load(conn)
    .map_err(|e| format!("sample owner lookup failed: {e}"))?;
    let Some(owner) = owners.into_iter().next().map(|row| row.id) else {
        return Ok(None);
    };
    let branch = resolve_branch(conn, org).map_err(|e| format!("sample branch lookup failed: {e}"))?;
    seed_fixture_db(conn, org, branch, owner).map(Some)
}

pub async fn seed_fixture(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    if !user.is_admin() {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let branch = resolve_branch(&mut conn, org).map_err(db_error)?;
    let outcome = seed_fixture_db(&mut conn, org, branch, user.user_id).map_err(|e| {
        log::warn!("vault: fixture seed failed: {e}");
        error(StatusCode::INTERNAL_SERVER_ERROR, "database_unavailable")
    })?;

    let mut secrets_written = 0usize;
    let reveal_id = fixture_item_id(org, branch, REVEAL_KEY);
    if !item_secret_present(&mut conn, org, reveal_id).map_err(db_error)? {
        if let Ok(manager) = SecretsManager::from_env() {
            if manager.is_enabled() {
                let mut fields = HashMap::new();
                fields.insert("username".to_string(), "sample-reveal-user".to_string());
                fields.insert(
                    "password".to_string(),
                    format!("sample-{}", Uuid::new_v4().simple()),
                );
                let path = vault_path_for(reveal_id);
                match manager.put_secret(&path, fields).await {
                    Ok(()) => {
                        let updated = diesel::sql_query(
                            "UPDATE vault_items SET secret_present = TRUE, updated_at = now() \
                             WHERE id = $1 AND org_id = $2",
                        )
                        .bind::<SqlUuid, _>(reveal_id)
                        .bind::<SqlUuid, _>(org)
                        .execute(&mut conn)
                        .map_err(db_error)?;
                        if updated > 0 {
                            secrets_written = 1;
                        }
                    }
                    Err(e) => log::warn!("vault: fixture could not write synthetic secret: {e}"),
                }
            }
        }
    }

    if outcome.items_inserted + outcome.shares_inserted + outcome.events_inserted + secrets_written > 0 {
        audit(
            &mut conn,
            AuditEvent {
                item_id: None,
                org_id: org,
                user: Some(&user),
                action: "fixture",
                allowed: true,
                reason: None,
                ip: request_ip(&headers).as_deref(),
                metadata: json!({
                    "items_inserted": outcome.items_inserted,
                    "shares_inserted": outcome.shares_inserted,
                    "events_inserted": outcome.events_inserted,
                    "secrets_written": secrets_written,
                }),
            },
        );
    }

    Ok(Json(json!({
        "org_id": org,
        "branch_id": branch,
        "items_inserted": outcome.items_inserted,
        "items_existing": outcome.items_existing,
        "shares_inserted": outcome.shares_inserted,
        "events_inserted": outcome.events_inserted,
        "secrets_written": secrets_written,
        "share_target_user_id": outcome.share_target,
    })))
}
