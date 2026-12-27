//! #3535 — what the o365 app can honestly say about each service.
//!
//! The old UI inferred "Connected" from a successful list request and stamped
//! "Last Sync" with the browser clock, so an empty list looked like a healthy
//! account and the timestamp was really "when this page loaded". This module
//! reports the two facts separately, from the stores that hold them:
//!
//! * connection truth comes from `external_drive_connections`, the same rows the
//!   sync engine and the Drive app use — never from an HTTP 200 on a list;
//! * sync truth is the row count and newest `synced_at` in each service's store.
//!
//! Services without a change feed (Calendar, Teams) and SharePoint's on-demand
//! import are reported as `on_demand` / `none` instead of pretending a scheduled
//! sync exists. A deployment with no Microsoft OAuth client reports
//! `not_configured`, mirroring the 501 the connect endpoint already returns.

use axum::http::HeaderMap;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use botdrive::external::db::{self as external_db, ConnectionStatus};
use botdrive::external::types::Provider;

use crate::db;
use crate::storage;

/// One row of the o365 service table shown by the app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatus {
    /// Stable id used by the suite tabs: `sharepoint`, `calendar`, `onedrive`,
    /// `teams`.
    pub service: String,
    /// Human label (a product name, not translated prose).
    pub label: String,
    /// `connected` | `not_connected` | `not_configured` | `reconnect_required`
    /// | `error` | `not_synced`.
    pub state: String,
    /// True when this deployment registered an OAuth client for the provider
    /// that would serve this service.
    pub configured: bool,
    /// `change_feed` (OneDrive), `on_demand` (SharePoint) or `none`
    /// (Calendar/Teams).
    pub sync_mode: String,
    /// Account label the provider reported, when connected.
    pub account: Option<String>,
    /// Last successful provider sync recorded on the connection row.
    pub last_sync: Option<DateTime<Utc>>,
    /// Newest row in this service's store.
    pub last_item_at: Option<DateTime<Utc>>,
    /// Rows currently stored for this service.
    pub items: i64,
    /// Requested cadence for services with a scheduler.
    pub sync_minutes: Option<i32>,
}

/// The payload consumed by the o365 app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServicesPayload {
    /// One entry per tab the app renders.
    pub services: Vec<ServiceStatus>,
}

/// `GET /api/o365/services` — per-service connection and sync truth.
pub async fn services(
    headers: HeaderMap,
) -> Result<axum::Json<ServicesPayload>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| internal_error(e))?;
    let branch = crate::scope::branch(&headers, &mut conn);
    crate::fixtures::ensure_sample_fixture(&headers, &mut conn, branch)?;
    let connections =
        external_db::list_connection_status(&mut conn, branch).map_err(|e| internal_error(e))?;

    let mut services = Vec::with_capacity(4);
    for spec in [
        (
            "sharepoint",
            "SharePoint",
            Provider::SharePoint,
            "on_demand",
        ),
        ("calendar", "Calendar", Provider::OneDrive, "none"),
        ("onedrive", "OneDrive", Provider::OneDrive, "change_feed"),
        ("teams", "Teams", Provider::OneDrive, "none"),
    ] {
        let (service, label, provider, sync_mode) = spec;
        let connection = find_connection(&connections, provider);
        let configured = botdrive::external::config::client_for(provider).is_some();
        let (items, last_item_at) = stored_rows(&mut conn, branch, service)?;
        let state = connection_state(configured, connection, sync_mode);
        services.push(ServiceStatus {
            service: service.to_string(),
            label: label.to_string(),
            state: state.to_string(),
            configured,
            sync_mode: sync_mode.to_string(),
            account: connection.and_then(|row| row.account.clone()),
            last_sync: connection.and_then(|row| row.last_sync),
            last_item_at,
            items,
            sync_minutes: connection.map(|row| row.sync_minutes),
        });
    }
    Ok(axum::Json(ServicesPayload { services }))
}

/// Repository helper for `get_settings`: the Microsoft connection rows for a
/// branch, without exposing tokens.
pub fn microsoft_connections(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<Vec<ConnectionStatus>, String> {
    external_db::list_connection_status(conn, branch).map(|rows| {
        rows.into_iter()
            .filter(|row| {
                Provider::parse(&row.provider)
                    .map(|provider| matches!(provider, Provider::OneDrive | Provider::SharePoint))
                    .unwrap_or(false)
            })
            .collect()
    })
}

/// Map a provider connection + the deployment configuration to the state the app
/// renders. A connection row always wins over "not configured": an account that
/// connected before the client was removed must still be visible.
fn connection_state(
    configured: bool,
    connection: Option<&ConnectionStatus>,
    sync_mode: &str,
) -> &'static str {
    let Some(row) = connection else {
        return if configured {
            "not_connected"
        } else {
            "not_configured"
        };
    };
    if row.status == "disconnected" {
        return if configured {
            "not_connected"
        } else {
            "not_configured"
        };
    }
    if row.status == "reauth_required" {
        return "reconnect_required";
    }
    // A service with no pipeline is not made "synced" by a healthy account, and
    // an unrelated OneDrive failure does not turn it into a broken service.
    if sync_mode == "none" {
        return "not_synced";
    }
    if row
        .last_error
        .as_deref()
        .map(|error| !error.trim().is_empty())
        .unwrap_or(false)
    {
        return "error";
    }
    "connected"
}

