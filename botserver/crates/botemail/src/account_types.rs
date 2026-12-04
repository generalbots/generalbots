//! Mailbox account request/response payloads (#3230).
//!
//! Split out of `types.rs` so both files stay within the size limit, and the
//! renderable `reason_code`/`reason` contract sits in one place. Re-exported
//! from `crate::types`, so call sites are unchanged.

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct EmailAccountRequest {
    pub email: String,
    pub display_name: Option<String>,
    /// IMAP host. Optional for OAuth2 accounts, which fall back to the
    /// provider's default host when this is empty.
    #[serde(default)]
    pub imap_server: String,
    #[serde(default = "default_imap_port")]
    pub imap_port: u16,
    #[serde(default)]
    pub smtp_server: String,
    #[serde(default = "default_smtp_port")]
    pub smtp_port: u16,
    #[serde(default)]
    pub username: String,
    /// Password for `auth_mode = "password"`; unused for OAuth2 accounts.
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub is_primary: bool,
    /// `password` (default) or `oauth2`.
    #[serde(default)]
    pub auth_mode: Option<String>,
    /// Provider identifier when `auth_mode` is `oauth2` (`zitadel` when the
    /// token comes from the suite session). `provider` is accepted as an alias.
    #[serde(default, alias = "provider")]
    pub oauth_provider: Option<String>,
}

fn default_imap_port() -> u16 {
    993
}

fn default_smtp_port() -> u16 {
    587
}

#[derive(Debug, Serialize)]
pub struct EmailAccountResponse {
    pub id: String,
    pub email: String,
    pub display_name: Option<String>,
    pub imap_server: String,
    pub imap_port: u16,
    pub smtp_server: String,
    pub smtp_port: u16,
    pub is_primary: bool,
    pub is_active: bool,
    pub created_at: String,
    /// `password` or `oauth2`.
    pub auth_mode: String,
    /// Timestamp of the last successful sync pass, when one has completed.
    pub last_sync_at: Option<String>,
    /// Failure reported by the last sync pass, when the mailbox is unreachable.
    /// Full transport text: for the log and for support, never for rendering.
    pub last_error: Option<String>,
    /// Short machine token for that failure: `auth_failed`, `connect_failed`
    /// or `unknown`; `None` when the mailbox is healthy (#3230).
    pub reason_code: Option<String>,
    /// One plain sentence describing the failure, safe to render (#3230).
    pub reason: Option<String>,
}
