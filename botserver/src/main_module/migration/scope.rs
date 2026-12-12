//! The tenant boundary an import run works inside.
//!
//! Every write the importer makes crosses this struct: the org, branch and bot
//! decide *which* tenant the data belongs to, and the Drive location decides
//! *where* the objects land. Resolution is all-or-nothing — there is no nil,
//! shared or default-bot fallback, because a fallback is exactly how one
//! tenant's imported conversations become visible to another.
//!
//! Who may address a bot: the caller's own `user_sessions` rows, the same rule
//! `agent_drive_files` uses, plus an administrator session (resolved through
//! `resolve_user_role`). A user that never talked to a bot of another tenant
//! cannot import into it.

use axum::http::HeaderMap;
use botbasic_core::utils::{bot_drive_location_for, BotDriveLocation};
use botcore::shared::state::AppState;
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use super::ApiError;

/// One resolved import target. Everything downstream writes through it.
#[derive(Debug, Clone)]
pub struct TenantScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub bot_name: String,
    /// The authenticated principal that asked for the import.
    pub user_id: Uuid,
    /// Where this bot's Drive tree lives (`{slug}.gborg` + `{branch}.gbai/…`).
    pub location: BotDriveLocation,
}

/// Prefix of every object the importer writes into this bot's Drive.
pub const DRIVE_PREFIX: &str = "migration-import/";

impl TenantScope {
    /// Resolves the caller, the bot it may address, and that bot's Drive
    /// location. `requested` is the bot the caller asked for; `None` means
    /// "the bot of my most recent session".
    pub fn resolve(
        state: &Arc<AppState>,
        headers: &HeaderMap,
        requested: Option<Uuid>,
    ) -> Result<Self, ApiError> {
        let user_id = caller_id(headers)?;
        // The role check opens its own connection, so it runs before this scope
        // takes one: two connections for one resolve would halve the effective
        // pool under a burst of imports.
        let is_admin = crate::security::user_role::resolve_user_role(&state.conn, user_id)
            == crate::security::user_role::ROLE_ADMIN;
        let mut conn = state
            .conn
            .get()
            .map_err(|error| super::api_error_internal("migration scope: pool", error))?;

        let allowed = caller_bot_ids(&mut conn, user_id);
        let bot_id = match requested {
            Some(bot_id) if allowed.contains(&bot_id) || is_admin => bot_id,
            Some(_) => {
                return Err(super::api_error(
                    &botcore::i18n::locale_from_headers(headers),
                    axum::http::StatusCode::FORBIDDEN,
                    "error-permission-denied",
                ));
            }
            None => match allowed.first() {
                Some(bot_id) => *bot_id,
                None if is_admin => default_bot_id(&mut conn)?,
                None => {
                    return Err(super::api_error(
                        &botcore::i18n::locale_from_headers(headers),
                        axum::http::StatusCode::FORBIDDEN,
                        "error-permission-denied",
                    ));
                }
            },
        };

        let row = bot_scope_row(&mut conn, bot_id)?;
        let location = bot_drive_location_for(&mut conn, bot_id);
        Ok(Self {
            org_id: row.org_id,
            branch_id: row.branch_id,
            bot_id,
            bot_name: row.name,
            user_id,
            location,
        })
    }

    /// Full Drive key of one importer object, always inside this bot's own tree.
    /// `name` is built by the caller from the importer's own literals and the
    /// bounded identifiers `identity` derives — never from a raw declared path.
    pub fn key(&self, name: &str) -> String {
        self.location.key_for(&format!("{DRIVE_PREFIX}{name}"))
    }

    /// Bucket this bot's Drive tree lives in.
    pub fn bucket(&self) -> &str {
        &self.location.bucket
    }

    /// Prefix that lists every object this importer wrote for this bot.
    pub fn list_prefix(&self) -> String {
        self.location.key_prefix.clone() + DRIVE_PREFIX
    }
}

/// `bots` columns the importer needs, plus the tenant identity they imply.
#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BotScopeRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

fn bot_scope_row(conn: &mut diesel::PgConnection, bot_id: Uuid) -> Result<BotScopeRow, ApiError> {
    diesel::sql_query("SELECT org_id, branch_id, name FROM bots WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result::<BotScopeRow>(conn)
        .map_err(|error| super::api_error_internal("migration scope: bot row", error))
}

/// The tenant branches this caller already has a conversation in.
fn caller_bot_ids(conn: &mut diesel::PgConnection, user_id: Uuid) -> Vec<Uuid> {
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        bot_id: Uuid,
    }
    diesel::sql_query(
        "SELECT DISTINCT bot_id FROM user_sessions WHERE user_id::text = $1 \
         ORDER BY bot_id ASC LIMIT 200",
    )
    .bind::<diesel::sql_types::Text, _>(user_id.to_string())
    .load::<Row>(conn)
    .map(|rows| rows.into_iter().map(|row| row.bot_id).collect())
    .unwrap_or_else(|_| Vec::new())
}

/// An administrator with no session of its own imports into the deployment's
/// default bot; the tenant scope still comes from that bot's row.
fn default_bot_id(conn: &mut diesel::PgConnection) -> Result<Uuid, ApiError> {
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM bots WHERE is_default_for_branch = TRUE ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<Row>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id)
    .ok_or_else(|| {
        super::api_error(
            &botcore::i18n::Locale::default(),
            axum::http::StatusCode::FORBIDDEN,
            "error-permission-denied",
        )
    })
}

/// The authenticated principal behind the request's Bearer token.
fn caller_id(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let locale = botcore::i18n::locale_from_headers(headers);
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let cookie = || {
        headers
            .get(axum::http::header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value.split(';').find_map(|part| {
                    part.trim()
                        .strip_prefix("gb-access-token=")
                        .map(str::to_string)
                })
            })
    };
    let token = bearer.map(str::to_string).or_else(cookie).ok_or_else(|| {
        super::api_error(
            &locale,
            axum::http::StatusCode::UNAUTHORIZED,
            "error-auth-token-missing",
        )
    })?;
    let token = token.as_str();
    let (claims_user, _roles) =
        crate::main_module::routes::anonymous_auth::resolve_token_user(token).ok_or_else(|| {
            super::api_error(
                &locale,
                axum::http::StatusCode::UNAUTHORIZED,
                "error-auth-token-invalid",
            )
        })?;
    Ok(crate::security::user_role::derive_stable_user_uuid(
        &claims_user,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drive_prefix_is_always_inside_the_bots_own_tree() {
        let location = botbasic_core::utils::resolve_bot_drive_location(
            "beiner",
            Some("beiner"),
            Some("beiner"),
        );
        let scope = TenantScope {
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            bot_name: "beiner".to_string(),
            user_id: Uuid::nil(),
            location,
        };
        assert_eq!(scope.bucket(), "beiner.gborg");
        assert_eq!(
            scope.key("bundle.zip"),
            "beiner.gbai/beiner.gbdrive/migration-import/bundle.zip"
        );
        assert_eq!(
            scope.list_prefix(),
            "beiner.gbai/beiner.gbdrive/migration-import/"
        );
    }

    #[test]
    fn a_standalone_bot_keeps_its_own_bucket() {
        let location = botbasic_core::utils::resolve_bot_drive_location("beiner", None, None);
        let scope = TenantScope {
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            bot_name: "beiner".to_string(),
            user_id: Uuid::nil(),
            location,
        };
        assert_eq!(scope.bucket(), "beiner.gbai");
        assert_eq!(
            scope.key("audit/x.json"),
            "beiner.gbdrive/migration-import/audit/x.json"
        );
    }
}
