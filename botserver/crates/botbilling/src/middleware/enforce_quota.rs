//! Request-path quota enforcement for live traffic (#4645).
//!
//! `QuotaManager` holds the per-organization usage and limits, but no route
//! wired it into the live request path. This middleware resolves the
//! authenticated organization, ensures its plan limits are loaded, and
//! rejects the request when the quota is exceeded. It is idempotent: the
//! increment only happens when the inner handler succeeds.

use super::*;

pub async fn enforce_quota_middleware(
    State(state): State<Arc<QuotaMiddlewareState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if !state.is_enabled().await {
        return next.run(request).await;
    }

    // Only authenticated organizations are enforced. Anonymous traffic has no
    // quota state and is handled by the generic rate limits.
    if extract_organization_id(&request).is_none() {
        return next.run(request).await;
    }

    // The organization context carries the effective plan id resolved by the
    // organization context middleware; fall back to the free plan.
    let Some(org_id) = extract_organization_id(&request) else {
        return next.run(request).await;
    };
    let plan_id = request
        .extensions()
        .get::<OrganizationContext>()
        .and_then(|ctx| ctx.plan_id.clone());

    state.quota_manager.ensure_organization(org_id, plan_id.as_deref()).await;

    let metric = determine_metric_from_request(&request);
    match state.quota_manager.check_action(org_id, metric).await {
        QuotaAction::Allow => {
            let response = next.run(request).await;
            if response.status().is_success() {
                if let Err(e) = state.quota_manager.increment_usage(org_id, metric, 1).await {
                    tracing::warn!("Failed to increment usage for org {}: {}", org_id, e);
                }
            }
            response
        }
        QuotaAction::Warn { message, percentage } => {
            let mut response = next.run(request).await;
            if response.status().is_success() {
                if let Err(e) = state.quota_manager.increment_usage(org_id, metric, 1).await {
                    tracing::warn!("Failed to increment usage for org {}: {}", org_id, e);
                }
            }
            if let Ok(value) = HeaderValue::from_str(&format!("{:.0}", percentage)) {
                response.headers_mut().insert("X-Quota-Usage-Percent", value);
            }
            response.headers_mut().insert("X-Quota-Warning", HeaderValue::from_static("true"));
            let _ = message;
            response
        }
        QuotaAction::Block { message } => {
            let body = serde_json::json!({
                "error": "quota_exceeded",
                "message": message,
                "metric": format!("{:?}", metric),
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_for_message_path_is_messages() {
        let request = Request::builder()
            .uri("/api/chat/message")
            .body(Body::empty())
            .unwrap_or_else(|_| Request::new(Body::empty()));
        assert_eq!(determine_metric_from_request(&request), UsageMetric::Messages);
    }
}
