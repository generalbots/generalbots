use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Nullable, Text, Timestamptz, Uuid as DieselUuid, Varchar};
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

pub use botlib::db_pool::DbPool;

pub type GetDefaultBotFn = Arc<dyn Fn(&mut PgConnection) -> (Uuid, String) + Send + Sync>;

pub type SecretsProvider = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// Seeded sample mailbox address. Messages composed from this local-only
/// address are accepted into Sent without opening an external SMTP connection
/// (#4752), so the fixture has no outbound side effects.
pub const DEMO_MAILBOX_EMAIL: &str = "demo@generalbots.local";

/// True only for the local sample mailbox pointed at a loopback SMTP server.
pub fn is_local_demo_mailbox(email: &str, smtp_server: &str) -> bool {
    let server = smtp_server.trim().to_ascii_lowercase();
    email.eq_ignore_ascii_case(DEMO_MAILBOX_EMAIL)
        && matches!(server.as_str(), "localhost" | "127.0.0.1" | "::1")
}

/// Every reader that loads `EmailAccountBasicRow` must select all five
/// columns. Dropping `last_error` made Diesel answer "Column `last_error` was
/// not present in query" and turned search/threading into HTTP 500.
pub const ACTIVE_ACCOUNT_SELECT: &str = "SELECT id, email, display_name, is_primary, last_error \
     FROM user_email_accounts WHERE user_id = $1 AND is_active = true";

/// Resolve the `(branch_id, bot_id)` pair required by every `email_labels`
/// insert. Both columns are NOT NULL / foreign-keyed, so inserting nils made
/// label creation and bulk auto-create answer HTTP 500.
pub fn workspace_ids(
    conn: &mut diesel::PgConnection,
    default_bot: &GetDefaultBotFn,
) -> Result<(Uuid, Uuid), String> {
    let (branch_id, _) = default_bot(conn);
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BotIdRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let bot_id = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<DieselUuid, _>(branch_id)
    .get_result::<BotIdRow>(conn)
    .map(|row| row.id)
    .map_err(|_| "No active bot for this workspace".to_string())?;
    Ok((branch_id, bot_id))
}

#[derive(Clone)]
pub struct AppState {
    pub pool: Arc<DbPool>,
    pub get_default_bot: GetDefaultBotFn,
    pub secrets_provider: SecretsProvider,
}

#[derive(Debug, QueryableByName)]
pub struct EmailAccountBasicRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub display_name: Option<String>,
    #[diesel(sql_type = Bool)]
    pub is_primary: bool,
    /// Failure reported by the last sync pass, surfaced next to the account so
    /// an unreachable mailbox is distinguishable from an empty one.
    #[diesel(sql_type = Nullable<Text>)]
    pub last_error: Option<String>,
}

#[derive(Debug, QueryableByName)]
pub struct ImapCredentialsRow {
    #[diesel(sql_type = Text)]
    pub imap_server: String,
    #[diesel(sql_type = Integer)]
    pub imap_port: i32,
    #[diesel(sql_type = Text)]
    pub username: String,
    #[diesel(sql_type = Text)]
    pub password_encrypted: String,
}

#[derive(Debug, QueryableByName)]
pub struct SmtpCredentialsRow {
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Text)]
    pub display_name: String,
    #[diesel(sql_type = Integer)]
    pub smtp_port: i32,
    #[diesel(sql_type = Text)]
    pub smtp_server: String,
    #[diesel(sql_type = Text)]
    pub username: String,
    #[diesel(sql_type = Text)]
    pub password_encrypted: String,
    #[diesel(sql_type = Text)]
    pub auth_mode: String,
}

#[derive(Debug, QueryableByName)]
pub struct EmailSearchRow {
    #[diesel(sql_type = Text)]
    pub id: String,
    #[diesel(sql_type = Text)]
    pub subject: String,
    #[diesel(sql_type = Text)]
    pub from_address: String,
    #[diesel(sql_type = Text)]
    pub to_addresses: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub body_text: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, QueryableByName, Serialize)]
