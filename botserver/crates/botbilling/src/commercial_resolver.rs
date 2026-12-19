//! Fresh database resolution of commercial context (#4225).

use diesel::prelude::*;
use uuid::Uuid;

use crate::commercial_policy::{authorize_operation, forbidden};
use crate::commercial_types::*;

#[derive(Debug, Clone)]
pub struct CommercialRequest<'a> {
    pub installation_id: Uuid,
    pub actor_user_id: Option<Uuid>,
    pub platform_admin: bool,
    pub target_provider_id: Option<Uuid>,
    pub target_customer_account_id: Option<Uuid>,
    pub target_customer_branch_id: Option<Uuid>,
    pub target_service_scope: Option<&'a str>,
    pub operation: CommercialOperation,
}

#[derive(QueryableByName)]
struct ProviderRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    operating_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    commercial_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    display_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

#[derive(QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    installation_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

#[derive(QueryableByName)]
struct BindingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    service_scope: String,
}

#[derive(QueryableByName)]
struct MembershipRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    role: Option<String>,
}

#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    role: String,
}

#[derive(QueryableByName)]
struct FeatureRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    multi_seller_enabled: bool,
}

fn load_provider(
    conn: &mut PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
) -> Result<Option<ProviderIdentity>, CommercialRefusal> {
    let row = diesel::sql_query(
        "SELECT id, installation_id, operating_org_id, commercial_branch_id, slug, \
                display_name, status, revision \
           FROM saas_providers \
          WHERE installation_id = $1 AND id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .get_result::<ProviderRow>(conn)
    .optional()
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("provider lookup: {e}")))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let status = ProviderStatus::parse(&row.status).ok_or_else(|| {
        CommercialRefusal::new(
            CommercialRefusalCode::Conflict,
            format!("unknown provider status '{}'", row.status),
        )
    })?;
    Ok(Some(ProviderIdentity {
        id: row.id,
        installation_id: row.installation_id,
        operating_org_id: row.operating_org_id,
        commercial_branch_id: row.commercial_branch_id,
        slug: row.slug,
        display_name: row.display_name,
        status,
        revision: row.revision,
    }))
}

fn load_account(
    conn: &mut PgConnection,
    installation_id: Uuid,
    account_id: Uuid,
) -> Result<Option<AccountRow>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT id, installation_id, provider_id, customer_org_id, status, revision \
           FROM saas_customer_accounts \
          WHERE installation_id = $1 AND id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .get_result::<AccountRow>(conn)
    .optional()
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("account lookup: {e}")))
}

fn binding_for_scope(
    conn: &mut PgConnection,
    installation_id: Uuid,
    account_id: Uuid,
    target_branch_id: Option<Uuid>,
    target_scope: Option<&str>,
) -> Result<Option<BindingRow>, CommercialRefusal> {
    let target_scope_owned = target_scope.map(str::to_string);
    let rows = diesel::sql_query(
        "SELECT id, customer_org_id, customer_branch_id, service_scope \
           FROM saas_customer_service_bindings \
          WHERE installation_id = $1 AND customer_account_id = $2 AND status = 'active' \
            AND ($3::uuid IS NULL OR customer_branch_id = $3) \
            AND ($4::text IS NULL OR service_scope = $4) \
          ORDER BY created_at ASC LIMIT 2",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(target_branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(target_scope_owned)
    .load::<BindingRow>(conn)
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("binding lookup: {e}")))?;
    if rows.len() > 1 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::AmbiguousOwnership,
            "More than one active customer binding matches; select an explicit branch and scope.",
        ));
    }
    Ok(rows.into_iter().next())
}

fn active_grant_role(
    conn: &mut PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
    user_id: Uuid,
) -> Result<Option<String>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT role FROM saas_provider_grants \
          WHERE installation_id = $1 AND provider_id = $2 AND grantee_user_id = $3 \
            AND status = 'active' LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<GrantRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.role))
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("grant lookup: {e}")))
}

