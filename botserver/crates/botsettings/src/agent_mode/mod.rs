//! Settings → Agent Mode — the runtime values of the agent workspace (#3246).
//!
//! The workspace used to read five knobs from the environment
//! (`AGENT_VM_CPU`, `AGENT_VM_MEMORY`, `AGENT_IDLE_TIMEOUT_SECS`,
//! `AGENT_MAX_SNAPSHOTS_PER_SESSION`, `AGENT_VM_LAUNCH_WAIT_SECS`). They are
//! Settings values now: **Settings → Agent Mode** writes the `gbo/agent` Vault
//! secret and `botagent` reads it through [`AgentModeSettings::load`]. Nothing
//! here reads the process environment, so a value left in a unit file cannot
//! change how a workspace is provisioned: the setting wins, an absent setting
//! falls back to the code defaults below.
//!
//! Resolution is split in two halves so the contract can be tested without
//! Vault: [`AgentModeSettings::from_secret`] is pure and
//! [`AgentModeSettings::load`] is the thin runtime wrapper that fetches the
//! secret.

use axum::{extract::Extension, http::StatusCode, response::Json, routing::get, Router};
use botcore::shared::state::AppState;
use botcoresecrets::SecretsManager;
use botsecurity::auth::AuthenticatedUser;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Vault path **Settings → Agent Mode** writes.
pub const AGENT_MODE_VAULT_PATH: &str = "gbo/agent";

/// Cores the workspace container is launched with (`--config limits.cpu=`).
pub const KEY_VM_CPU: &str = "vm_cpu";
/// Memory the workspace container is launched with (`limits.memory`).
pub const KEY_VM_MEMORY: &str = "vm_memory";
/// Seconds an idle workspace lives before it is stopped.
pub const KEY_IDLE_TIMEOUT_SECS: &str = "idle_timeout_secs";
/// Snapshots kept per session (oldest evicted first).
pub const KEY_MAX_SNAPSHOTS_PER_SESSION: &str = "max_snapshots_per_session";
/// Budget for a cold `incus launch` (image pull + unpack).
pub const KEY_VM_LAUNCH_WAIT_SECS: &str = "vm_launch_wait_secs";

/// One core: the value the environment default used to supply.
pub const DEFAULT_VM_CPU: &str = "1";
/// One gibibyte: enough for the office profile's headless Chromium.
pub const DEFAULT_VM_MEMORY: &str = "1GiB";
/// One hour of idleness before the workspace is stopped.
pub const DEFAULT_IDLE_TIMEOUT_SECS: i64 = 3600;
/// Ten snapshots per session.
pub const DEFAULT_MAX_SNAPSHOTS_PER_SESSION: i64 = 10;
/// Fifteen minutes for a cold launch: an image pull is the slowest step.
pub const DEFAULT_VM_LAUNCH_WAIT_SECS: u64 = 900;
/// A launch budget below the warm-start wait (60 s) would abort a healthy
/// container start, so a smaller stored value falls back to the default.
pub const MIN_VM_LAUNCH_WAIT_SECS: u64 = 60;

/// The five runtime values, already validated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentModeSettings {
    pub vm_cpu: String,
    pub vm_memory: String,
    pub idle_timeout_secs: i64,
    pub max_snapshots_per_session: i64,
    pub vm_launch_wait_secs: u64,
}

impl Default for AgentModeSettings {
    fn default() -> Self {
        Self {
            vm_cpu: DEFAULT_VM_CPU.to_string(),
            vm_memory: DEFAULT_VM_MEMORY.to_string(),
            idle_timeout_secs: DEFAULT_IDLE_TIMEOUT_SECS,
            max_snapshots_per_session: DEFAULT_MAX_SNAPSHOTS_PER_SESSION,
            vm_launch_wait_secs: DEFAULT_VM_LAUNCH_WAIT_SECS,
        }
    }
}

