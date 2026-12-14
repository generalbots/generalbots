//! Owner and tenant authorization for goal runs (#3632).
//!
//! The HTTP handlers used to resolve the caller and then discard it, so the run
//! UUID was the only thing protecting pause/resume/stop/tick/status/checkpoints
//! and schedule rebinding. A caller who learned (or guessed) another tenant's
//! run id controlled it.
//!
//! A run is visible to:
//! * its creator (`goal_runs.user_id`),
//! * the owner of its objective or key result, and
//! * any member of the objective's branch or organization.
//!
//! Everything else answers `404`, the same body a missing id produces, so the
//! run's existence never leaks. Creation validates the objective and key result
//! against the same scope before writing.

use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use uuid::Uuid;

use super::types::{api_error, api_error_db, user_from_headers, ApiError};

/// Caller identity used for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CallerScope {
    pub user: Uuid,
    pub org: Option<Uuid>,
    pub branch: Option<Uuid>,
}

/// Tenant and owners of one run, read with the run row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RunScope {
    pub run_owner: Uuid,
    pub objective_owner: Uuid,
    pub key_result_owner: Option<Uuid>,
    pub org: Uuid,
    pub branch: Uuid,
}

/// Tenant and owner of an objective or key result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RecordScope {
    pub owner: Uuid,
    pub org: Uuid,
    pub branch: Uuid,
}

/// Whether `caller` belongs to the owning person or tenant of `record`.
#[must_use]
pub(super) fn record_allows(record: RecordScope, caller: CallerScope) -> bool {
    if record.owner == caller.user {
        return true;
    }
    if !record.branch.is_nil() && caller.branch == Some(record.branch) {
        return true;
    }
    !record.org.is_nil() && caller.org == Some(record.org)
}

/// The rule for one run. Pure so it is testable without a database.
#[must_use]
pub(super) fn run_allows(run: RunScope, caller: CallerScope) -> bool {
    if run.run_owner == caller.user {
        return true;
    }
    let objective = RecordScope {
        owner: run.objective_owner,
        org: run.org,
        branch: run.branch,
    };
    if record_allows(objective, caller) {
        return true;
    }
    if let Some(owner) = run.key_result_owner {
        let key_result = RecordScope {
            owner,
            org: run.org,
            branch: run.branch,
        };
        if record_allows(key_result, caller) {
            return true;
        }
    }
    false
}

/// Resolves the caller from verified headers/session.
pub(super) fn caller_scope(
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<CallerScope, ApiError> {
    Ok(CallerScope {
        user: user_from_headers(headers)?,
        org: botcore::shared::tenant::org_from_request(headers),
        branch: botcore::shared::tenant::branch_from_request(headers, conn),
    })
}

fn missing(locale: &botcore::i18n::Locale) -> ApiError {
    api_error(locale, StatusCode::NOT_FOUND, "error-goal-run-not-found")
}

/// Reads the tenant/owners of one run. `None` means the id does not exist.
pub(super) fn load_run_scope(
    conn: &mut PgConnection,
    id: &str,
) -> Result<Option<RunScope>, diesel::result::Error> {
    #[derive(Debug, diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        run_owner: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        objective_owner: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        key_result_owner: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch: Uuid,
    }
    diesel::sql_query(
        "SELECT r.user_id AS run_owner, o.owner_id AS objective_owner, \
                k.owner_id AS key_result_owner, o.org_id AS org, o.branch_id AS branch \
           FROM goal_runs r JOIN okr_objectives o ON o.id = r.objective_id \
           LEFT JOIN okr_key_results k ON k.id = r.key_result_id \
          WHERE r.id = $1::uuid",
    )
    .bind::<diesel::sql_types::Text, _>(id)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| {
        row.map(|row| RunScope {
            run_owner: row.run_owner,
            objective_owner: row.objective_owner,
            key_result_owner: row.key_result_owner,
            org: row.org,
            branch: row.branch,
        })
    })
}

