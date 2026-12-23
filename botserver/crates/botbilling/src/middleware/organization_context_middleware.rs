use super::*;
use botsecurity_auth::AuthenticatedUser;
use super::enforce_quota::{is_quota_exempt_user, resolve_scope_for_request};

/// Populate `OrganizationContext` from the verified authenticated identity and
/// the persisted active/trialing contract (#4645). Previously this hardcoded
/// `resolve_plan(None)` = Free and ignored the organization's contract.
pub async fn organization_context_middleware(
    State(state): State<Arc<QuotaMiddlewareState>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    if request.extensions().get::<OrganizationContext>().is_some()
        || determine_quota_metric(&request).is_none()
    {
        return next.run(request).await;
    }
    let Some(user) = request.extensions().get::<AuthenticatedUser>().cloned() else {
        return next.run(request).await;
    };
    if is_quota_exempt_user(&user) {
        return next.run(request).await;
    }

    let existing = request
        .extensions()
        .get::<OrganizationContext>()
        .map(|ctx| (ctx.organization_id, ctx.plan_id.clone()));
    let headers = request.headers().clone();
    match resolve_scope_for_request(
        user.organization_id,
        user.current_bot_id,
        headers,
        existing,
        &state.quota_manager,
    )
    .await
    {
        Ok(scope) => {
            request.extensions_mut().insert(OrganizationContext {
                organization_id: scope.org_id,
                user_id: Some(user.user_id),
                plan_id: Some(scope.plan_id),
            });
        }
        Err(error) => {
            tracing::warn!("Organization context quota resolution failed: {error}");
            // Leave the context absent so the downstream quota middleware fails
            // closed instead of silently falling back to an unlimited plan.
        }
    }
    next.run(request).await
}