impl AgentModeSettings {
    /// Resolve the settings from the `gbo/agent` secret. Pure: the process
    /// environment is never consulted, so an `AGENT_VM_CPU` left in a unit file
    /// cannot change what is provisioned.
    pub fn from_secret(secret: &HashMap<String, String>) -> Self {
        let defaults = Self::default();
        let field = |key: &str| secret.get(key).map(String::as_str).map(str::trim);
        Self {
            vm_cpu: field(KEY_VM_CPU)
                .filter(|value| is_incus_amount(value))
                .map(str::to_string)
                .unwrap_or(defaults.vm_cpu),
            vm_memory: field(KEY_VM_MEMORY)
                .filter(|value| is_incus_amount(value))
                .map(str::to_string)
                .unwrap_or(defaults.vm_memory),
            idle_timeout_secs: parse_positive_i64(field(KEY_IDLE_TIMEOUT_SECS))
                .unwrap_or(defaults.idle_timeout_secs),
            max_snapshots_per_session: parse_positive_i64(field(KEY_MAX_SNAPSHOTS_PER_SESSION))
                .unwrap_or(defaults.max_snapshots_per_session),
            vm_launch_wait_secs: parse_launch_wait(field(KEY_VM_LAUNCH_WAIT_SECS))
                .unwrap_or(defaults.vm_launch_wait_secs),
        }
    }

    /// Read **Settings → Agent Mode** from Vault. An unreachable (or disabled)
    /// Vault yields the code defaults; never an environment value.
    pub fn load() -> Self {
        match read_secret() {
            Some(secret) => Self::from_secret(&secret),
            None => {
                log::debug!("agent mode settings unavailable; using code defaults");
                Self::default()
            }
        }
    }

    /// The `gbo/agent` fields this value stands for.
    pub fn to_secret_fields(&self) -> Vec<(&'static str, String)> {
        vec![
            (KEY_VM_CPU, self.vm_cpu.clone()),
            (KEY_VM_MEMORY, self.vm_memory.clone()),
            (KEY_IDLE_TIMEOUT_SECS, self.idle_timeout_secs.to_string()),
            (
                KEY_MAX_SNAPSHOTS_PER_SESSION,
                self.max_snapshots_per_session.to_string(),
            ),
            (KEY_VM_LAUNCH_WAIT_SECS, self.vm_launch_wait_secs.to_string()),
        ]
    }
}

/// An Incus amount (`1`, `2`, `1GiB`, `50%`, `1GiB,2GiB`): short and made of
/// the characters Incus accepts, so a typo becomes the default instead of an
/// `incus launch` failure at the first user message.
fn is_incus_amount(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '%' | ',' | '+' | '-'))
}

fn parse_positive_i64(value: Option<&str>) -> Option<i64> {
    value
        .and_then(|raw| raw.parse::<i64>().ok())
        .filter(|parsed| *parsed > 0)
}

fn parse_launch_wait(value: Option<&str>) -> Option<u64> {
    value
        .and_then(|raw| raw.parse::<u64>().ok())
        .filter(|parsed| *parsed >= MIN_VM_LAUNCH_WAIT_SECS)
}

/// The whole `gbo/agent` secret, or `None` when Vault is disabled (desktop
/// stacks without a secret store) or unreadable.
fn read_secret() -> Option<HashMap<String, String>> {
    let secrets = match SecretsManager::get_clone() {
        Ok(secrets) => secrets,
        Err(err) => {
            log::debug!("agent mode: Vault client unavailable: {err}");
            return None;
        }
    };
    if !secrets.is_enabled() {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let result = match runtime {
            Ok(runtime) => runtime.block_on(async move {
                secrets.get_secret(AGENT_MODE_VAULT_PATH).await.ok()
            }),
            Err(err) => {
                log::warn!("agent mode: cannot start the Vault reader: {err}");
                None
            }
        };
        if let Err(err) = tx.send(result) {
            log::warn!("agent mode: could not deliver the Vault read: {err}");
        }
    });
    rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
}

