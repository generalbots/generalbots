//! SSRF policy for connector targets (#3177).
//!
//! Connector targets are caller-supplied: `auth_config.base_url`, the database
//! `host`/`port` pair, endpoint URLs and the OAuth2 token URL. They are stored
//! in the `connectors` table and dialled later by the test and sync paths, so
//! every one of those paths is an SSRF sink — including the raw TCP connect
//! that used to work as a blind internal port scanner with the success/failure
//! result echoed back through `connectors.error_log`.
//!
//! This module is the single policy for all of them. It reuses the shared
//! guard in `botsecurity_core` (`validate_url_ssrf_strict`,
//! `is_blocked_address`, `fetch_user_url`) so there is exactly one
//! definition of "non-global address" and one HTTP fetch loop. The primitives
//! live in the `db` (host/port) and `urls` (HTTP target) submodules; both are
//! re-exported here, so callers only ever use `crate::connector_guard::*`.
//!
//! Two invariants hold everywhere:
//!
//! * a target is validated before it is stored **and** again before every
//!   request, because a stored value can predate the policy;
//! * no [`TargetRejection`] message contains the URL, host or port — those go
//!   to `log::warn!` only, never into `detail` or `connectors.error_log`.

mod db;
mod urls;

pub use db::{
    db_probe_allowlist, db_target, probe_db_target, validate_db_target, DbTarget,
    DB_PROBE_ALLOWLIST_ENV,
};
pub use urls::{
    guarded_redirect_policy, probe_http_target, request_url, validate_endpoint_url,
    validate_http_target,
};

use serde_json::Value;

/// Typed refusal. `Display` is constant per variant, so it is safe to return to
/// the caller and to persist in `connectors.error_log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRejection {
    /// No target at all (draft connector).
    MissingTarget,
    /// Not a usable absolute http(s) URL, or a URL with credentials.
    InvalidTarget,
    /// Loopback, private, link-local, CGNAT or metadata address — or a host
    /// that is local by policy.
    NonGlobalAddress,
    /// Port outside the set the connector type actually needs.
    UnexpectedPort,
    /// The host name could not be resolved.
    Unresolvable,
}

impl TargetRejection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingTarget => "missing-target",
            Self::InvalidTarget => "invalid-target",
            Self::NonGlobalAddress => "blocked-address",
            Self::UnexpectedPort => "unexpected-port",
            Self::Unresolvable => "unresolvable-host",
        }
    }
}

impl std::fmt::Display for TargetRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::MissingTarget => "no base_url or endpoint url configured",
            Self::InvalidTarget => "the connector target is not a valid public URL",
            Self::NonGlobalAddress => "the connector target is not a public address",
            Self::UnexpectedPort => {
                "the connector port is outside the set this connector type uses"
            }
            Self::Unresolvable => "the connector target could not be resolved",
        };
        f.write_str(message)
    }
}

impl std::error::Error for TargetRejection {}

/// Why a guarded probe did not succeed. Both variants are safe to persist: the
/// HTTP/TCP error detail is logged server-side by the probe, never returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeFailure {
    /// Refused by the policy before anything was sent.
    Refused(TargetRejection),
    /// The policy passed but the request did not complete.
    Failed,
}

impl std::fmt::Display for ProbeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(rejection) => rejection.fmt(f),
            Self::Failed => f.write_str("the connector probe did not complete"),
        }
    }
}

impl std::error::Error for ProbeFailure {}

/// The only port a database connector type may dial. `None` for HTTP types.
pub fn expected_db_port(connector_type: &str) -> Option<u16> {
    let lower = connector_type.trim().to_ascii_lowercase();
    if lower.contains("mysql") {
        Some(3306)
    } else if lower.contains("postgres") {
        Some(5432)
    } else {
        None
    }
}

pub fn is_database_connector(connector_type: &str) -> bool {
    expected_db_port(connector_type).is_some()
}

/// Validates a connector configuration from the raw request JSON before it is
/// stored. Database connectors are checked as host/port, everything else as
/// HTTP targets. A connector with no target is a draft and is allowed.
pub fn validate_connector_config(
    connector_type: &str,
    auth: &Value,
    endpoints: &Value,
) -> Result<(), TargetRejection> {
    if is_database_connector(connector_type) {
        // A database connector stored without a host is a draft: there is no
        // target to reach, so nothing to refuse yet. Once a host is present it
        // must be global and use the type's own port.
        let has_host = auth
            .get("host")
            .and_then(Value::as_str)
            .map(|host| !host.trim().is_empty())
            .unwrap_or(false);
        if has_host {
            let target = db::db_target(connector_type, auth)?;
            db::validate_db_target(connector_type, &target, &db::db_probe_allowlist())?;
        }
    }
    // A database connector may also carry a base URL for its HTTP endpoints.
    urls::validate_http_config(auth, endpoints)
}

/// Validates the typed auth config used by the connector engine. Database
/// host/port live only in the raw JSON path (`AuthConfig` has no such fields);
/// this checks the HTTP targets the engine can actually request.
pub fn validate_auth_config(
    auth: &crate::connector_types::AuthConfig,
) -> Result<(), TargetRejection> {
    let value = serde_json::to_value(auth).map_err(|_| TargetRejection::InvalidTarget)?;
    urls::validate_http_config(&value, &Value::Null)
}
