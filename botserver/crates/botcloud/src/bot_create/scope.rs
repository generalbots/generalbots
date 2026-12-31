//! Authentication, destination and capability resolution for bot creation.

use super::service_db::{default_workspace, find_branch, find_seller, find_workspace, resolve_capability, BranchInfo};
use super::types::*;
use crate::SaasService;
use axum::http::HeaderMap;
use diesel::prelude::*;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct Scope {
    pub seller: SellerSummary,
    pub org: OrganizationSummary,
    pub branch: BranchInfo,
    pub workspace: WorkspaceSummary,
    pub capability: CreationCapability,
    pub requested_by: Option<Uuid>,
    actor_email: Option<String>,
}

impl Scope {
    /// A request can wait on another job or a cleanup before it is admitted.
    /// Read the current grant after the locks, including on the retry path.
    pub(super) fn recheck_creation_grant(&self, conn: &mut PgConnection) -> Result<(), BotCreateError> {
        let email = self.actor_email.as_deref();
        let platform_admin = match email {
            Some(email) => botsecurity_auth::platform_admin::is_platform_admin_for_email(conn, email)
                .map_err(|error| maps_internal("platform admin", error))?,
            None => false,
        };
        let current = resolve_capability(conn, email, self.org.id, self.branch.id, platform_admin)?;
        if !current.can_create {
            return Err(BotCreateError::OwnerRequired { role: current.role });
        }
        Ok(())
    }
}

pub(super) fn maps_internal(message: &str, error: String) -> BotCreateError {
    tracing::error!("bot_create: {message}: {error}");
    BotCreateError::Internal
}

async fn verify_claims(
    service: &SaasService,
    headers: &HeaderMap,
) -> Result<botsecurity::botsecurity_core::verified_jwt::VerifiedJwt, BotCreateError> {
    let token = botsecurity::botsecurity_core::verified_jwt::bearer_token(headers)
        .ok_or(BotCreateError::Unauthorized)?;
    let verified = botsecurity::botsecurity_core::verified_jwt::verify_hs256_jwt(
        token,
        &service.config.jwt_secret,
    )
    .map_err(|_| BotCreateError::Unauthorized)?;
    if let Some(jti) = verified.jti.as_deref() {
        if botsecurity_auth::jwt::revocation::global_blacklist()
            .contains(jti)
            .await
        {
            return Err(BotCreateError::Unauthorized);
        }
    }
    Ok(verified)
}

pub(super) async fn resolve_scope(
    service: &SaasService,
    headers: &HeaderMap,
    conn: &mut PgConnection,
    requested_workspace: Option<Uuid>,
) -> Result<Scope, BotCreateError> {
    let verified = verify_claims(service, headers).await?;
    let platform_admin = match verified.email.as_deref() {
        Some(email) => botsecurity_auth::platform_admin::is_platform_admin_for_email(conn, email)
            .map_err(|error| maps_internal("platform admin", error))?,
        None => false,
    };

    // Suite sessions have an organization but no branch. Restrict both
    // dashboard lookup paths to that organization before choosing a branch.
    let branch_id = match (verified.branch_id, verified.org_id) {
        (None, Some(org)) => session_branch(
            conn,
            org,
            Uuid::parse_str(&verified.sub).ok(),
            verified.email.as_deref(),
        )?,
        (branch, _) => branch,
    };
    let (branch, workspace) = match requested_workspace {
        Some(workspace_id) => {
            let workspace = find_workspace(conn, workspace_id)?
                .ok_or(BotCreateError::ForbiddenDestination)?;
            match branch_id {
                Some(claim_branch) if claim_branch != workspace.branch.id && !platform_admin => {
                    return Err(BotCreateError::ForbiddenDestination);
                }
                None if !platform_admin => return Err(BotCreateError::MissingWorkspace),
                _ => {}
            }
            let summary = WorkspaceSummary {
                id: Some(workspace.id),
                name: workspace.name.clone(),
                branch_id: workspace.branch.id,
            };
            (workspace.branch, summary)
        }
        None => {
            let branch_id = branch_id.ok_or(BotCreateError::MissingWorkspace)?;
            let branch = find_branch(conn, branch_id)?
                .ok_or(BotCreateError::ForbiddenDestination)?;
            let summary = match default_workspace(conn, branch.id)? {
                Some((id, name)) => WorkspaceSummary {
                    id: Some(id),
                    name,
                    branch_id: branch.id,
                },
                None => WorkspaceSummary {
                    id: None,
                    name: branch.name.clone(),
                    branch_id: branch.id,
                },
            };
            (branch, summary)
        }
    };

    if verified.branch_id.is_none() && !platform_admin
        && !matches_session_branch(verified.org_id, branch.org_id, branch_id, branch.id)
    {
        return Err(BotCreateError::ForbiddenDestination);
    }

    let capability = resolve_capability(
        conn,
        verified.email.as_deref(),
        branch.org_id,
        branch.id,
        platform_admin,
    )?;
    let seller = find_seller(conn)?;
    Ok(Scope {
        seller,
        org: OrganizationSummary {
            id: branch.org_id,
            name: branch.org_name.clone(),
            slug: branch.org_slug.clone(),
        },
        branch,
        workspace,
        capability,
        requested_by: Uuid::parse_str(&verified.sub).ok(),
        actor_email: verified.email,
    })
}

pub(super) fn open_url_for(
    conn: &mut PgConnection,
    branch_id: Uuid,
    slug: &str,
) -> Option<String> {
    match crate::api::workspace_url_for_branch(conn, branch_id) {
        Some(base) => Some(format!("{}/chat/{}", base.trim_end_matches('/'), slug)),
        None => Some(format!("/chat/{slug}")),
    }
}

fn session_branch(
    conn: &mut PgConnection,
    org: Uuid,
    subject: Option<Uuid>,
    email: Option<&str>,
) -> Result<Option<Uuid>, BotCreateError> {
    use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }

    diesel::sql_query(
        "SELECT b.id FROM branches b
         LEFT JOIN xrm_contacts c ON c.branch_id = b.id AND c.email = $3 AND c.status = 'active'
         WHERE b.org_id = $1 AND (c.branch_id IS NOT NULL OR EXISTS (
             SELECT 1 FROM user_organizations uo
             WHERE uo.org_id = b.org_id AND uo.user_id = $2
         ))
         ORDER BY (c.branch_id IS NOT NULL) DESC, b.created_at, b.id LIMIT 1",
    )
    .bind::<SqlUuid, _>(org)
    .bind::<Nullable<SqlUuid>, _>(subject)
    .bind::<Nullable<Text>, _>(email)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|error| maps_internal("session branch", error.to_string()))
}

fn matches_session_branch(
    signed_org: Option<Uuid>,
    actual_org: Uuid,
    resolved_branch: Option<Uuid>,
    actual_branch: Uuid,
) -> bool {
    signed_org == Some(actual_org) && resolved_branch == Some(actual_branch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_destination_requires_both_organization_and_branch() {
        let org = Uuid::from_u128(1);
        let branch = Uuid::from_u128(2);
        assert!(matches_session_branch(Some(org), org, Some(branch), branch));
        assert!(!matches_session_branch(None, org, Some(branch), branch));
        assert!(!matches_session_branch(Some(org), org, None, branch));
        assert!(!matches_session_branch(Some(branch), org, Some(branch), branch));
        assert!(!matches_session_branch(Some(org), org, Some(org), branch));
    }
}