/// Authorizes one run, answering `404` for a foreign run exactly like a
/// missing one. Returns the caller scope for callers that need it afterwards.
pub(super) fn authorize_run(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    id: &str,
    locale: &botcore::i18n::Locale,
) -> Result<CallerScope, ApiError> {
    let caller = caller_scope(headers, conn)?;
    let scope = load_run_scope(conn, id)
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
        .ok_or_else(|| missing(locale))?;
    if run_allows(scope, caller) {
        Ok(caller)
    } else {
        Err(missing(locale))
    }
}

fn load_objective_scope(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<RecordScope>, diesel::result::Error> {
    #[derive(Debug, diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        owner: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch: Uuid,
    }
    diesel::sql_query(
        "SELECT owner_id AS owner, org_id AS org, branch_id AS branch \
                       FROM okr_objectives WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| {
        row.map(|row| RecordScope {
            owner: row.owner,
            org: row.org,
            branch: row.branch,
        })
    })
}

/// Authorizes the objective a new run targets, answering `404` for an unknown
/// or foreign objective.
pub(super) fn authorize_objective(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    objective: Uuid,
    locale: &botcore::i18n::Locale,
) -> Result<CallerScope, ApiError> {
    let caller = caller_scope(headers, conn)?;
    let scope = load_objective_scope(conn, objective)
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
        .ok_or_else(|| missing(locale))?;
    if record_allows(scope, caller) {
        Ok(caller)
    } else {
        Err(missing(locale))
    }
}

/// Scope of a key result plus the objective it belongs to. `None` means the id
/// does not exist; the caller decides which error to surface.
pub(super) fn load_key_result_scope(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<(Uuid, RecordScope)>, diesel::result::Error> {
    #[derive(Debug, diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        objective_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        owner: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch: Uuid,
    }
    diesel::sql_query(
        "SELECT objective_id, owner_id AS owner, org_id AS org, branch_id AS branch \
           FROM okr_key_results WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| {
        row.map(|row| {
            (
                row.objective_id,
                RecordScope {
                    owner: row.owner,
                    org: row.org,
                    branch: row.branch,
                },
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caller(user: Uuid, org: Uuid, branch: Uuid) -> CallerScope {
        CallerScope {
            user,
            org: Some(org),
            branch: Some(branch),
        }
    }

    fn run(owner: Uuid, objective_owner: Uuid, org: Uuid, branch: Uuid) -> RunScope {
        RunScope {
            run_owner: owner,
            objective_owner,
            key_result_owner: None,
            org,
            branch,
        }
    }

    #[test]
    fn the_creator_controls_its_own_run() {
        let user = Uuid::new_v4();
        let scope = run(user, Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        assert!(run_allows(
            scope,
            CallerScope {
                user,
                org: None,
                branch: None
            }
        ));
    }

    #[test]
    fn a_member_of_the_same_branch_or_organization_is_allowed() {
        let org = Uuid::new_v4();
        let branch = Uuid::new_v4();
        let scope = run(Uuid::new_v4(), Uuid::new_v4(), org, branch);
        assert!(run_allows(scope, caller(Uuid::new_v4(), org, branch)));
        // Same organization, sibling workspace.
        assert!(run_allows(
            scope,
            caller(Uuid::new_v4(), org, Uuid::new_v4())
        ));
    }

    #[test]
    fn another_tenant_cannot_control_the_run() {
        let scope = run(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        let other = caller(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        assert!(!run_allows(scope, other));
    }

    #[test]
    fn a_caller_without_a_tenant_is_denied_a_foreign_run() {
        let scope = run(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        assert!(!run_allows(
            scope,
            CallerScope {
                user: Uuid::new_v4(),
                org: None,
                branch: None
            }
        ));
    }

    #[test]
    fn the_key_result_owner_may_control_the_run() {
        let owner = Uuid::new_v4();
        let mut scope = run(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        scope.key_result_owner = Some(owner);
        assert!(run_allows(
            scope,
            CallerScope {
                user: owner,
                org: None,
                branch: None
            }
        ));
    }
}
