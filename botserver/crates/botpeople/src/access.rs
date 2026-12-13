//! Mirror the directory's Admin/SuperAdmin write policy at the route layer.
//! Authorization depends only on the server's authenticated principal. Bulk
//! exports and leave details must not be exposed by general GET permissions.
use axum::{
    extract::Request,
    http::{HeaderValue, Method, StatusCode},
    middleware::Next,
    response::Response,
};
use botsecurity_auth::auth::AuthenticatedUser;

use crate::{api_error, locale_from_headers, ApiError};

fn requires_admin(method: &Method, path: &str) -> bool {
    !matches!(*method, Method::GET | Method::HEAD)
        || matches!(
            path,
            "/api/people/export"
                | "/api/people/export.csv"
                | "/api/people/export.zip"
                | "/api/people/time-off"
                | "/api/ui/people/time-off"
                | "/api/ui/people/new"
        )
}

fn check(
    user: Option<&AuthenticatedUser>,
    method: &Method,
    path: &str,
) -> Result<bool, StatusCode> {
    let user = user.filter(|user| user.is_authenticated()).ok_or(StatusCode::UNAUTHORIZED)?;
    if requires_admin(method, path) && !user.is_admin() {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(user.is_admin())
}

pub(super) async fn people_access(request: Request, next: Next) -> Result<Response, ApiError> {
    let admin = check(
        request.extensions().get::<AuthenticatedUser>(),
        request.method(),
        request.extensions().get::<axum::extract::MatchedPath>()
            .map_or_else(|| request.uri().path(), |matched| matched.as_str()),
    )
    .map_err(|status| api_error(&locale_from_headers(request.headers()), status, "auth-error-unauthorized"))?;
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        "x-people-manage",
        HeaderValue::from_static(if admin { "true" } else { "false" }),
    );
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_auth::auth::Role;

    #[test]
    fn only_authenticated_admins_can_mutate_or_download() {
        let mut actor = AuthenticatedUser::new(uuid::Uuid::new_v4(), "member".into());
        let member = Some(&actor);
        assert_eq!(check(None, &Method::GET, "/api/people"), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(check(member, &Method::GET, "/api/people"), Ok(false));
        for method in [Method::POST, Method::PUT, Method::DELETE] {
            assert_eq!(check(member, &method, "/api/people"), Err(StatusCode::FORBIDDEN));
        }
        for path in ["/api/people/export", "/api/people/export.zip", "/api/people/export.csv",
            "/api/people/time-off", "/api/ui/people/time-off"] {
            assert_eq!(check(member, &Method::GET, path), Err(StatusCode::FORBIDDEN));
            assert_eq!(check(member, &Method::HEAD, path), Err(StatusCode::FORBIDDEN));
        }
        actor.roles = vec![Role::Admin];
        assert_eq!(check(Some(&actor), &Method::PUT, "/api/people/123"), Ok(true));
        assert_eq!(check(Some(&actor), &Method::GET, "/api/people/export.zip"), Ok(true));
    }
}
