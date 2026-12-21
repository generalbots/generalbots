use super::*;

pub async fn organization_context_middleware(
    request: Request<Body>,
    next: Next,
) -> Response {
    let Some(org_id) = extract_organization_id(&request) else {
        return next.run(request).await;
    };

    let (plan_id, _limits) = crate::quotas::resolve_plan(None);
    let mut request = request;
    request.extensions_mut().insert(OrganizationContext {
        organization_id: org_id,
        user_id: None,
        plan_id: Some(plan_id),
    });
    next.run(request).await
}
