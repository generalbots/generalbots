//! Authentication, destination and capability resolution for bot creation.

use super::service_db::{default_workspace, find_branch, find_seller, find_workspace, resolve_capability, BranchInfo};
use super::types::*;
use crate::SaasService;
use axum::http::HeaderMap;
use diesel::prelude::*;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub(super) struct Scope {
    pub seller: SellerSummary,
    pub org: OrganizationSummary,
    pub branch: BranchInfo,
    pub workspace: WorkspaceSummary,
    pub capability: CreationCapability,
    pub requested_by: Option<Uuid>,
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

    let (branch, workspace) = match requested_workspace {
        Some(workspace_id) => {
            let workspace = find_workspace(conn, workspace_id)?
                .ok_or(BotCreateError::ForbiddenDestination)?;
            match verified.branch_id {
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
            let branch_id = verified.branch_id.ok_or(BotCreateError::MissingWorkspace)?;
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
