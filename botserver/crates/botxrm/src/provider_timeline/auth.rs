//! Provider-grant resolution for the XRM selling-organization timeline
//! (#4238). Roles and scopes mirror the delegated provider workspace without
//! depending on Cloud handlers: only active grants for the verified actor are
//! visible, revoked/expired grants are ignored, and each capability is checked
//! from the role plus optional `extra_scopes`.

use axum::http::HeaderMap;
use diesel::prelude::*;
use diesel::OptionalExtension;
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Uuid as DieselUuid};
use std::collections::BTreeSet;
use uuid::Uuid;

use super::ProviderTimelineError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    WorkspaceRead,
    BillingRead,
    CustomersSearch,
    CustomersDetail,
    AuditRead,
    SupportRetry,
    SyncRetry,
}

impl Scope {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "workspace_read" => Some(Self::WorkspaceRead),
            "billing_read" => Some(Self::BillingRead),
            "customers_search" => Some(Self::CustomersSearch),
            "customers_detail" => Some(Self::CustomersDetail),
            "audit_read" => Some(Self::AuditRead),
            "support_retry" => Some(Self::SupportRetry),
            "sync_retry" => Some(Self::SyncRetry),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceRead => "workspace_read",
            Self::BillingRead => "billing_read",
            Self::CustomersSearch => "customers_search",
            Self::CustomersDetail => "customers_detail",
            Self::AuditRead => "audit_read",
            Self::SupportRetry => "support_retry",
            Self::SyncRetry => "sync_retry",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Grant {
    pub provider_org_id: Uuid,
    pub provider_name: String,
    pub provider_slug: String,
    pub role: String,
    pub scopes: BTreeSet<Scope>,
    pub operating_branch_id: Option<Uuid>,
    pub default_currency: Option<String>,
    pub timezone: Option<String>,
}

impl Grant {
    #[must_use]
    pub fn allows(&self, scope: Scope) -> bool {
        self.scopes.contains(&scope)
    }

    #[must_use]
    pub fn can_retry(&self) -> bool {
        self.allows(Scope::SupportRetry) || self.allows(Scope::SyncRetry)
    }
}

/// Base scopes for a provider workspace role. Unknown roles get no scopes so a
/// malformed grant can never inherit timeline access.
#[must_use]
pub fn base_scopes(role: &str) -> BTreeSet<Scope> {
    use Scope::*;
    match role.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "admin" | "provider_admin" => [
            WorkspaceRead,
            BillingRead,
            CustomersSearch,
            CustomersDetail,
            AuditRead,
            SupportRetry,
            SyncRetry,
        ]
        .into_iter()
        .collect(),
        "catalog_editor" | "catalog" => {
            [WorkspaceRead, CustomersSearch, CustomersDetail, AuditRead]
                .into_iter()
                .collect()
        }
        "sales" => [
            WorkspaceRead,
            BillingRead,
            CustomersSearch,
            CustomersDetail,
            AuditRead,
        ]
        .into_iter()
        .collect(),
        "finance" => [
            WorkspaceRead,
            BillingRead,
            CustomersSearch,
            CustomersDetail,
            AuditRead,
        ]
        .into_iter()
        .collect(),
        "support" => [
            WorkspaceRead,
            BillingRead,
            CustomersSearch,
            CustomersDetail,
            AuditRead,
            SupportRetry,
            SyncRetry,
        ]
        .into_iter()
        .collect(),
        _ => BTreeSet::new(),
    }
}

/// Merges a role's base scopes with the active grant's `extra_scopes` array.
#[must_use]
pub fn scopes_for(role: &str, extra_scopes: &serde_json::Value) -> BTreeSet<Scope> {
    let mut scopes = base_scopes(role);
    if let Some(items) = extra_scopes.as_array() {
        for raw in items.iter().filter_map(serde_json::Value::as_str) {
            if let Some(scope) = Scope::parse(raw) {
                scopes.insert(scope);
            }
        }
    }
    scopes
}

#[derive(QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = DieselUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = Text)]
    provider_name: String,
    #[diesel(sql_type = Text)]
    provider_slug: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Jsonb)]
    extra_scopes: serde_json::Value,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    operating_branch_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    default_currency: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    timezone: Option<String>,
}

#[derive(QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    revoked: bool,
}

/// Resolves the signed-in actor from the verified JWT or suite session. Never
/// trusts an unverified client-supplied email header.
pub fn resolve_actor(conn: &mut PgConnection, headers: &HeaderMap) -> Result<(Option<Uuid>, String), ProviderTimelineError> {
    let email = crate::scope::email_from_jwt(headers)
        .or_else(|| crate::scope::email_from_session(headers))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .ok_or(ProviderTimelineError::unauthenticated())?;
    let user_id = diesel::sql_query(
        "SELECT id FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<Text, _>(&email)
    .get_result::<ActorRow>(conn)
    .optional()
    .map_err(|_| ProviderTimelineError::database())?
    .map(|row| row.id);
    Ok((user_id, email))
}

/// Active provider workspace grants for the actor, ordered by seller name.
/// Grants on unknown roles are omitted; a revoked grant never appears.
pub fn load_grants(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    email: &str,
) -> Result<Vec<Grant>, ProviderTimelineError> {
    let rows = diesel::sql_query(
        "SELECT g.provider_org_id, o.name AS provider_name, o.slug AS provider_slug, \
                g.role, g.extra_scopes, s.operating_branch_id, s.default_currency, s.timezone \
           FROM provider_workspace_grants g \
           JOIN organizations o ON o.org_id = g.provider_org_id \
           LEFT JOIN provider_workspace_settings s ON s.provider_org_id = g.provider_org_id \
          WHERE g.revoked_at IS NULL \
            AND (lower(g.user_email) = lower($1) \
                 OR ($2::uuid IS NOT NULL AND g.user_id = $2)) \
          ORDER BY o.name ASC, g.granted_at DESC",
    )
    .bind::<Text, _>(email)
    .bind::<Nullable<DieselUuid>, _>(user_id)
    .load::<GrantRow>(conn)
    .map_err(|error| {
        log::warn!("XRM provider timeline grant lookup failed: {error}");
        ProviderTimelineError::database()
    })?;
    let mut seen = BTreeSet::new();
    let mut grants = Vec::new();
    for row in rows {
        if !seen.insert(row.provider_org_id) {
            continue;
        }
        let scopes = scopes_for(&row.role, &row.extra_scopes);
        if scopes.is_empty() {
            continue;
        }
        grants.push(Grant {
            provider_org_id: row.provider_org_id,
            provider_name: row.provider_name,
            provider_slug: row.provider_slug,
            role: row.role,
            scopes,
            operating_branch_id: row.operating_branch_id,
            default_currency: row.default_currency,
            timezone: row.timezone,
        });
    }
    Ok(grants)
}

/// Explicit check that an actor's grant row is still active. Used for tests
/// and error messages; list queries already filter `revoked_at IS NULL`.
pub fn grant_is_active(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    email: &str,
) -> Result<bool, ProviderTimelineError> {
    diesel::sql_query(
        "SELECT (revoked_at IS NOT NULL) AS revoked FROM provider_workspace_grants \
          WHERE provider_org_id = $1 AND lower(user_email) = lower($2) LIMIT 1",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<Text, _>(email)
    .get_result::<BoolRow>(conn)
    .optional()
    .map(|row| row.is_some_and(|value| !value.revoked))
    .map_err(|_| ProviderTimelineError::database())
}
