//! Cloud request adapter for the shared commercial context (#4225).
//!
//! Authentication comes from the verified Bearer token; authorization is
//! always resolved afresh against memberships/grants. Scoped queries go through
//! `saas_commercial_record_links` keyed by installation + seller + account, so
//! a person who belongs to two partner organizations never mixes their data.
//! Every scoped DB read enters a transaction-local context (`gb.commercial.*`)
//! for row policies and leaves the pooled connection without state.

use std::collections::HashMap;
use axum::http::HeaderMap;
use botbilling::commercial::{
    authorize_operation, resolve_commercial_context, CommercialContext, CommercialOperation,
    CommercialRefusal, CommercialRefusalCode, CommercialRequest, Permission,
};
use diesel::connection::Connection;
use diesel::prelude::*;
use uuid::Uuid;

use crate::api::is_super_admin;

pub use crate::commercial_record_scope::*;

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
    let ctx = resolve_commercial_context(conn, &commercial_request)?;
    if request.operation.is_seller_write() {
        crate::saas_reconciliation_store::ensure_multi_seller_gate(
            conn,
            request.installation_id,
        )?;
    }
    Ok(ctx)
}

pub(crate) fn map_db_error(context: &str, error: impl std::fmt::Display) -> CommercialRefusal {
    CommercialRefusal::new(
        CommercialRefusalCode::InvalidInput,
        format!("{context}: {error}"),
    )
}

/// Transaction-local GUC values for row policies. The tuple is pure so the
/// partition can be verified without a database connection.
#[must_use]
pub fn scope_guc_values(ctx: &CommercialContext) -> [(&'static str, String); 6] {
    let account = ctx
        .customer_account
        .as_ref()
        .map_or_else(|| "none".to_string(), |a| a.id.to_string());
    let actor = ctx
        .actor
        .user_id
        .map_or_else(|| "none".to_string(), |id| id.to_string());
    [
        ("gb.commercial.installation_id", ctx.installation_id.to_string()),
        ("gb.commercial.seller_id", ctx.seller.id.to_string()),
        ("gb.commercial.customer_account_id", account),
        ("gb.commercial.customer_branch_id", ctx.customer_branch_id.map_or_else(|| "none".to_string(), |id| id.to_string())),
        ("gb.commercial.actor_id", actor),
        ("gb.commercial.permission", format!("{:?}", ctx.operation.required_permission()).to_lowercase()),
    ]
}

fn set_scope_gucs(conn: &mut PgConnection, ctx: &CommercialContext) -> QueryResult<()> {
    for (name, value) in scope_guc_values(ctx) {
        diesel::sql_query("SELECT set_config($1, $2, true)")
            .bind::<diesel::sql_types::Text, _>(name)
            .bind::<diesel::sql_types::Text, _>(value)
            .execute(conn)?;
    }
    Ok(())
}

/// Clears session-level scope state defensively after a pooled operation.
/// Transaction-local values are already discarded on commit/rollback; this
/// protects callers that reuse a connection outside the transaction helper.
pub fn clear_pooled_scope_state(conn: &mut PgConnection) -> QueryResult<()> {
    for name in [
        "gb.commercial.installation_id",
        "gb.commercial.seller_id",
        "gb.commercial.customer_account_id",
        "gb.commercial.customer_branch_id",
        "gb.commercial.actor_id",
        "gb.commercial.permission",
    ] {
        diesel::sql_query("SELECT set_config($1, '', false)")
            .bind::<diesel::sql_types::Text, _>(name)
            .execute(conn)?;
    }
    Ok(())
}

pub(crate) fn scoped_transaction<T>(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    run: impl FnOnce(&mut PgConnection) -> Result<T, CommercialRefusal>,
) -> Result<T, CommercialRefusal> {
    let result = conn.transaction::<Result<T, CommercialRefusal>, diesel::result::Error, _>(|tx| {
        if let Err(error) = set_scope_gucs(tx, ctx) {
            return Ok(Err(map_db_error("commercial scope context failed", error)));
        }
        Ok(run(tx))
    });
    match result {
        Ok(inner) => inner,
        Err(error) => Err(map_db_error("commercial scope transaction failed", error)),
    }
}

/// Authorizes an operation against the resolved context before any query runs.
pub fn authorize_scoped_operation(
    ctx: &CommercialContext,
    operation: CommercialOperation,
) -> Result<(), CommercialRefusal> {
    authorize_operation(ctx, operation)
}

#[cfg(test)]
#[path = "commercial_scope_tests.rs"]
mod tests;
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

/// Warm cache double for deterministic offline tests. Production callers use
/// `scoped_cache_invalidation`; every entry is keyed by the full context key.
#[derive(Default, Debug)]
pub struct ScopedResultCache {
    entries: HashMap<String, String>,
}

impl ScopedResultCache {
    pub fn insert_for(&mut self, ctx: &CommercialContext, namespace: &str, resource: &str, value: String) {
        self.entries.insert(ctx.cache_key(namespace, resource), value);
    }

    #[must_use]
    pub fn get_for(&self, ctx: &CommercialContext, namespace: &str, resource: &str) -> Option<&str> {
        self.entries
            .get(&ctx.cache_key(namespace, resource))
            .map(String::as_str)
    }

    pub fn invalidate_context(&mut self, ctx: &CommercialContext, namespaces: &[&str], resource: &str) {
        for key in scoped_cache_invalidation(ctx, namespaces, resource) {
            self.entries.remove(&key);
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Simulated pooled-connection state used to prove that reused connections
/// clear the previous commercial scope before serving another account.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct ScopedConnectionState {
    pub installation_id: Option<Uuid>,
    pub seller_id: Option<Uuid>,
    pub customer_account_id: Option<Uuid>,
    pub actor_id: Option<Uuid>,
    pub permission: Option<Permission>,
}

impl ScopedConnectionState {
    pub fn enter(&mut self, ctx: &CommercialContext) {
        self.installation_id = Some(ctx.installation_id);
        self.seller_id = Some(ctx.seller.id);
        self.customer_account_id = ctx.customer_account.as_ref().map(|a| a.id);
        self.actor_id = ctx.actor.user_id;
        self.permission = Some(ctx.operation.required_permission());
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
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
