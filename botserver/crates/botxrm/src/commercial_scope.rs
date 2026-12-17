//! Shared commercial context adapter for XRM (#4225).
//!
//! CRM branches that carry a `saas_customer_service_bindings` row resolve the
//! same typed `CommercialContext` as Cloud, Products and Billing. Branch lookup
//! happens first, then memberships/grants are resolved afresh; ambiguous
//! bindings or unresolved ownership deny access instead of using a default
//! branch. Branches with no commercial binding keep their legacy tenant scope.

use axum::http::HeaderMap;
use botbilling::commercial::{
    authorize_operation, resolve_commercial_context, CommercialContext, CommercialOperation,
    CommercialRefusal, CommercialRefusalCode, CommercialRequest,
};
use diesel::prelude::*;
use uuid::Uuid;

#[derive(QueryableByName)]
struct BindingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_account_id: Uuid,
}

fn active_bindings_for_branch(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<BindingRow>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT installation_id, provider_id, customer_account_id \
           FROM saas_customer_service_bindings \
          WHERE customer_branch_id = $1 AND status = 'active' \
          ORDER BY installation_id, customer_account_id LIMIT 2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<BindingRow>(conn)
    .map_err(|e| {
        CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            format!("XRM commercial binding lookup failed: {e}"),
        )
    })
}

fn actor_user_id(headers: &HeaderMap) -> Option<Uuid> {
    botsecurity_core::tenant::user_id_from_claims(headers)
        .and_then(|subject| Uuid::parse_str(subject.trim()).ok())
}

fn platform_admin(conn: &mut PgConnection, headers: &HeaderMap) -> bool {
    botsecurity_auth::platform_admin::is_platform_admin(conn, headers).unwrap_or(false)
}

/// Applies the shared policy to a resolved context before an XRM read/write.
pub fn authorize_xrm_context(
    ctx: &CommercialContext,
    operation: CommercialOperation,
) -> Result<(), CommercialRefusal> {
    authorize_operation(ctx, operation)
}

/// Resolves the commercial context for an XRM branch and operation. Returns
/// `Ok(None)` only when the branch has no commercial binding at all.
pub fn resolve_xrm_context(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    target_branch_id: Uuid,
    operation: CommercialOperation,
) -> Result<Option<CommercialContext>, CommercialRefusal> {
    if target_branch_id.is_nil() {
        return Ok(None);
    }
    let bindings = active_bindings_for_branch(conn, target_branch_id)?;
    if bindings.len() > 1 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::AmbiguousOwnership,
            "More than one active seller binding serves this XRM branch.",
        ));
    }
    let Some(binding) = bindings.into_iter().next() else {
        return Ok(None);
    };
    let user_id = actor_user_id(headers);
    let is_admin = platform_admin(conn, headers);
    if !is_admin && user_id.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "Authentication is required before reading this commercial XRM branch.",
        ));
    }
    let request = CommercialRequest {
        installation_id: binding.installation_id,
        actor_user_id: user_id,
        platform_admin: is_admin,
        target_provider_id: Some(binding.provider_id),
        target_customer_account_id: Some(binding.customer_account_id),
        target_customer_branch_id: Some(target_branch_id),
        target_service_scope: None,
        operation,
    };
    let ctx = resolve_commercial_context(conn, &request)?;
    authorize_xrm_context(&ctx, operation)?;
    Ok(Some(ctx))
}

/// Central guard used by `crate::scope::branch_from_jwt`: returns the branch
/// only when the resolved commercial context authorizes the read, otherwise
/// the nil branch (no CRM data).
pub fn authorize_xrm_branch(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    target_branch_id: Uuid,
) -> bool {
    match resolve_xrm_context(conn, headers, target_branch_id, CommercialOperation::List) {
        Ok(_) => true,
        Err(error) => {
            log::warn!(
                "XRM commercial scope refused branch {target_branch_id}: {}",
                error.code.as_str()
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbilling::commercial::{
        local_installation_id, ActorKind, CommercialActor, CustomerAccountIdentity,
        CustomerAccountStatus, ProviderIdentity, ProviderStatus,
    };

    #[test]
    fn provider_staff_context_cannot_use_customer_xrm_scope() {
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
        let staff_ctx = CommercialContext {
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
                kind: ActorKind::ProviderStaff,
                provider_id: Some(Uuid::from_u128(5)),
                grant_active: true,
                customer_org_id: None,
                customer_branch_id: None,
            },
            operation: CommercialOperation::Detail,
            multi_seller_enabled: true,
        };
        let err = authorize_xrm_context(&staff_ctx, CommercialOperation::Detail)
            .expect_err("provider staff cannot read customer CRM");
        assert_eq!(err.code, CommercialRefusalCode::Forbidden);
    }
}
