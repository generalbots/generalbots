//! Authentication, delegated grant resolution and audit for provider
//! workspace operations (#4239).

use axum::http::HeaderMap;
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::provider_workspace::model::{
    ProviderActor, ProviderError, ProviderGrant, ProviderRole, ProviderScope,
};

#[derive(QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    user_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    user_email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    role: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    extra_scopes: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    revoked: bool,
}

#[derive(QueryableByName)]
pub struct WorkspaceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub role: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pub extra_scopes: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub operating_branch_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub default_currency: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub timezone: Option<String>,
}

impl GrantRow {
    fn into_grant(self) -> Result<ProviderGrant, ProviderError> {
        let role = ProviderRole::parse(&self.role).ok_or(ProviderError::Forbidden)?;
        let extra_scopes = parse_scope_list(&self.extra_scopes);
        Ok(ProviderGrant {
            id: self.id,
            provider_org_id: self.provider_org_id,
            user_id: self.user_id,
            user_email: self.user_email,
            role,
            extra_scopes,
            revoked: self.revoked,
        })
    }
}

pub fn parse_scope_list(value: &serde_json::Value) -> Vec<ProviderScope> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter_map(ProviderScope::parse)
                .collect()
        })
        .unwrap_or_default()
}

pub fn resolve_actor(
    conn: &mut PgConnection,
    headers: &HeaderMap,
) -> Result<ProviderActor, ProviderError> {
    let email = botsecurity_auth::platform_admin::email_from_bearer(headers)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .ok_or(ProviderError::Unauthenticated)?;
    let user_id = diesel::sql_query(
        "SELECT id FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(&email)
    .get_result::<ActorRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .map(|row| row.id);
    Ok(ProviderActor { user_id, email })
}

pub fn find_active_grant(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    actor: &ProviderActor,
) -> Result<Option<ProviderGrant>, ProviderError> {
    let row = diesel::sql_query(
        "SELECT id, provider_org_id, user_id, user_email, role, extra_scopes, \
                (revoked_at IS NOT NULL) AS revoked \
           FROM provider_workspace_grants \
          WHERE provider_org_id = $1 AND revoked_at IS NULL \
            AND (lower(user_email) = lower($2) \
                 OR ($3::uuid IS NOT NULL AND user_id = $3)) \
          ORDER BY granted_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Text, _>(&actor.email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(actor.user_id)
    .get_result::<GrantRow>(conn)
    .optional()
    .map_err(|_| ProviderError::Database)?;
    row.map(GrantRow::into_grant).transpose()
}

#[derive(Debug, Clone)]
pub struct AuthorizedProvider {
    pub actor: ProviderActor,
    pub grant: ProviderGrant,
}

pub fn require_provider(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    provider_org_id: Uuid,
    scope: ProviderScope,
) -> Result<AuthorizedProvider, ProviderError> {
    require_provider_any(conn, headers, provider_org_id, &[scope])
}

pub fn require_provider_any(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    provider_org_id: Uuid,
    scopes: &[ProviderScope],
) -> Result<AuthorizedProvider, ProviderError> {
    let actor = resolve_actor(conn, headers)?;
    let grant = find_active_grant(conn, provider_org_id, &actor)?
        .ok_or(ProviderError::Forbidden)?;
    if !scopes.iter().any(|scope| grant.allows(*scope)) {
        let required = scopes
            .first()
            .copied()
            .unwrap_or(ProviderScope::WorkspaceRead);
        return Err(ProviderError::ScopeDenied(required));
    }
    Ok(AuthorizedProvider { actor, grant })
}

pub fn list_active_workspaces(
    conn: &mut PgConnection,
    actor: &ProviderActor,
) -> Result<Vec<WorkspaceRow>, ProviderError> {
    diesel::sql_query(
        "SELECT g.provider_org_id AS org_id, o.name, g.role, g.extra_scopes, \
                COALESCE(s.operating_branch_id, ( \
                    SELECT p.commercial_branch_id FROM saas_providers p \
                     WHERE p.operating_org_id = g.provider_org_id \
                       AND p.status IN ('active', 'paused', 'retired') \
                     ORDER BY (p.status = 'active') DESC, p.created_at ASC LIMIT 1)) \
                    AS operating_branch_id, \
                COALESCE(s.default_currency, 'USD') AS default_currency, \
                COALESCE(s.timezone, 'UTC') AS timezone \
           FROM provider_workspace_grants g \
           JOIN organizations o ON o.org_id = g.provider_org_id \
           LEFT JOIN provider_workspace_settings s ON s.provider_org_id = g.provider_org_id \
          WHERE g.revoked_at IS NULL \
            AND (lower(g.user_email) = lower($1) \
                 OR ($2::uuid IS NOT NULL AND g.user_id = $2)) \
          ORDER BY o.name ASC",
    )
    .bind::<diesel::sql_types::Text, _>(&actor.email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(actor.user_id)
    .load::<WorkspaceRow>(conn)
    .map_err(|_| ProviderError::Database)
}

#[derive(Debug, Clone)]
pub struct AuditEntry<'a> {
    pub provider_org_id: Uuid,
    pub actor: &'a ProviderActor,
    pub action: &'a str,
    pub entity: &'a str,
    pub entity_id: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub details: serde_json::Value,
}

pub fn record_audit(
    conn: &mut PgConnection,
    entry: AuditEntry<'_>,
) -> Result<(), ProviderError> {
    diesel::sql_query(
        "INSERT INTO provider_audit_log \
         (id, provider_org_id, actor_user_id, actor_email, action, entity, entity_id, \
          reason, details, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(entry.provider_org_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(entry.actor.user_id)
    .bind::<diesel::sql_types::Text, _>(&entry.actor.email)
    .bind::<diesel::sql_types::Text, _>(entry.action)
    .bind::<diesel::sql_types::Text, _>(entry.entity)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(entry.entity_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(entry.reason)
    .bind::<diesel::sql_types::Jsonb, _>(&entry.details)
    .execute(conn)
    .map_err(|_| ProviderError::Database)?;
    Ok(())
}

pub fn authorize_financial_change(
    grant: &ProviderGrant,
    confirmed: bool,
    impact_acknowledged: bool,
    reason: &str,
) -> Result<(), ProviderError> {
    if !grant.allows(ProviderScope::FinanceWrite) {
        return Err(ProviderError::ScopeDenied(ProviderScope::FinanceWrite));
    }
    if reason.trim().chars().count() < 4 {
        return Err(ProviderError::InvalidInput(
            "A finance change requires an audit reason.".to_string(),
        ));
    }
    if !confirmed || !impact_acknowledged {
        return Err(ProviderError::InvalidInput(
            "Financial changes require explicit confirmation and impact acknowledgement."
                .to_string(),
        ));
    }
    Ok(())
}
