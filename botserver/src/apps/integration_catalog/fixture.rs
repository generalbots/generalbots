//! Deterministic, idempotent Integrations sample fixture (#4746).
//!
//! The fixture is scoped to the caller's workspace resolved from the selected
//! bot (org/branch/bot/owner). Every row uses a UUID v5 derived from that
//! scope plus a stable key and inserts with `ON CONFLICT (id) DO NOTHING`, so
//! reruns never duplicate rows or overwrite operator edits. Connections use a
//! deterministic Vault path and synthetic non-production credentials; API
//! keys store only a hash, webhooks store their signing secret in Vault, and
//! ETL connectors/jobs stay inside the branch/bot.

use std::collections::HashMap;

use axum::extract::{Extension, Json};
use axum::http::StatusCode;
use botcoresecrets::manager::SecretsManager;
use botintegrations::scope::ConnectionScope;
use botintegrations::secrets::build_connection_path;
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::app_scope::{
    api_error, connection, db_pool, require_workspace_admin, resolve, storage_error, ApiError,
};

const FIXTURE_TIMESTAMP: &str = "2026-01-15T09:00:00Z";
const FIXTURE_WEBHOOK_SECRET: &str = "whsec_fixture_sample_secret";
const FIXTURE_WEATHER_KEY: &str = "fixture-weather-api-key";
const FIXTURE_GITHUB_TOKEN: &str = "fixture-github-token";

#[derive(Debug, Default)]
struct FixtureCounts {
    connections: usize,
    connectors: usize,
    etl_jobs: usize,
    api_keys: usize,
    webhooks: usize,
    deliveries: usize,
}

impl FixtureCounts {
    fn total(&self) -> usize {
        self.connections
            + self.connectors
            + self.etl_jobs
            + self.api_keys
            + self.webhooks
            + self.deliveries
    }
}

fn fixture_id(scope: &ConnectionScope, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!(
            "gb-fixture:{}:{}:{}:{}:integrations:{key}",
            scope.org_id, scope.branch_id, scope.bot_id, scope.owner_user_id()
        )
        .as_bytes(),
    )
}

fn shared_id(scope: &ConnectionScope, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!(
            "gb-fixture:{}:{}:{}:integrations:{key}",
            scope.org_id, scope.branch_id, scope.bot_id
        )
        .as_bytes(),
    )
}

fn insert_connection(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    id: Uuid,
    provider_slug: &str,
    display_name: &str,
    auth_kind: &str,
) -> Result<usize, ApiError> {
    let vault_path = build_connection_path(scope, id);
    let configuration = json!({ "fixture": "integrations-sample", "provider": provider_slug }).to_string();
    diesel::sql_query(
        "INSERT INTO integration_connections \
         (id, org_id, branch_id, bot_id, owner_user_id, provider_slug, display_name, \
          auth_kind, status, vault_path, granted_scopes, visibility, configuration, \
          credential_version, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', $9, $10::jsonb, 'private', \
                 $11::jsonb, 1, $12::timestamptz, $12::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.owner_user_id())
    .bind::<Text, _>(provider_slug)
    .bind::<Text, _>(display_name)
    .bind::<Text, _>(auth_kind)
    .bind::<Text, _>(&vault_path)
    .bind::<Text, _>("[]")
    .bind::<Text, _>(configuration)
    .bind::<Text, _>(FIXTURE_TIMESTAMP)
    .execute(conn)
    .map_err(|error| storage_error("fixture connection", &error.to_string()))
}

struct SampleConnector<'a> {
    key: &'a str,
    name: &'a str,
    connector_type: &'a str,
    description: &'a str,
    auth_config: Value,
    endpoints: Value,
    schedule: &'a str,
}

