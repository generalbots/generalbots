//! Interactive growth plans belong to the authenticated workspace, even when
//! the gateway was started with a different default bot.
use super::*;
use axum::http::HeaderMap;
use diesel::sql_types::{Bool, Uuid as SqlUuid};

#[derive(QueryableByName)]
struct Membership {
    #[diesel(sql_type = Bool)]
    allowed: bool,
}

pub(in crate::goals) async fn workspace(
    pool: &Arc<DbPool>,
    headers: HeaderMap,
    user: &AuthenticatedUser,
) -> Result<(Uuid, Uuid), GrowthPlanError> {
    let denied = || GrowthPlanError::forbidden("workspace_membership_required");
    let org = user
        .organization_id
        .filter(|id| !id.is_nil())
        .ok_or_else(denied)?;
    let actor = user.user_id;
    let pool = Arc::clone(pool);
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(GrowthPlanError::database)?;
        let branch = botsecurity_core::scope::branch_from_jwt(&headers, &mut conn)
            .filter(|id| !id.is_nil())
            .ok_or_else(denied)?;
        let membership = diesel::sql_query(
            "SELECT EXISTS (SELECT 1 FROM branches b \
             JOIN user_organizations u ON u.org_id = b.org_id \
             WHERE b.id = $1 AND b.org_id = $2 AND b.is_active AND u.user_id = $3) AS allowed",
        )
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(org)
        .bind::<SqlUuid, _>(actor)
        .get_result::<Membership>(&mut conn)
        .map_err(GrowthPlanError::database)?;
        if !membership.allowed {
            return Err(denied());
        }
        Ok((org, branch))
    })
    .await
    .map_err(GrowthPlanError::database)?
}