pub struct EmailSignatureRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub bot_id: Option<Uuid>,
    #[diesel(sql_type = Varchar)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub content_html: String,
    #[diesel(sql_type = Text)]
    pub content_plain: String,
    #[diesel(sql_type = Nullable<Bool>)]
    pub is_default: Option<bool>,
    #[diesel(sql_type = Nullable<Bool>)]
    pub is_active: Option<bool>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub created_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub updated_at: Option<DateTime<Utc>>,
    /// #3484 — editable source stays separate from the delivered output.
    #[diesel(sql_type = Text)]
    pub source_svg: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub design_json: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub account_scope: serde_json::Value,
    #[diesel(sql_type = Nullable<Text>)]
    pub image_cid: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub image_alt: Option<String>,
    #[diesel(sql_type = Nullable<diesel::sql_types::Binary>)]
    pub image_jpeg: Option<Vec<u8>>,
}

#[derive(Debug, QueryableByName)]
pub struct EmailAccountRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub display_name: Option<String>,
    #[diesel(sql_type = Text)]
    pub imap_server: String,
    #[diesel(sql_type = Integer)]
    pub imap_port: i32,
    #[diesel(sql_type = Text)]
    pub smtp_server: String,
    #[diesel(sql_type = Integer)]
    pub smtp_port: i32,
    #[diesel(sql_type = Text)]
    pub username: String,
    #[diesel(sql_type = Text)]
    pub password_encrypted: String,
    #[diesel(sql_type = Bool)]
    pub is_primary: bool,
    #[diesel(sql_type = Bool)]
    pub is_active: bool,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

pub struct EmailError(pub String);

impl IntoResponse for EmailError {
    fn into_response(self) -> Response {
        (StatusCode::INTERNAL_SERVER_ERROR, self.0).into_response()
    }
}

impl From<String> for EmailError {
    fn from(s: String) -> Self {
        Self(s)
    }
}

#[derive(Debug, QueryableByName, Serialize)]
pub struct EmailMessageRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    pub account_id: Uuid,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub message_id_header: Option<String>,
    #[diesel(sql_type = Nullable<Varchar>)]
    pub in_reply_to: Option<String>,
    #[diesel(sql_type = Text)]
    pub subject: String,
    #[diesel(sql_type = Text)]
    pub normalized_subject: String,
    #[diesel(sql_type = Varchar)]
    pub from_address: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub to_addresses: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub body_text: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub body_html: Option<String>,
    #[diesel(sql_type = Bool)]
    pub has_attachments: bool,
    #[diesel(sql_type = Varchar)]
    pub folder: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub uid: i64,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub flags: serde_json::Value,
    #[diesel(sql_type = Bool)]
    pub is_read: bool,
    #[diesel(sql_type = Bool)]
    pub is_flagged: bool,
    #[diesel(sql_type = Timestamptz)]
    pub received_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub synced_at: DateTime<Utc>,
}

#[derive(Debug, QueryableByName, Serialize)]
pub struct EmailAccountColorRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub display_name: Option<String>,
    #[diesel(sql_type = Bool)]
    pub is_primary: bool,
}

pub struct EmailData {
    pub id: String,
    pub from_name: String,
    pub from_email: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub date: String,
    pub read: bool,
}

#[derive(Debug, diesel::QueryableByName)]
pub struct EmailSummary {
    #[diesel(sql_type = Text)]
    pub id: String,
    #[diesel(sql_type = Text)]
    pub from_name: String,
    #[diesel(sql_type = Text)]
    pub from_email: String,
    #[diesel(sql_type = Text)]
    pub subject: String,
    #[diesel(sql_type = Text)]
    pub preview: String,
    #[diesel(sql_type = Text)]
    pub date: String,
    #[diesel(sql_type = Bool)]
    pub read: bool,
    /// Whether the message carries parts; the list renders a paperclip so an
    /// attachment is visible before opening the message (#3075 D4).
    #[diesel(sql_type = Bool)]
    pub has_attachments: bool,
}

