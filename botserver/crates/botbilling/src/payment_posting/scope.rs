//! #4384 authenticated scope and posting-permission resolution.
//!
//! This runs before any invoice, payment or credit row is read so a request
//! from an unauthenticated, ambiguous or unauthorized owner fails closed with
//! no financial side effects. Anonymous local/desktop callers keep the
//! existing default-bot workflow.

use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use uuid::Uuid;

use crate::scope::{branch_from_claim, email_from_jwt, email_from_session};
use crate::{get_bot_context, scope_for_branch, DbPool, GetDefaultBotFn};

use super::PostingError;

#[derive(Debug, Clone)]
pub struct PostingContext {
    pub branch_id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub actor: String,
    pub local: bool,
}

#[derive(diesel::QueryableByName)]
struct BranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct UserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

#[derive(diesel::QueryableByName)]
struct GroupRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

fn posting_role_allowed(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    [
        "admin",
        "owner",
        "finance",
        "billing",
        "accountant",
        "controller",
        "treasurer",
        "manager",
    ]
    .iter()
    .any(|role| lower.contains(role))
}

fn check_posting_permission(
    conn: &mut PgConnection,
    email: Option<&str>,
    actor: &str,
) -> Result<(), PostingError> {
    let lower_actor = actor.trim().to_ascii_lowercase();
    if lower_actor.starts_with("guest_") || lower_actor.ends_with("@anonymous.local") {
        return Err(PostingError::api(
            StatusCode::FORBIDDEN,
            "guest identities cannot post billing payments",
        ));
    }
    let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let user: Option<UserRow> = diesel::sql_query(
        "SELECT id, is_admin FROM users \
         WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .get_result(conn)
    .optional()?;
    let Some(user) = user else {
        return Ok(());
    };
    if user.is_admin {
        return Ok(());
    }
    let groups: Vec<GroupRow> = diesel::sql_query(
        "SELECT g.name FROM rbac_user_groups ug \
         JOIN rbac_groups g ON g.id = ug.group_id \
         WHERE ug.user_id = $1 AND g.is_active = true",
    )
    .bind::<diesel::sql_types::Uuid, _>(user.id)
    .load(conn)?;
    if groups.is_empty() || groups.iter().any(|group| posting_role_allowed(&group.name)) {
        return Ok(());
    }
    Err(PostingError::api(
        StatusCode::FORBIDDEN,
        "the caller does not have permission to post billing payments",
    ))
}

fn branch_by_email(conn: &mut PgConnection, email: &str) -> Result<Uuid, PostingError> {
    let contacts: Vec<BranchRow> = diesel::sql_query(
        "SELECT DISTINCT branch_id AS id FROM xrm_contacts WHERE lower(email) = lower($1)",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .load(conn)?;
    if contacts.len() > 1 {
        return Err(PostingError::conflict(
            "ambiguous workspace owner for billing payment posting",
        ));
    }
    if let Some(row) = contacts.into_iter().next() {
        if row.id.is_nil() {
            return Err(PostingError::conflict(
                "ambiguous workspace owner for billing payment posting",
            ));
        }
        return Ok(row.id);
    }
    let memberships: Vec<BranchRow> = diesel::sql_query(
        "SELECT DISTINCT b.id FROM users u \
         JOIN user_organizations uo ON uo.user_id = u.id \
         JOIN branches b ON b.org_id = uo.org_id \
         WHERE lower(u.email) = lower($1) AND u.is_active = true AND b.is_active = true",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .load(conn)?;
    if memberships.len() > 1 {
        return Err(PostingError::conflict(
            "ambiguous workspace owner for billing payment posting",
        ));
    }
    if let Some(row) = memberships.into_iter().next() {
        if row.id.is_nil() {
            return Err(PostingError::conflict(
                "ambiguous workspace owner for billing payment posting",
            ));
        }
        return Ok(row.id);
    }
    Err(PostingError::api(
        StatusCode::FORBIDDEN,
        "billing payment posting requires a verified workspace scope",
    ))
}

pub fn resolve_posting_context(
    headers: &HeaderMap,
    conn: &mut PgConnection,
    pool: &DbPool,
    get_default_bot: &Option<GetDefaultBotFn>,
) -> Result<PostingContext, PostingError> {
    let has_credential = botsecurity_core::scope::credential_token(headers).is_some();
    if !has_credential {
        let branch_id = get_bot_context(pool, get_default_bot);
        let (_org, bot_id) = scope_for_branch(conn, branch_id);
        return Ok(PostingContext {
            branch_id,
            org_id: branch_id,
            bot_id,
            actor: "local-user".to_string(),
            local: true,
        });
    }
    let email = email_from_jwt(headers).or_else(|| email_from_session(headers));
    let actor = email
        .clone()
        .or_else(|| botsecurity_core::tenant::user_id_from_claims(headers))
        .unwrap_or_else(|| "authenticated".to_string());
    check_posting_permission(conn, email.as_deref(), &actor)?;
    let branch_id = if let Some(claim) = branch_from_claim(headers) {
        if claim.is_nil() {
            return Err(PostingError::conflict(
                "ambiguous workspace owner for billing payment posting",
            ));
        }
        claim
    } else {
        let Some(email) = email.as_deref() else {
            return Err(PostingError::api(
                StatusCode::FORBIDDEN,
                "billing payment posting requires a verified workspace scope",
            ));
        };
        branch_by_email(conn, email)?
    };
    let (_org, bot_id) = scope_for_branch(conn, branch_id);
    Ok(PostingContext {
        branch_id,
        org_id: branch_id,
        bot_id,
        actor,
        local: false,
    })
}
