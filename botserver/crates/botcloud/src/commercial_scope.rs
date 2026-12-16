//! Cloud request adapter for the shared commercial context (#4225).
//!
//! Authentication comes from the verified Bearer token; authorization is
//! always resolved afresh against memberships/grants. Scoped queries go through
//! `saas_commercial_record_links` keyed by installation + seller + account, so
//! a person who belongs to two partner organizations never mixes their data.

use axum::http::HeaderMap;
use botbilling::commercial::{
    authorize_operation, resolve_commercial_context, CommercialContext, CommercialOperation,
    CommercialRefusal, CommercialRefusalCode, CommercialRequest,
};
use diesel::prelude::*;
use uuid::Uuid;

use crate::api::is_super_admin;

pub struct ScopedRequest<'a> {
    pub installation_id: Uuid,
    pub target_provider_id: Option<Uuid>,
    pub target_customer_account_id: Option<Uuid>,
    pub target_customer_branch_id: Option<Uuid>,
    pub target_service_scope: Option<&'a str>,
    pub operation: CommercialOperation,
}

/// Resolves the commercial context for an HTTP request after authenticating
/// its subject. Never reads seller identity from the body or e-mail.
pub fn resolve_http_context(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    request: &ScopedRequest<'_>,
) -> Result<CommercialContext, CommercialRefusal> {
    let platform_admin = is_super_admin(headers, conn).map_err(|e| {
        CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            format!("platform admin resolution failed: {e}"),
        )
    })?;
    let actor_user_id = crate::branch_scope::subject_from_headers(headers);
    if !platform_admin && actor_user_id.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "Authentication is required before resolving commercial scope.",
        ));
    }
    let commercial_request = CommercialRequest {
        installation_id: request.installation_id,
        actor_user_id,
        platform_admin,
        target_provider_id: request.target_provider_id,
        target_customer_account_id: request.target_customer_account_id,
        target_customer_branch_id: request.target_customer_branch_id,
        target_service_scope: request.target_service_scope,
        operation: request.operation,
    };
    resolve_commercial_context(conn, &commercial_request)
}

/// Lists record ids only inside the resolved installation/seller/account scope.
pub fn list_scoped_record_ids(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<Vec<Uuid>, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::List)?;
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this record query.",
        ));
    };
    #[derive(QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        record_id: Uuid,
    }
    let rows = diesel::sql_query(
        "SELECT record_id FROM saas_commercial_record_links \
          WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
            AND record_type = $4 AND status = 'active' \
          ORDER BY created_at ASC, record_id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
    .bind::<diesel::sql_types::Uuid, _>(account.id)
    .bind::<diesel::sql_types::Text, _>(record_type)
    .load::<IdRow>(conn)
    .map_err(|e| {
        CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            format!("scoped record query failed: {e}"),
        )
    })?;
    Ok(rows.into_iter().map(|r| r.record_id).collect())
}

/// Counts records inside the same resolved scope for list/count badges.
pub fn count_scoped_records(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<i64, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Count)?;
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this count query.",
        ));
    };
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_commercial_record_links \
          WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
            AND record_type = $4 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
    .bind::<diesel::sql_types::Uuid, _>(account.id)
    .bind::<diesel::sql_types::Text, _>(record_type)
    .get_result::<CountRow>(conn)
    .map(|r| r.count)
    .map_err(|e| {
        CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            format!("scoped count query failed: {e}"),
        )
    })
}

/// Cache keys to invalidate when a commercial record changes. Partitioned by
/// installation, seller, account, actor and permission via
/// [`CommercialContext::cache_key`].
#[must_use]
pub fn scoped_cache_invalidation(ctx: &CommercialContext, namespaces: &[&str], resource: &str) -> Vec<String> {
    namespaces
        .iter()
        .map(|namespace| ctx.cache_key(namespace, resource))
        .collect()
}

/// JSON body for a typed commercial refusal.
#[must_use]
pub fn refusal_json(err: &CommercialRefusal) -> String {
    serde_json::json!({
        "error": err.code.as_str(),
        "message": err.message,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_json_keeps_machine_code_and_message() {
        let err = CommercialRefusal::new(
            CommercialRefusalCode::CrossProviderAccess,
            "The actor cannot read this account.",
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&refusal_json(&err)).expect("json");
        assert_eq!(parsed["error"].as_str(), Some("cross_provider_access"));
        assert_eq!(parsed["message"].as_str(), Some("The actor cannot read this account."));
    }
}
