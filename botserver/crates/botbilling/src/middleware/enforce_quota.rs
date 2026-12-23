//! Request-path quota enforcement for live traffic (#4645).
//!
//! Resolves the authenticated organization + branch, loads the effective plan
//! from the persisted active/trialing contract (with `billing_quota_settings`
//! overrides), reserves the metric atomically before running the handler, and
//! rolls the reservation back when the handler fails. Exceeded quota returns a
//! structured 429; an unresolvable plan/counter fails closed with a structured
//! 402 instead of silently allowing unlimited traffic.

use super::*;
use botsecurity_auth::AuthenticatedUser;
use crate::quotas::{resolve_plan, ResolvedQuotaScope};


pub(crate) fn is_quota_exempt_user(user: &AuthenticatedUser) -> bool {
    !user.is_authenticated()
        || user.metadata.contains_key("desktop_local")
        || user.is_service()
}

/// Resolve and cache the effective quota scope for a request.
///
/// Accepts owned/copied request data so the returned future never borrows the
/// `Request` across an `.await` (middleware futures must stay `Send`).
pub(crate) async fn resolve_scope_for_request(
    user_org: Option<Uuid>,
    current_bot: Option<Uuid>,
    headers: axum::http::HeaderMap,
    existing: Option<(Uuid, Option<String>)>,
    manager: &QuotaManager,
) -> Result<ResolvedQuotaScope, crate::BillingError> {
    if let Some(pool) = manager.database_pool() {
        let (org_id, branch_id) = crate::quotas::resolve_request_org_branch(
            pool,
            user_org,
            current_bot,
            &headers,
        )?;
        return manager
            .resolve_organization_scope(Some(org_id), branch_id)
            .await;
    }

    // In-memory manager (unit tests / non-DB mode): use the existing extension
    // or the authenticated user's organization and fail closed when absent.
    let org_id = existing
        .as_ref()
        .map(|(org_id, _)| *org_id)
        .or(user_org)
        .ok_or(crate::BillingError::SubscriptionNotFound)?;
    let plan_id = existing.and_then(|(_, plan_id)| plan_id);
    let (key, limits) = resolve_plan(plan_id.as_deref());
    manager.ensure_organization(org_id, Some(&key)).await;
    Ok(ResolvedQuotaScope {
        org_id,
        branch_id: None,
        plan_id: key,
        limits,
    })
}

fn insert_header(response: &mut Response, name: &'static str, value: String) {
    if let Ok(header) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(name, header);
    }
}

pub(super) fn quota_unavailable_response() -> Response {
    let body = serde_json::json!({
        "error": "quota_unavailable",
        "code": "QUOTA_UNAVAILABLE",
        "message": "Unable to verify plan quota; request refused.",
    });
    (
        StatusCode::PAYMENT_REQUIRED,
        [
            ("Content-Type", "application/json"),
            ("X-Quota-Unavailable", "true"),
        ],
        Json(body),
    )
        .into_response()
}

pub(super) fn quota_exceeded_response(
    metric: UsageMetric,
    result: &crate::quotas::QuotaCheckResult,
    plan_id: &str,
) -> Response {
    let body = serde_json::json!({
        "error": "quota_exceeded",
        "code": "QUOTA_EXCEEDED",
        "message": format!(
            "Quota exceeded for {:?}. Current: {}, Limit: {:?}",
            metric, result.current, result.limit
        ),
        "metric": format!("{:?}", metric),
        "plan_id": plan_id,
        "current": result.current,
        "limit": result.limit,
        "remaining": result.remaining,
        "upgrade_url": "/billing/upgrade",
    });
    (
        StatusCode::TOO_MANY_REQUESTS,
        [
            ("Content-Type", "application/json"),
            ("X-Quota-Exceeded", "true"),
        ],
        Json(body),
    )
        .into_response()
}