fn membership_role(
    conn: &mut PgConnection,
    user_id: Uuid,
    org_id: Uuid,
) -> Result<Option<String>, CommercialRefusal> {
    diesel::sql_query(
        "SELECT uo.role \
           FROM user_organizations uo \
          WHERE uo.user_id = $1 AND uo.org_id = $2 \
          ORDER BY uo.is_default DESC NULLS LAST, uo.joined_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<MembershipRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.role.unwrap_or_default().to_ascii_lowercase()))
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("membership lookup: {e}")))
}

fn multi_seller_enabled(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<bool, CommercialRefusal> {
    diesel::sql_query(
        "SELECT multi_seller_enabled FROM saas_installations WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<FeatureRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.multi_seller_enabled).unwrap_or(false))
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("installation lookup: {e}")))
}

fn membership_is_admin(role: &str) -> bool {
    matches!(role, "admin" | "owner" | "administrator")
}

fn refusal(code: CommercialRefusalCode, message: &str) -> CommercialRefusal {
    CommercialRefusal::new(code, message)
}

fn resolve_customer_identity(
    conn: &mut PgConnection,
    installation_id: Uuid,
    seller_id: Uuid,
    account: AccountRow,
    target_branch_id: Option<Uuid>,
    target_scope: Option<&str>,
    membership_user_id: Option<Uuid>,
) -> Result<(Option<String>, CustomerAccountIdentity), CommercialRefusal> {
    if account.provider_id != seller_id || account.installation_id != installation_id {
        return Err(refusal(
            CommercialRefusalCode::AccountProviderMismatch,
            "Customer account does not match the resolved seller.",
        ));
    }
    let role = match membership_user_id {
        Some(user_id) => Some(membership_role(conn, user_id, account.customer_org_id)?.ok_or_else(
            || refusal(
                CommercialRefusalCode::CrossProviderAccess,
                "The actor is not a member of the customer organization.",
            ),
        )?),
        None => None,
    };
    let binding = binding_for_scope(
        conn,
        installation_id,
        account.id,
        target_branch_id,
        target_scope,
    )?
    .ok_or_else(|| {
        refusal(
            CommercialRefusalCode::UnresolvedRelationship,
            "No active customer service binding exists for this account.",
        )
    })?;
    if binding.customer_org_id != account.customer_org_id {
        return Err(refusal(
            CommercialRefusalCode::CrossProviderAccess,
            "Customer service binding belongs to a different organization.",
        ));
    }
    let status = CustomerAccountStatus::parse(&account.status).ok_or_else(|| {
        CommercialRefusal::new(
            CommercialRefusalCode::Conflict,
            format!("unknown customer account status '{}'", account.status),
        )
    })?;
    Ok((
        role,
        CustomerAccountIdentity {
            id: account.id,
            installation_id: account.installation_id,
            provider_id: account.provider_id,
            customer_org_id: account.customer_org_id,
            customer_branch_id: binding.customer_branch_id,
            service_scope: binding.service_scope,
            relationship_id: binding.id,
            status,
            revision: account.revision,
        },
    ))
}

fn require_account(account_row: Option<AccountRow>) -> Result<AccountRow, CommercialRefusal> {
    account_row.ok_or_else(|| refusal(
        CommercialRefusalCode::UnresolvedRelationship,
        "No explicit customer account resolves this request.",
    ))
}

