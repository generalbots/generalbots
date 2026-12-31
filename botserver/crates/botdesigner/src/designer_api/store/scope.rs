//! Designer store scope resolution and shared failure type (#4737).

use axum::http::HeaderMap;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::OptionalExtension;
use uuid::Uuid;

use super::super::fixture;
use super::super::types::ValidationResult;
use crate::DesignerState;

#[derive(Debug, Clone)]
pub struct StoreFailure {
    pub code: &'static str,
    pub detail: Option<String>,
    pub validation: Option<ValidationResult>,
}

impl StoreFailure {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
            validation: None,
        }
    }

    pub fn code_only(code: &'static str) -> Self {
        Self {
            code,
            detail: None,
            validation: None,
        }
    }

    pub fn with_validation(validation: ValidationResult) -> Self {
        Self {
            code: "validation_failed",
            detail: None,
            validation: Some(validation),
        }
    }
}

pub type StoreResult<T> = Result<T, StoreFailure>;

#[derive(Debug, Clone, Copy)]
pub struct DesignerScope {
    pub bot_id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
}

#[derive(QueryableByName)]
struct BotScopeRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

pub fn resolve_scope(
    _state: &DesignerState,
    conn: &mut PgConnection,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> StoreResult<DesignerScope> {
    if !user.is_authenticated() {
        return Err(StoreFailure::code_only("unauthorized"));
    }
    let org_id = user
        .organization_id
        .filter(|id| !id.is_nil())
        .ok_or_else(|| StoreFailure::code_only("scope_required"))?;
    let branch_id = botsecurity_core::scope::branch_from_jwt(headers, conn)
        .filter(|id| !id.is_nil())
        .ok_or_else(|| StoreFailure::code_only("scope_required"))?;
    #[derive(QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = SqlUuid)]
        org_id: Uuid,
    }
    let branch_org =
        diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 AND is_active = TRUE")
            .bind::<SqlUuid, _>(branch_id)
            .get_result::<OrgRow>(conn)
            .map_err(|_| StoreFailure::code_only("scope_required"))?
            .org_id;
    if branch_org != org_id {
        return Err(StoreFailure::code_only("forbidden"));
    }
    let requested = user.current_bot_id.filter(|id| !id.is_nil());
    let requested_row = if let Some(id) = requested {
        diesel::sql_query("SELECT id, branch_id FROM bots WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND is_active = TRUE")
            .bind::<SqlUuid, _>(id).bind::<SqlUuid, _>(org_id).bind::<SqlUuid, _>(branch_id)
            .get_result::<BotScopeRow>(conn).optional().ok().flatten()
    } else {
        None
    };
    let row = match requested_row {
        Some(row) => row,
        None => diesel::sql_query("SELECT id, branch_id FROM bots WHERE org_id = $1 AND branch_id = $2 AND is_active = TRUE AND is_default_for_branch = TRUE ORDER BY created_at LIMIT 1")
            .bind::<SqlUuid, _>(org_id).bind::<SqlUuid, _>(branch_id)
            .get_result::<BotScopeRow>(conn).optional()
            .map_err(|_| StoreFailure::code_only("scope_required"))?
            .ok_or_else(|| StoreFailure::code_only("scope_required"))?,
    };
    Ok(DesignerScope {
        bot_id: row.id,
        org_id,
        branch_id,
    })
}

pub fn ensure_sample_fixture(
    state: &DesignerState,
    conn: &mut PgConnection,
    scope: &DesignerScope,
) {
    if scope.branch_id != fixture::SAMPLE_BRANCH_ID {
        return;
    }
    match fixture::seed_fixture_for_state(state, conn, scope) {
        Ok(report) => log::debug!(
            "Designer sample fixture ready: {} dialogs inserted, {} changes inserted",
            report.dialogs_inserted,
            report.changes_inserted
        ),
        Err(error) => log::warn!("Designer sample fixture skipped: {error}"),
    }
}

pub fn bot_id_text(scope: &DesignerScope) -> String {
    // designer_dialogs.bot_id is a legacy TEXT workspace key; it stores the
    // branch UUID (not the actual bots.id) for branch isolation.
    scope.branch_id.to_string()
}
