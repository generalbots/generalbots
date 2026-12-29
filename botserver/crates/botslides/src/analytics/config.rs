//! #4853 — workspace policy and explicit deck measurement settings.

use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Text};
use serde::Serialize;

use crate::storage::DriveOps;
use crate::SlidesState;

pub const DEFAULT_RETENTION_DAYS: i64 = 90;
pub const MAX_RETENTION_DAYS: i64 = 365;
pub const RATE_LIMIT_SESSION_PER_MINUTE: i64 = 30;
pub const RATE_LIMIT_DECK_PER_MINUTE: i64 = 300;
pub const VIEW_ACTION: &str = "view";
pub const SLIDE_ENTER_ACTION: &str = "slide-enter";
pub const VIA_SHARED_LINK: &str = "shared-link";
pub const ANONYMOUS_ACTOR_ID: &str = "anonymous-guest";
pub const ANONYMOUS_ACTOR_NAME: &str = "Anonymous Guest";

#[derive(Debug, Clone, Serialize)]
pub struct MeasurementConfig {
    pub enabled: bool,
    pub status: String,
    pub state: String,
    pub measurement_enabled: bool,
    pub deck_enabled: bool,
    pub workspace_enabled: bool,
    pub policy: &'static str,
    pub consent: &'static str,
    pub retention_days: i64,
    pub version: u32,
}

impl MeasurementConfig {
    pub fn disabled(retention_days: i64) -> Self {
        Self {
            enabled: false,
            status: "disabled".to_string(),
            state: "disabled".to_string(),
            measurement_enabled: false,
            deck_enabled: false,
            workspace_enabled: false,
            policy: "workspace-explicit-consent",
            consent: "explicit",
            retention_days: clamp_retention(retention_days),
            version: 1,
        }
    }
}

pub fn clamp_retention(days: i64) -> i64 {
    days.clamp(1, MAX_RETENTION_DAYS)
}