pub async fn enforce_quota_middleware(
    State(state): State<Arc<QuotaMiddlewareState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if !state.is_enabled().await {
        return next.run(request).await;
    }

    let Some(metric) = determine_quota_metric(&request) else {
        return next.run(request).await;
    };

    let Some(user) = request.extensions().get::<AuthenticatedUser>().cloned() else {
        // Anonymous traffic is handled by the generic rate limiter; there is
        // no organization quota to charge.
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
    let scope = match resolve_scope_for_request(
        user.organization_id,
        user.current_bot_id,
        headers,
        existing,
        &state.quota_manager,
    )
    .await
    {
        Ok(scope) => scope,
        Err(error) => {
            tracing::warn!("Quota scope resolution failed; failing closed: {error}");
            return quota_unavailable_response();
        }
    };

    let reservation = match state
        .quota_manager
        .increment_usage(scope.org_id, metric, 1)
        .await
    {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!("Quota reservation failed; failing closed: {error}");
            return quota_unavailable_response();
        }
    };

    if !reservation.allowed {
        return quota_exceeded_response(metric, &reservation, &scope.plan_id);
    }

    let mut request = request;
    request.extensions_mut().insert(OrganizationContext {
        organization_id: scope.org_id,
        user_id: Some(user.user_id),
        plan_id: Some(scope.plan_id.clone()),
    });

    let mut response = next.run(request).await;
    if !response.status().is_success() {
        if let Err(error) = state
            .quota_manager
            .decrement_usage(scope.org_id, metric, 1)
            .await
        {
            tracing::warn!("Quota rollback failed for org {}: {error}", scope.org_id);
        }
        return response;
    }

    insert_header(&mut response, "X-Quota-Plan", scope.plan_id);
    insert_header(
        &mut response,
        "X-Quota-Metric",
        format!("{:?}", metric),
    );
    if let Some(limit) = reservation.limit {
        insert_header(&mut response, "X-Quota-Limit", limit.to_string());
    }
    if let Some(remaining) = reservation.remaining {
        insert_header(&mut response, "X-Quota-Remaining", remaining.to_string());
    }
    insert_header(
        &mut response,
        "X-Quota-Usage-Percent",
        format!("{:.0}", reservation.percentage_used),
    );
    if reservation.percentage_used >= 80.0 {
        response
            .headers_mut()
            .insert("X-Quota-Warning", HeaderValue::from_static("true"));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LimitValue;

    fn result(metric: UsageMetric, current: u64, limit: LimitValue, allowed: bool) -> crate::quotas::QuotaCheckResult {
        crate::quotas::QuotaCheckResult {
            allowed,
            metric,
            current,
            limit: limit.value(),
            remaining: limit.value().map(|max| max.saturating_sub(current)),
            percentage_used: limit
                .value()
                .map(|max| if max == 0 { 0.0 } else { current as f64 / max as f64 * 100.0 })
                .unwrap_or(0.0),
            alerts: Vec::new(),
        }
    }

    #[test]
    fn metric_for_message_path_is_messages() {
        let request = Request::builder()
            .uri("/api/chat/message")
            .method("POST")
            .body(Body::empty())
            .unwrap_or_else(|_| Request::new(Body::empty()));
        assert_eq!(determine_quota_metric(&request), Some(UsageMetric::Messages));
    }

    #[tokio::test]
    async fn exceeded_quota_is_a_structured_429_with_header_and_body() {
        let response = quota_exceeded_response(
            UsageMetric::Messages,
            &result(UsageMetric::Messages, 11, LimitValue::Limited(10), false),
            "free",
        );
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            response.headers().get("X-Quota-Exceeded").and_then(|v| v.to_str().ok()),
            Some("true")
        );
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap_or_default();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        assert_eq!(body["error"], "quota_exceeded");
        assert_eq!(body["code"], "QUOTA_EXCEEDED");
        assert_eq!(body["metric"], "Messages");
        assert_eq!(body["plan_id"], "free");
        assert_eq!(body["limit"], 10);
    }

    #[test]
    fn unavailable_quota_is_a_structured_402_fail_closed() {
        let response = quota_unavailable_response();
        assert_eq!(response.status(), StatusCode::PAYMENT_REQUIRED);
        assert_eq!(
            response.headers().get("X-Quota-Unavailable").and_then(|v| v.to_str().ok()),
            Some("true")
        );
    }
}
