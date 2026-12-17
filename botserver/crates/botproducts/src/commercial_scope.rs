//! Shared commercial context adapter for Products (#4225).
//!
//! Product catalogue reads and offer writes resolve the same typed
//! `CommercialContext` as Cloud and Billing, using the verified JWT subject and
//! fresh membership/grant rows. No seller is inferred from request bodies or
//! e-mail; a caller that supplies an explicit commercial selector must resolve
//! cleanly or is refused instead of falling back to a default branch.

use axum::http::HeaderMap;
use botbilling::commercial::{
    authorize_operation, resolve_commercial_context, CommercialContext, CommercialOperation,
    CommercialRefusal, CommercialRefusalCode, CommercialRequest,
};
use diesel::prelude::*;
use uuid::Uuid;

pub struct ProductScopeRequest<'a> {
    pub installation_id: Uuid,
    pub provider_id: Option<Uuid>,
    pub customer_account_id: Option<Uuid>,
    pub customer_branch_id: Option<Uuid>,
    pub service_scope: Option<&'a str>,
    pub operation: CommercialOperation,
}

#[derive(QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    present: bool,
}

fn platform_admin(conn: &mut PgConnection, headers: &HeaderMap) -> bool {
    let Some(subject) = botsecurity_core::tenant::user_id_from_claims(headers) else {
        return false;
    };
    let Ok(user_id) = Uuid::parse_str(subject.trim()) else {
        return false;
    };
    diesel::sql_query(
        "SELECT EXISTS( \
           SELECT 1 FROM user_organizations uo \
           JOIN organizations o ON o.org_id = uo.org_id \
          WHERE uo.user_id = $1 AND lower(o.slug) = 'default' \
            AND lower(COALESCE(uo.role, '')) IN ('admin', 'owner', 'super_admin') \
         ) AS present",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<ExistsRow>(conn)
    .map(|row| row.present)
    .unwrap_or(false)
}

/// Resolves the typed commercial context for an authenticated Products
/// request. Authentication comes from the verified JWT subject only.
pub fn resolve_product_context(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    request: &ProductScopeRequest<'_>,
) -> Result<CommercialContext, CommercialRefusal> {
    let actor_user_id = botsecurity_core::tenant::user_id_from_claims(headers)
        .and_then(|subject| Uuid::parse_str(subject.trim()).ok());
    let is_admin = platform_admin(conn, headers);
    if !is_admin && actor_user_id.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "Authentication is required before resolving commercial scope.",
        ));
    }
    let commercial_request = CommercialRequest {
        installation_id: request.installation_id,
        actor_user_id,
        platform_admin: is_admin,
        target_provider_id: request.provider_id,
        target_customer_account_id: request.customer_account_id,
        target_customer_branch_id: request.customer_branch_id,
        target_service_scope: request.service_scope,
        operation: request.operation,
    };
    resolve_commercial_context(conn, &commercial_request)
}

/// Applies the shared authorization policy to a resolved context.
pub fn authorize_product_operation(
    ctx: &CommercialContext,
    operation: CommercialOperation,
) -> Result<(), CommercialRefusal> {
    authorize_operation(ctx, operation)
}

/// Returns the branch Products data must use for the resolved context. An
/// ambiguous or unresolved owner is refused, never defaulted.
pub fn scoped_product_branch(ctx: &CommercialContext) -> Result<Uuid, CommercialRefusal> {
    ctx.validate_integrity()?;
    if ctx.operation.requires_customer_account() && ctx.customer_branch_id.is_some() {
        if let Some(branch) = ctx.customer_branch_id {
            return Ok(branch);
        }
    }
    if let Some(branch) = ctx.customer_branch_id.or(Some(ctx.seller_branch_id)) {
        if branch.is_nil() {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::UnresolvedRelationship,
                "No branch resolves this commercial product scope.",
            ));
        }
        return Ok(branch);
    }
    Err(CommercialRefusal::new(
        CommercialRefusalCode::UnresolvedRelationship,
        "No branch resolves this commercial product scope.",
    ))
}

pub fn refusal_code(err: &CommercialRefusal) -> &'static str {
    err.code.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbilling::commercial::{
        local_installation_id, ActorKind, CommercialActor, CustomerAccountIdentity,
        CustomerAccountStatus, ProviderIdentity, ProviderStatus,
    };

    #[test]
    fn scoped_branch_uses_customer_branch_for_customer_reads_and_seller_for_offers() {
        let seller = ProviderIdentity {
            id: Uuid::from_u128(5),
            installation_id: local_installation_id(),
            operating_org_id: Uuid::from_u128(100),
            commercial_branch_id: Uuid::from_u128(200),
            slug: "seller".to_string(),
            display_name: "Seller".to_string(),
            status: ProviderStatus::Active,
            revision: 1,
        };
        let account = CustomerAccountIdentity {
            id: Uuid::from_u128(30),
            installation_id: local_installation_id(),
            provider_id: seller.id,
            customer_org_id: Uuid::from_u128(400),
            customer_branch_id: Uuid::from_u128(500),
            service_scope: "workspace".to_string(),
            relationship_id: Uuid::from_u128(600),
            status: CustomerAccountStatus::Active,
            revision: 1,
        };
        let mut ctx = CommercialContext {
            installation_id: local_installation_id(),
            seller_org_id: seller.operating_org_id,
            seller_branch_id: seller.commercial_branch_id,
            seller,
            customer_org_id: Some(account.customer_org_id),
            customer_branch_id: Some(account.customer_branch_id),
            relationship_id: Some(account.relationship_id),
            customer_account: Some(account),
            actor: CommercialActor {
                user_id: Some(Uuid::from_u128(42)),
                installation_id: local_installation_id(),
                kind: ActorKind::CustomerAdmin,
                provider_id: None,
                grant_active: false,
                customer_org_id: Some(Uuid::from_u128(400)),
                customer_branch_id: Some(Uuid::from_u128(500)),
            },
            operation: CommercialOperation::List,
            multi_seller_enabled: true,
        };
        assert_eq!(scoped_product_branch(&ctx).expect("branch"), Uuid::from_u128(500));
        ctx.operation = CommercialOperation::ManageOffers;
        assert_eq!(scoped_product_branch(&ctx).expect("branch"), Uuid::from_u128(500));
        ctx.customer_account = None;
        ctx.customer_org_id = None;
        ctx.customer_branch_id = None;
        assert_eq!(scoped_product_branch(&ctx).expect("branch"), Uuid::from_u128(200));
    }
}