/// Resolves a commercial context from verified actor claims plus fresh
/// membership/grant rows. No seller is ever inferred from e-mail or from a
/// client-supplied organization id.
pub fn resolve_commercial_context(
    conn: &mut PgConnection,
    request: &CommercialRequest<'_>,
) -> Result<CommercialContext, CommercialRefusal> {
    let installation_id = request.installation_id;
    let op = request.operation;
    let is_public = op == CommercialOperation::ReadPublic;
    if !is_public && !request.platform_admin && request.actor_user_id.is_none() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "Authentication is required before resolving commercial scope.",
        ));
    }

    let account_row = match request.target_customer_account_id {
        Some(id) => load_account(conn, installation_id, id)?,
        None => None,
    };
    let requested_provider_id = match request.target_provider_id {
        Some(id) => Some(id),
        None => account_row.as_ref().map(|a| a.provider_id),
    };
    let Some(provider_id) = requested_provider_id else {
        if is_public {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::UnresolvedRelationship,
                "No published seller projection exists for this request.",
            ));
        }
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No seller is explicitly bound to this commercial request.",
        ));
    };
    let Some(seller) = load_provider(conn, installation_id, provider_id)? else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::SellerMismatch,
            "The requested seller is not registered in this installation.",
        ));
    };

    let mut actor = CommercialActor {
        user_id: request.actor_user_id,
        installation_id,
        kind: ActorKind::EndUser,
        provider_id: None,
        grant_active: false,
        customer_org_id: None,
        customer_branch_id: None,
    };

    let mut account_identity: Option<CustomerAccountIdentity> = None;

    if request.platform_admin {
        actor.kind = ActorKind::PlatformAdmin;
        if op.requires_customer_account() || request.target_customer_account_id.is_some() {
            let (_, identity) = resolve_customer_identity(
                conn, installation_id, seller.id, require_account(account_row)?,
                request.target_customer_branch_id, request.target_service_scope, None,
            )?;
            actor.customer_org_id = Some(identity.customer_org_id);
            actor.customer_branch_id = Some(identity.customer_branch_id);
            account_identity = Some(identity);
        }
    } else if let Some(user_id) = request.actor_user_id {
        let provider_role = if request.target_provider_id.is_some()
            && !op.requires_customer_account()
        {
            active_grant_role(conn, installation_id, seller.id, user_id)?
        } else {
            None
        };

        if provider_role.is_some() {
            actor.kind = ActorKind::ProviderStaff;
            actor.provider_id = Some(seller.id);
            actor.grant_active = true;
        } else if op.requires_customer_account() || request.target_customer_account_id.is_some() {
            let (role, identity) = resolve_customer_identity(
                conn, installation_id, seller.id, require_account(account_row)?,
                request.target_customer_branch_id, request.target_service_scope, Some(user_id),
            )?;
            actor.kind = if role.as_deref().is_some_and(membership_is_admin) {
                ActorKind::CustomerAdmin
            } else {
                ActorKind::EndUser
            };
            actor.customer_org_id = Some(identity.customer_org_id);
            actor.customer_branch_id = Some(identity.customer_branch_id);
            account_identity = Some(identity);
        } else if request.target_provider_id.is_some() {
            return Err(forbidden("No active delegated grant for this provider."));
        } else {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::UnresolvedRelationship,
                "The request does not identify a seller or customer account.",
            ));
        }
    }

    let customer_org_id = account_identity.as_ref().map(|a| a.customer_org_id);
    let customer_branch_id = account_identity.as_ref().map(|a| a.customer_branch_id);
    let relationship_id = account_identity.as_ref().map(|a| a.relationship_id);
    let enabled = multi_seller_enabled(conn, installation_id)?;

    let ctx = CommercialContext {
        installation_id,
        seller_org_id: seller.operating_org_id,
        seller_branch_id: seller.commercial_branch_id,
        seller,
        customer_account: account_identity,
        customer_org_id,
        customer_branch_id,
        relationship_id,
        actor,
        operation: op,
        multi_seller_enabled: enabled,
    };
    authorize_operation(&ctx, op)?;
    Ok(ctx)
}

/// Returns true when the installation has more than one active provider.
pub fn has_multiple_active_sellers(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<bool, CommercialRefusal> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_providers \
          WHERE installation_id = $1 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<CountRow>(conn)
    .map(|row| row.count > 1)
    .map_err(|e| CommercialRefusal::new(CommercialRefusalCode::InvalidInput, format!("active seller count: {e}")))
}