pub fn valid_opaque_id(raw: &str) -> bool {
    let value = raw.trim();
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

pub fn generate_session_id() -> String {
    format!("s-{}", uuid::Uuid::new_v4().simple())
}

pub fn generate_event_id(kind: &str, session_id: &str, slide_index: Option<usize>) -> String {
    match slide_index {
        Some(index) => format!("{kind}-{session_id}-slide-{index}"),
        None => format!("{kind}-{session_id}"),
    }
}

#[derive(QueryableByName)]
struct DeckSettingsRow {
    #[diesel(sql_type = Bool)]
    enabled: bool,
    #[diesel(sql_type = Integer)]
    retention_days: i32,
    #[diesel(sql_type = Text)]
    owner_id: String,
}

#[derive(QueryableByName)]
struct WorkspacePolicyRow {
    #[diesel(sql_type = Bool)]
    enabled: bool,
    #[diesel(sql_type = Integer)]
    retention_days: i32,
}

pub fn measurement_config(
    conn: &mut PgConnection,
    deck_id: &str,
    owner_fallback: &str,
) -> MeasurementConfig {
    let deck = diesel::sql_query(
        "SELECT enabled, retention_days, owner_id FROM slides_measurement_settings \
         WHERE resource_id = $1 LIMIT 1",
    )
    .bind::<Text, _>(deck_id)
    .get_result::<DeckSettingsRow>(conn)
    .optional();
    let deck = match deck {
        Ok(row) => row,
        Err(error) => {
            log::debug!("slides measurement settings unavailable for {deck_id}: {error}");
            None
        }
    };
    let owner = deck
        .as_ref()
        .map(|row| row.owner_id.trim())
        .filter(|owner| !owner.is_empty())
        .unwrap_or(owner_fallback)
        .to_string();
    let workspace = diesel::sql_query(
        "SELECT enabled, retention_days FROM slides_workspace_analytics \
         WHERE owner_id = $1 LIMIT 1",
    )
    .bind::<Text, _>(&owner)
    .get_result::<WorkspacePolicyRow>(conn)
    .optional()
    .ok()
    .flatten();
    let deck_enabled = deck.as_ref().is_some_and(|row| row.enabled);
    let workspace_enabled = workspace.as_ref().is_some_and(|row| row.enabled);
    let retention_days = clamp_retention(
        deck.as_ref()
            .map(|row| i64::from(row.retention_days))
            .or_else(|| workspace.as_ref().map(|row| i64::from(row.retention_days)))
            .unwrap_or(DEFAULT_RETENTION_DAYS),
    );
    let enabled = deck_enabled && workspace_enabled;
    MeasurementConfig {
        enabled,
        status: if enabled { "enabled" } else { "disabled" }.to_string(),
        state: if enabled { "enabled" } else { "disabled" }.to_string(),
        measurement_enabled: enabled,
        deck_enabled,
        workspace_enabled,
        policy: "workspace-explicit-consent",
        consent: "explicit",
        retention_days,
        version: 1,
    }
}

pub fn measurement_config_for_state<D: DriveOps>(
    state: &SlidesState<D>,
    deck_id: &str,
    owner_id: &str,
) -> MeasurementConfig {
    match state.conn.get() {
        Ok(mut conn) => measurement_config(&mut conn, deck_id, owner_id),
        Err(error) => {
            log::debug!("slides measurement pool unavailable for {deck_id}: {error}");
            MeasurementConfig::disabled(DEFAULT_RETENTION_DAYS)
        }
    }
}

#[derive(QueryableByName)]
struct WorkspaceCurrentRow {
    #[diesel(sql_type = Bool)]
    enabled: bool,
}

pub fn set_measurement(
    conn: &mut PgConnection,
    deck_id: &str,
    owner_id: &str,
    enabled: bool,
    workspace_enabled: Option<bool>,
    retention_days: Option<i64>,
) -> Result<MeasurementConfig, String> {
    let current = measurement_config(conn, deck_id, owner_id);
    let workspace_current = diesel::sql_query(
        "SELECT enabled FROM slides_workspace_analytics \
         WHERE owner_id = $1 LIMIT 1",
    )
    .bind::<Text, _>(owner_id)
    .get_result::<WorkspaceCurrentRow>(conn)
    .optional()
    .ok()
    .flatten();
    let retain = clamp_retention(retention_days.unwrap_or(current.retention_days));
    let ws_enabled = match workspace_enabled {
        Some(value) => value,
        None => {
            if enabled {
                true
            } else {
                workspace_current
                    .as_ref()
                    .map(|row| row.enabled)
                    .unwrap_or(current.workspace_enabled)
            }
        }
    };
    diesel::sql_query(
        "INSERT INTO slides_measurement_settings \
             (resource_id, owner_id, enabled, retention_days, updated_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (resource_id) DO UPDATE SET \
             owner_id = EXCLUDED.owner_id, enabled = EXCLUDED.enabled, \
             retention_days = EXCLUDED.retention_days, updated_at = NOW()",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Text, _>(owner_id)
    .bind::<Bool, _>(enabled)
    .bind::<Integer, _>(retain as i32)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    diesel::sql_query(
        "INSERT INTO slides_workspace_analytics \
             (owner_id, enabled, retention_days, updated_at) \
         VALUES ($1, $2, $3, NOW()) \
         ON CONFLICT (owner_id) DO UPDATE SET \
             enabled = EXCLUDED.enabled, retention_days = EXCLUDED.retention_days, \
             updated_at = NOW()",
    )
    .bind::<Text, _>(owner_id)
    .bind::<Bool, _>(ws_enabled)
    .bind::<Integer, _>(retain as i32)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(measurement_config(conn, deck_id, owner_id))
}

pub fn parse_measurement_value(
    value: &serde_json::Value,
) -> (Option<bool>, Option<bool>, Option<i64>) {
    if let Some(flag) = value.as_bool() {
        return (Some(flag), None, None);
    }
    let object = match value.as_object() {
        Some(object) => object,
        None => return (None, None, None),
    };
    let mut enabled = object
        .get("enabled")
        .or_else(|| object.get("measurement_enabled"))
        .or_else(|| object.get("measurementEnabled"))
        .and_then(serde_json::Value::as_bool);
    let mut workspace = object
        .get("workspace_enabled")
        .or_else(|| object.get("workspaceEnabled"))
        .and_then(serde_json::Value::as_bool);
    let mut retention = object
        .get("retention_days")
        .or_else(|| object.get("retentionDays"))
        .and_then(serde_json::Value::as_i64);
    if let Some(nested) = object
        .get("measurement")
        .or_else(|| object.get("analytics"))
        .or_else(|| object.get("privacy"))
    {
        let (nested_enabled, nested_workspace, nested_retention) =
            parse_measurement_value(nested);
        if enabled.is_none() {
            enabled = nested_enabled;
        }
        if workspace.is_none() {
            workspace = nested_workspace;
        }
        if retention.is_none() {
            retention = nested_retention;
        }
    }
    (enabled, workspace, retention)
}
