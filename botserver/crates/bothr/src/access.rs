//! The outer server middleware authenticates the caller and resolves directory
//! roles. HR must also authorize each action before a handler opens the DB.
use axum::{
    extract::Request,
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};
use botsecurity_auth::{AuthenticatedUser, Permission};

/// Directory visibility alone never grants access to payroll, applicant
/// records, attendance or reviews. Anything unrecognized is admin only.
fn directory_permissions(admin: bool, has: &impl Fn(&Permission) -> bool) -> bool {
    admin
        || has(&Permission::ManageUsers)
        || has(&Permission::SecurityCanManageUsers)
        || has(&Permission::AdministrationCanManageMembers)
        || has(&Permission::PeopleCanViewDirectory)
        || has(&Permission::AdministrationCanViewMembers)
}

pub(crate) fn can_view_directory(user: &AuthenticatedUser) -> bool {
    user.is_authenticated()
        && directory_permissions(user.is_admin(), &|permission| user.has_permission(permission))
}

fn allows(method: &Method, path: &str, admin: bool, has: impl Fn(&Permission) -> bool) -> bool {
    if admin || has(&Permission::Admin) {
        return true;
    }
    let employee_list = path == "/api/hr/employees";
    let employee_detail = path
        .strip_prefix("/api/hr/employees/")
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok());
    let directory = directory_permissions(false, &has);
    if employee_list && (method == Method::GET || method == Method::HEAD) {
        return directory;
    }
    if employee_detail && (method == Method::GET || method == Method::HEAD) {
        return directory;
    }
    let manage_users = directory_permissions(false, &|permission| {
        matches!(
            permission,
            &Permission::ManageUsers
                | &Permission::SecurityCanManageUsers
                | &Permission::AdministrationCanManageMembers
        ) && has(permission)
    });
    manage_users
        && ((employee_list && method == Method::POST) || (employee_detail && method == Method::PUT))
}

fn authorize(
    user: Option<&AuthenticatedUser>,
    method: &Method,
    path: &str,
) -> Result<(), StatusCode> {
    let principal = user
        .filter(|u| u.is_authenticated())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if allows(method, path, principal.is_admin(), |perm| {
        principal.has_permission(perm)
    }) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

pub(crate) async fn require_hr_access(
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    authorize(
        request.extensions().get::<AuthenticatedUser>(),
        request.method(),
        request.uri().path(),
    )?;
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;
    use botsecurity_auth::Role;
    use uuid::Uuid;

    #[test]
    fn no_session_and_no_workspace_fail_closed() {
        assert_eq!(
            authorize(None, &Method::GET, "/api/hr/employees"),
            Err(StatusCode::UNAUTHORIZED)
        );
        let guest = AuthenticatedUser::anonymous();
        assert_eq!(
            authorize(Some(&guest), &Method::GET, "/api/hr/employees"),
            Err(StatusCode::UNAUTHORIZED)
        );
        assert_eq!(crate::handlers::resolve_branch(&HeaderMap::new()), Uuid::nil());
    }

    #[test]
    fn hr_administration_requires_privileged_identity() {
        let identity = AuthenticatedUser::new(Uuid::new_v4(), "test".into());
        for (method, path) in [
            (Method::GET, "/api/hr/employees"),
            (Method::POST, "/api/hr/employees"),
            (Method::GET, "/api/hr/candidates"),
            (Method::GET, "/api/hr/candidates/reviews"),
            (Method::POST, "/api/hr/candidates/67baddff-2f4a-4d7a-b331-6fc7018e0965"),
            (Method::GET, "/api/hr/payroll"),
            (Method::POST, "/api/hr/payroll/run"),
            (Method::GET, "/api/hr/attendance"),
            (Method::GET, "/api/hr/performance"),
            (Method::POST, "/api/hr/review-cycles"),
            (Method::POST, "/api/hr/recruitment"),
            (Method::GET, "/api/hr/onboarding"),
            (Method::POST, "/api/hr/onboarding"),
            (Method::PUT, "/api/hr/onboarding/00000000-0000-0000-0000-000000000001"),
            (Method::GET, "/api/hr/time-off"),
            (Method::POST, "/api/hr/time-off"),
            (Method::GET, "/api/hr/recruitment/00000000-0000-0000-0000-000000000001/applications"),
            (Method::POST, "/api/hr/recruitment/00000000-0000-0000-0000-000000000001/applications/00000000-0000-0000-0000-000000000002/stage"),
        ] {
            for role in [Role::User, Role::Moderator, Role::BotOwner, Role::Service] {
                let principal = identity.clone().with_role(role);
                assert_eq!(
                    authorize(Some(&principal), &method, path),
                    Err(StatusCode::FORBIDDEN)
                );
            }
            for role in [Role::Admin, Role::SuperAdmin] {
                let principal = identity.clone().with_role(role);
                assert!(authorize(Some(&principal), &method, path).is_ok());
            }
        }
    }

    #[test]
    fn directory_and_user_permissions_are_narrow() {
        let directory = |p: &Permission| p == &Permission::PeopleCanViewDirectory;
        assert!(allows(&Method::GET, "/api/hr/employees", false, directory));
        let detail = format!("/api/hr/employees/{}", Uuid::new_v4());
        assert!(allows(&Method::GET, &detail, false, directory));
        assert!(allows(&Method::HEAD, &detail, false, directory));
        assert!(!allows(
            &Method::POST,
            "/api/hr/employees",
            false,
            directory
        ));
        assert!(!allows(
            &Method::GET,
            "/api/hr/candidates",
            false,
            directory
        ));
        let manager = |p: &Permission| p == &Permission::SecurityCanManageUsers;
        assert!(allows(&Method::POST, "/api/hr/employees", false, manager));
        assert!(allows(&Method::PUT, &detail, false, manager));
        assert!(!allows(
            &Method::PUT,
            "/api/hr/employees/new-route",
            false,
            manager
        ));
        assert!(!allows(&Method::GET, "/api/hr/payroll", false, manager));
        assert!(!allows(&Method::GET, "/api/hr/candidates", false, manager));
    }
}