pub struct EmailContent {
    pub id: String,
    pub from_name: String,
    pub from_email: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub date: String,
    pub read: bool,
    /// RFC 5322 Message-ID of this message; a reply carries it in
    /// `In-Reply-To` so the answer stays in the same conversation (#3075).
    pub message_id: Option<String>,
}

/// Maps a raw identity subject to the stable database UUID used for mail
/// accounts. Zitadel/OIDC numeric user ids are not valid UUIDs; routing them
/// through `UUIDv5(zitadel:{id})` produces the same deterministic value that
/// the RBAC layer derives, keeping `user_email_accounts` in the caller scope.
pub fn stable_user_uuid(raw: &str) -> Uuid {
    match Uuid::parse_str(raw) {
        Ok(uuid) => uuid,
        Err(_) => Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{raw}").as_bytes()),
    }
}

/// Resolves the authenticated user id from the request headers.
///
/// Supported identities, in priority order:
/// 1. Opaque suite session token (`gb_*`) resolved through the shared session
///    cache populated at login.
/// 2. Bearer JWT — **verified** before any claim is read (#2123). The payload
///    is never parsed on its own: a forged `alg=none` token, a token signed
///    with another key, an expired token or one without `exp` is rejected.
///
/// `X-User-ID` is caller-supplied and is not an identity (#2122): the chat
/// executor authenticates its loopback hop with a short-lived signed JWT.
///
/// Never falls back to `Uuid::nil()` for an authenticated request: if the
/// identity cannot be resolved this fails so callers can reject the request.
pub fn extract_user_from_session(headers: &HeaderMap) -> Result<Uuid, String> {
    // #2140 — one resolver; a missing secret fails closed instead of verifying
    // with a public constant.
    let secret = botsecurity_core::verified_jwt::resolve_saas_jwt_secret()
        .map_err(|error| format!("saas jwt secret unavailable: {error}"))?;
    extract_user_with_secret(headers, &secret)
}

/// The browser session cookie set by the SSO login. It carries the same signed
/// JWT as a Bearer header, so the mail API works from a cookie-only session
/// without the token ever reaching page JavaScript.
const SSO_COOKIE: &str = "gb-access-token";

fn token_from_cookie(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all("cookie") {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name.trim() == SSO_COOKIE && !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Identity resolution with an explicit signing secret, so tests can verify
/// tokens deterministically without touching the process environment.
pub(crate) fn extract_user_with_secret(headers: &HeaderMap, secret: &str) -> Result<Uuid, String> {
    let header_token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|auth| auth.strip_prefix("Bearer ").map(str::to_string));
    let token = header_token
        .or_else(|| token_from_cookie(headers))
        .ok_or_else(|| "Missing Authorization header or session cookie".to_string())?;
    let token = token.as_str();

    if !token.contains('.') {
        let entry = botsecurity_core::lookup_session_cache(token)
            .ok_or_else(|| "Unknown or expired session token".to_string())?;
        return Ok(stable_user_uuid(&entry.user_id));
    }

    // #2123 — the identity must come from a signature-verified token. Any
    // failure (alg=none, wrong key, tampered payload, expired/missing exp,
    // no subject) rejects the request; the decoded payload is never used as
    // a fallback.
    let claims = botsecurity_core::verified_jwt::verify_hs256_jwt(token, secret)
        .map_err(|e| format!("Invalid JWT token: {e}"))?;
    Ok(stable_user_uuid(&claims.sub))
}

#[derive(Debug, QueryableByName, serde::Serialize)]
pub struct EmailLabelRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Varchar)]
    pub name: String,
    #[diesel(sql_type = Varchar)]
    pub color: String,
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