// ── HTTP surface (Settings → Agent Mode) ─────────────────────────────────

type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn api_error(status: StatusCode, code: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code })))
}

/// Same gate as the other Settings panels: admin, super-admin, or the single
/// desktop-local owner.
fn require_admin(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(api_error(StatusCode::FORBIDDEN, "admin_required"))
}

/// Fields the panel may send; an absent field keeps the stored value.
#[derive(Debug, Default, Deserialize)]
pub struct AgentModeUpdate {
    pub vm_cpu: Option<String>,
    pub vm_memory: Option<String>,
    pub idle_timeout_secs: Option<i64>,
    pub max_snapshots_per_session: Option<i64>,
    pub vm_launch_wait_secs: Option<u64>,
}

impl AgentModeUpdate {
    /// Merge the update onto the stored secret and normalize it through
    /// [`AgentModeSettings::from_secret`] (an invalid field becomes the default).
    fn merge(&self, stored: &mut HashMap<String, String>) -> AgentModeSettings {
        let mut set = |key: &str, value: Option<String>| {
            if let Some(value) = value {
                stored.insert(key.to_string(), value);
            }
        };
        set(KEY_VM_CPU, self.vm_cpu.clone());
        set(KEY_VM_MEMORY, self.vm_memory.clone());
        set(
            KEY_IDLE_TIMEOUT_SECS,
            self.idle_timeout_secs.map(|value| value.to_string()),
        );
        set(
            KEY_MAX_SNAPSHOTS_PER_SESSION,
            self.max_snapshots_per_session.map(|value| value.to_string()),
        );
        set(
            KEY_VM_LAUNCH_WAIT_SECS,
            self.vm_launch_wait_secs.map(|value| value.to_string()),
        );
        AgentModeSettings::from_secret(stored)
    }
}

fn settings_body(settings: &AgentModeSettings, stored: bool) -> Value {
    json!({
        "settings": settings,
        "defaults": AgentModeSettings::default(),
        "stored": stored,
        // The workspace reads them when it provisions the next container.
        "restart_required": true,
    })
}

async fn handle_get(
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    require_admin(&user)?;
    let stored = read_secret();
    let settings = match stored.as_ref() {
        Some(secret) => AgentModeSettings::from_secret(secret),
        None => AgentModeSettings::default(),
    };
    Ok(Json(settings_body(&settings, stored.is_some())))
}

async fn handle_put(
    Extension(user): Extension<AuthenticatedUser>,
    Json(update): Json<AgentModeUpdate>,
) -> ApiResult {
    require_admin(&user)?;
    let secrets = SecretsManager::get_clone()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_unavailable"))?;
    if !secrets.is_enabled() {
        return Err(api_error(StatusCode::SERVICE_UNAVAILABLE, "vault_not_enabled"));
    }
    let mut secret: HashMap<String, String> = match secrets.get_secret(AGENT_MODE_VAULT_PATH).await {
        Ok(stored) => stored,
        Err(err) => {
            log::warn!("agent mode: the stored secret is unreadable: {err}");
            HashMap::new()
        }
    };
    let settings = update.merge(&mut secret);
    // Persist the normalized values so the panel and the next launch agree.
    for (key, value) in settings.to_secret_fields() {
        secret.insert(key.to_string(), value);
    }
    secrets
        .put_secret(AGENT_MODE_VAULT_PATH, secret)
        .await
        .map_err(|err| {
            log::error!("agent mode: cannot write {AGENT_MODE_VAULT_PATH}: {err}");
            api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
        })?;
    Ok(Json(settings_body(&settings, true)))
}

/// `GET`/`PUT /api/ui/agent-mode/settings` — the Agent Mode panel payload.
pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new().route(
        "/api/ui/agent-mode/settings",
        get(handle_get).put(handle_put),
    )
}

#[cfg(test)]
#[path = "agent_mode_tests.rs"]
mod agent_mode_tests;