fn insert_connector(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    sample: &SampleConnector<'_>,
) -> Result<usize, ApiError> {
    let id = shared_id(scope, sample.key);
    let auth_text = sample.auth_config.to_string();
    let endpoints_text = sample.endpoints.to_string();
    diesel::sql_query(
        "INSERT INTO connectors \
         (id, bot_id, branch_id, name, connector_type, description, auth_config, \
          endpoints, schedule, is_active, last_sync_at, last_sync_status, \
          last_test_at, last_test_status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8::jsonb, $9, true, \
                 $10::timestamptz, 'success', $10::timestamptz, 'ok', $10::timestamptz, $10::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(sample.name)
    .bind::<Text, _>(sample.connector_type)
    .bind::<Text, _>(sample.description)
    .bind::<Text, _>(&auth_text)
    .bind::<Text, _>(&endpoints_text)
    .bind::<Text, _>(sample.schedule)
    .bind::<Text, _>(FIXTURE_TIMESTAMP)
    .execute(conn)
    .map_err(|error| storage_error("fixture connector", &error.to_string()))
}

fn seed_rows(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
) -> Result<FixtureCounts, ApiError> {
    let mut counts = FixtureCounts::default();
    let weather_id = fixture_id(scope, "connection-weather");
    counts.connections += insert_connection(
        conn,
        scope,
        weather_id,
        "weather",
        "Sample Weather",
        "api_key",
    )?;
    let github_id = fixture_id(scope, "connection-github");
    counts.connections += insert_connection(
        conn,
        scope,
        github_id,
        "github",
        "Sample GitHub",
        "token",
    )?;

    let source_id = shared_id(scope, "connector-source");
    let destination_id = shared_id(scope, "connector-destination");
    counts.connectors += insert_connector(
        conn,
        scope,
        &SampleConnector {
            key: "connector-source",
            name: "Sample REST source",
            connector_type: "rest_api",
            description: "Deterministic sample connector for ETL previews and sync checks.",
            auth_config: json!({ "base_url": "https://api.example.invalid/v1" }),
            endpoints: json!([{ "name": "Sample resource", "method": "GET", "url": "/v1/sample" }]),
            schedule: "@hourly",
        },
    )?;
    counts.connectors += insert_connector(
        conn,
        scope,
        &SampleConnector {
            key: "connector-destination",
            name: "Sample CSV sink",
            connector_type: "csv",
            description: "Deterministic sample destination connector; writes no external files.",
            auth_config: json!({}),
            endpoints: json!([]),
            schedule: "manual",
        },
    )?;

    let job_id = shared_id(scope, "etl-job");
    let transform = json!({ "mapping": [] }).to_string();
    counts.etl_jobs += diesel::sql_query(
        "INSERT INTO etl_jobs \
         (id, bot_id, branch_id, name, source_connector_id, destination_connector_id, \
          transform_config, schedule, status, last_run_at, last_run_status, run_count, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample ETL sync', $4, $5, $6::jsonb, 'manual', 'completed', \
                 $7::timestamptz, 'success', 1, $7::timestamptz, $7::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(job_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(source_id)
    .bind::<SqlUuid, _>(destination_id)
    .bind::<Text, _>(transform)
    .bind::<Text, _>(FIXTURE_TIMESTAMP)
    .execute(conn)
    .map_err(|error| storage_error("fixture etl job", &error.to_string()))?;

    let api_key_id = fixture_id(scope, "api-key-sample");
    // Derive the fixture secret per scope so the global unique key_hash index
    // never collides when another workspace or user loads the sample fixture.
    let fixture_api_secret = format!("gb_fixture_{}", api_key_id.simple());
    let key_hash = botsettings::settings_credentials::hash_secret(&fixture_api_secret);
    counts.api_keys += diesel::sql_query(
        "INSERT INTO api_keys \
         (id, user_id, name, key_hash, key_prefix, scopes, is_active, created_at) \
         VALUES ($1, $2, 'Sample API key', $3, 'gb_fixture_s', '[\"user\"]'::jsonb, \
                 true, $4::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(api_key_id)
    .bind::<SqlUuid, _>(scope.owner_user_id())
    .bind::<Text, _>(&key_hash)
    .bind::<Text, _>(FIXTURE_TIMESTAMP)
    .execute(conn)
    .map_err(|error| storage_error("fixture api key", &error.to_string()))?;

    let webhook_id = fixture_id(scope, "webhook-sample");
    let vault_path = botsettings::webhook_delivery::webhook_vault_path(webhook_id);
    counts.webhooks += diesel::sql_query(
        "INSERT INTO webhooks \
         (id, user_id, url, events, is_active, secret_vault_path, created_at, updated_at) \
         VALUES ($1, $2, 'https://webhooks.example.invalid/integrations/sample', \
                 '[\"test\",\"action.invoked\",\"sync.completed\"]'::jsonb, true, $3, \
                 $4::timestamptz, $4::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(webhook_id)
    .bind::<SqlUuid, _>(scope.owner_user_id())
    .bind::<Text, _>(&vault_path)
    .bind::<Text, _>(FIXTURE_TIMESTAMP)
    .execute(conn)
    .map_err(|error| storage_error("fixture webhook", &error.to_string()))?;

    let success_id = fixture_id(scope, "delivery-success");
    let failed_id = fixture_id(scope, "delivery-failed");
    let success_payload = json!({ "event": "sync.completed", "fixture": true }).to_string();
    let failed_payload = json!({ "event": "test", "fixture": true }).to_string();
    let deliveries = [
        (
            success_id,
            "sync.completed",
            success_payload,
            "success",
            Some(200_i32),
            Some("{}"),
            "Fixture delivery accepted with HTTP 200.",
        ),
        (
            failed_id,
            "test",
            failed_payload,
            "failed",
            Some(502_i32),
            Some("bad gateway"),
            "Fixture delivery failed with HTTP 502.",
        ),
    ];
    for (id, event, payload, status, code, body, error) in deliveries {
        counts.deliveries += diesel::sql_query(
            "INSERT INTO webhook_deliveries \
             (id, webhook_id, event, payload, signature, status, response_code, \
              response_body, attempt, max_attempts, error, created_at, completed_at) \
             VALUES ($1, $2, $3, $4::jsonb, 'v2=fixture|1700000000|fixture-nonce', $5, \
                     $6, $7, $8, 5, $9, $10::timestamptz, $10::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(webhook_id)
        .bind::<Text, _>(event)
        .bind::<Text, _>(payload)
        .bind::<Text, _>(status)
        .bind::<Nullable<diesel::sql_types::Int4>, _>(code)
        .bind::<Nullable<Text>, _>(body)
        .bind::<diesel::sql_types::Int4, _>(if status == "success" { 1 } else { 5 })
        .bind::<Nullable<Text>, _>(Some(error))
        .bind::<Text, _>(FIXTURE_TIMESTAMP)
        .execute(conn)
        .map_err(|error| storage_error("fixture delivery", &error.to_string()))?;
    }
    Ok(counts)
}

async fn seed_vault_secrets(scope: &ConnectionScope) -> usize {
    let manager = match SecretsManager::get() {
        Ok(manager) if manager.is_enabled() => manager,
        _ => return 0,
    };
    let weather_id = fixture_id(scope, "connection-weather");
    let github_id = fixture_id(scope, "connection-github");
    let webhook_id = fixture_id(scope, "webhook-sample");
    let mut entries: Vec<(String, HashMap<String, String>)> = Vec::new();
    for (path, key, value) in [
        (build_connection_path(scope, weather_id), "api_key", FIXTURE_WEATHER_KEY),
        (build_connection_path(scope, github_id), "token", FIXTURE_GITHUB_TOKEN),
        (
            botsettings::webhook_delivery::webhook_vault_path(webhook_id),
            "secret",
            FIXTURE_WEBHOOK_SECRET,
        ),
    ] {
        let mut fields = HashMap::new();
        fields.insert(key.to_string(), value.to_string());
        entries.push((path, fields));
    }
    let mut written = 0usize;
    for (path, fields) in entries {
        let present = manager
            .get_secret_strict(&path)
            .await
            .map(|values| !values.is_empty())
            .unwrap_or(false);
        if present {
            continue;
        }
        match manager.put_secret(&path, fields).await {
            Ok(()) => written += 1,
            Err(error) => log::warn!("integrations fixture: vault write failed for {path}: {error}"),
        }
    }
    written
}

pub(super) async fn seed(
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let requested_bot = match body.get("bot_id").and_then(Value::as_str) {
        Some(raw) if !raw.trim().is_empty() => Some(Uuid::parse_str(raw.trim()).map_err(|_| {
            api_error(
                StatusCode::BAD_REQUEST,
                "invalid_bot_id",
                "The selected workspace bot id is not valid.",
            )
        })?),
        _ => None,
    };
    let pool = db_pool()?;
    let scope = resolve(pool, &user, requested_bot)?;
    {
        let mut conn = connection(pool)?;
        require_workspace_admin(&mut conn, &user)?;
    }
    let counts = {
        let mut conn = connection(pool)?;
        seed_rows(&mut conn, &scope)?
    };
    let secrets_written = seed_vault_secrets(&scope).await;
    let total = counts.total();
    if total > 0 || secrets_written > 0 {
        log::info!(
            "integrations fixture seeded for branch {} bot {}: {} rows, {} secrets",
            scope.branch_id,
            scope.bot_id,
            total,
            secrets_written
        );
    }
    Ok(Json(json!({
        "fixture": "integrations-sample",
        "org_id": scope.org_id,
        "branch_id": scope.branch_id,
        "bot_id": scope.bot_id,
        "connections_inserted": counts.connections,
        "connectors_inserted": counts.connectors,
        "etl_jobs_inserted": counts.etl_jobs,
        "api_keys_inserted": counts.api_keys,
        "webhooks_inserted": counts.webhooks,
        "deliveries_inserted": counts.deliveries,
        "secrets_written": secrets_written,
        "total_inserted": total,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(org: Uuid, branch: Uuid, bot: Uuid, user: Uuid) -> ConnectionScope {
        ConnectionScope {
            user_id: user,
            org_id: org,
            branch_id: branch,
            bot_id: bot,
        }
    }

    #[test]
    fn fixture_ids_are_deterministic_and_scope_bound() {
        let org = Uuid::from_u128(1);
        let branch = Uuid::from_u128(2);
        let bot = Uuid::from_u128(3);
        let user = Uuid::from_u128(4);
        let first = scope(org, branch, bot, user);
        let same = scope(org, branch, bot, user);
        let other_branch = scope(org, Uuid::from_u128(22), bot, user);
        let other_user = scope(org, branch, bot, Uuid::from_u128(44));
        assert_eq!(fixture_id(&first, "connection-weather"), fixture_id(&same, "connection-weather"));
        assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&other_branch, "connection-weather"));
        assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&other_user, "connection-weather"));
        assert_eq!(shared_id(&first, "etl-job"), shared_id(&same, "etl-job"));
        assert_ne!(shared_id(&first, "etl-job"), shared_id(&other_branch, "etl-job"));
        assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&first, "api-key-sample"));
    }

    #[test]
    fn fixture_total_counts_rows_across_surfaces() {
        let counts = FixtureCounts {
            connections: 2,
            connectors: 2,
            etl_jobs: 1,
            api_keys: 1,
            webhooks: 1,
            deliveries: 2,
        };
        assert_eq!(counts.total(), 9);
    }
}
