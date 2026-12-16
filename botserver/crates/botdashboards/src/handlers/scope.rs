//! Tenant scope for dashboard and data-source CRUD (#3631).
//!
//! Dashboards and data sources used to be resolved by id alone (and listed
//! from the default branch), so any authenticated user could read, rewrite or
//! delete another tenant's rows. Every query and mutation is now scoped to the
//! caller's verified branch. A row outside that branch answers the same `404`
//! as a missing id, so its existence never leaks.

use axum::http::HeaderMap;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::tenant::{branch_from_request, org_from_request};
use diesel::prelude::*;
use uuid::Uuid;

use crate::error::DashboardsError;
use crate::schema::dashboards;

/// Tenant identity of the caller, resolved from verified credentials only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CallerScope {
    /// Caller's workspace branch; nil when the credential carries no tenant.
    pub(crate) branch_id: Uuid,
    /// Owning organization, used when a row records an org but no branch.
    pub(crate) org_id: Uuid,
    /// Platform admin or the single-user desktop principal: no tenant filter.
    pub(crate) sees_all: bool,
}

impl CallerScope {
    /// Resolves the scope from the verified claims/session and the directory.
    pub(crate) fn resolve(
        conn: &mut PgConnection,
        headers: &HeaderMap,
        user: &AuthenticatedUser,
    ) -> Self {
        let local = user
            .metadata
            .get("desktop_local")
            .is_some_and(|value| value == "true");
        Self {
            branch_id: branch_from_request(headers, conn).unwrap_or_else(Uuid::nil),
            org_id: org_from_request(headers)
                .or(user.organization_id)
                .unwrap_or_else(Uuid::nil),
            sees_all: user.is_super_admin() || local,
        }
    }

    /// A row belongs to the caller's tenant when the branch agrees.
    pub(crate) fn allows(&self, row_branch: Uuid) -> bool {
        if self.sees_all {
            return true;
        }
        !self.branch_id.is_nil() && !row_branch.is_nil() && self.branch_id == row_branch
    }

    /// True when the caller may read or hold tenant rows. A credential with no
    /// verified tenant fails closed, so nothing falls back to the nil sentinel.
    pub(crate) fn has_tenant(&self) -> bool {
        self.sees_all || !self.branch_id.is_nil()
    }

    /// Branch recorded on a row this caller creates.
    pub(crate) fn write_branch(&self) -> Uuid {
        self.branch_id
    }
}

/// Loads `dashboard_id` and fails closed with `404` when the caller's tenant
/// does not own it. Used by the widget handlers, which only know the parent id.
pub(crate) fn authorize_dashboard(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    dashboard_id: Uuid,
) -> Result<(), DashboardsError> {
    let scope = CallerScope::resolve(conn, headers, user);
    let branch: Option<Uuid> = dashboards::table
        .filter(dashboards::id.eq(dashboard_id))
        .select(dashboards::branch_id)
        .first(conn)
        .optional()
        .map_err(|error| DashboardsError::Database(error.to_string()))?;
    match branch {
        Some(branch) if scope.allows(branch) => Ok(()),
        _ => Err(DashboardsError::NotFound("Dashboard not found".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(branch: Uuid) -> CallerScope {
        CallerScope {
            branch_id: branch,
            org_id: Uuid::new_v4(),
            sees_all: false,
        }
    }

    #[test]
    fn a_dashboard_of_the_same_branch_is_visible() {
        let branch = Uuid::new_v4();
        assert!(scope(branch).allows(branch));
    }

    #[test]
    fn a_dashboard_of_another_tenant_is_denied() {
        let caller = scope(Uuid::new_v4());
        assert!(!caller.allows(Uuid::new_v4()));
    }

    #[test]
    fn an_unresolved_tenant_sees_nothing() {
        let caller = scope(Uuid::nil());
        assert!(!caller.allows(Uuid::new_v4()));
        assert!(!caller.allows(Uuid::nil()));
    }

    #[test]
    fn a_platform_admin_or_desktop_owner_sees_every_branch() {
        let mut caller = scope(Uuid::nil());
        caller.sees_all = true;
        assert!(caller.allows(Uuid::new_v4()));
        assert!(caller.allows(Uuid::nil()));
    }

    #[test]
    fn only_a_resolved_tenant_may_hold_rows() {
        assert!(!scope(Uuid::nil()).has_tenant());
        assert!(scope(Uuid::new_v4()).has_tenant());
    }

    #[test]
    fn a_platform_admin_may_hold_rows_without_a_branch() {
        let mut caller = scope(Uuid::nil());
        caller.sees_all = true;
        assert!(caller.has_tenant());
    }

    #[test]
    fn created_rows_are_filed_under_the_caller_branch() {
        let branch = Uuid::new_v4();
        assert_eq!(scope(branch).write_branch(), branch);
    }
}