fn find_connection<'a>(
    rows: &'a [ConnectionStatus],
    provider: Provider,
) -> Option<&'a ConnectionStatus> {
    rows.iter().find(|row| row.provider == provider.as_str())
}

/// Count and newest timestamp in the store that actually answers this tab.
/// The SQL is static per service, so no identifier is ever interpolated.
fn stored_rows(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    service: &str,
) -> Result<(i64, Option<DateTime<Utc>>), (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        items: i64,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        last_item_at: Option<DateTime<Utc>>,
    }

    let sql = match service {
        "sharepoint" => {
            "SELECT count(*) AS items, max(synced_at) AS last_item_at \
             FROM m365_sharepoint_items WHERE branch_id = $1"
        }
        "calendar" => {
            "SELECT count(*) AS items, NULL::timestamptz AS last_item_at \
             FROM m365_calendar_events WHERE branch_id = $1"
        }
        "onedrive" => {
            "SELECT count(*) AS items, max(synced_at) AS last_item_at \
             FROM external_drive_files \
             WHERE branch_id = $1 AND provider = 'onedrive' AND is_folder = FALSE"
        }
        _ => {
            "SELECT count(*) AS items, max(synced_at) AS last_item_at \
             FROM m365_teams WHERE branch_id = $1"
        }
    };
    let row: Row = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result(conn)
        .map_err(|e| internal_error(e))?;
    Ok((row.items, row.last_item_at))
}

fn internal_error(error: impl std::fmt::Display) -> (StatusCode, String) {
    botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
        &error,
        "botm365::service_status",
        StatusCode::INTERNAL_SERVER_ERROR,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(provider: &str, status: &str, last_error: Option<&str>) -> ConnectionStatus {
        ConnectionStatus {
            provider: provider.to_string(),
            status: status.to_string(),
            sync_minutes: 30,
            account: Some("user@example.org".to_string()),
            last_sync: None,
            last_error: last_error.map(str::to_string),
            scopes: None,
            visibility: None,
            consented_at: None,
        }
    }

    #[test]
    fn missing_connection_is_not_connected_or_not_configured() {
        assert_eq!(connection_state(true, None, "change_feed"), "not_connected");
        assert_eq!(
            connection_state(false, None, "change_feed"),
            "not_configured"
        );
    }

    #[test]
    fn revoked_grant_asks_for_a_reconnect() {
        let revoked = row("onedrive", "reauth_required", None);
        assert_eq!(
            connection_state(true, Some(&revoked), "change_feed"),
            "reconnect_required"
        );
    }

    #[test]
    fn a_stored_error_is_reported_without_hiding_the_connection() {
        let failed = row("onedrive", "connected", Some("provider unavailable"));
        assert_eq!(
            connection_state(true, Some(&failed), "change_feed"),
            "error"
        );
    }

    #[test]
    fn services_without_a_pipeline_are_not_described_as_synced() {
        let connected = row("onedrive", "connected", None);
        assert_eq!(
            connection_state(true, Some(&connected), "none"),
            "not_synced"
        );
        assert_eq!(
            connection_state(true, Some(&connected), "change_feed"),
            "connected"
        );
        assert_eq!(
            connection_state(true, Some(&connected), "on_demand"),
            "connected"
        );
        let failing = row("onedrive", "connected", Some("provider unavailable"));
        assert_eq!(
            connection_state(true, Some(&failing), "none"),
            "not_synced",
            "an unsynced service is not blamed for another provider's failure"
        );
    }

    #[test]
    fn fixture_connections_show_honest_unsynced_and_error_states() {
        // The o365 fixture stores an errored OneDrive row and a disconnected
        // SharePoint row with no tokens. Calendar has no pipeline, so the same
        // OneDrive row reports not_synced there instead of a second error.
        let errored = row("onedrive", "connected", Some("Sample fixture: offline"));
        assert_eq!(
            connection_state(true, Some(&errored), "change_feed"),
            "error"
        );
        assert_eq!(
            connection_state(true, Some(&errored), "none"),
            "not_synced"
        );
        let disconnected = row("sharepoint", "disconnected", None);
        assert_eq!(
            connection_state(true, Some(&disconnected), "on_demand"),
            "not_connected"
        );
        assert_eq!(
            connection_state(false, Some(&disconnected), "on_demand"),
            "not_configured"
        );
    }

    #[test]
    fn a_disconnected_row_falls_back_to_the_configuration_state() {
        let gone = row("onedrive", "disconnected", None);
        assert_eq!(
            connection_state(true, Some(&gone), "change_feed"),
            "not_connected"
        );
        assert_eq!(
            connection_state(false, Some(&gone), "change_feed"),
            "not_configured"
        );
    }

    #[test]
    fn microsoft_filter_drops_other_providers() {
        let rows = vec![
            row("onedrive", "connected", None),
            row("sharepoint", "connected", None),
            row("gdrive", "connected", None),
        ];
        let parsed: Vec<Provider> = rows
            .iter()
            .filter_map(|entry| Provider::parse(&entry.provider))
            .filter(|provider| matches!(provider, Provider::OneDrive | Provider::SharePoint))
            .collect();
        assert_eq!(parsed, vec![Provider::OneDrive, Provider::SharePoint]);
    }
}
