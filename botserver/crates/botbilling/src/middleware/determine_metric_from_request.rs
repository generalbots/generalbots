use super::*;

pub(crate) fn determine_metric_from_request(request: &Request<Body>) -> UsageMetric {
    let path = request.uri().path();
    let method = request.method();

    if path.contains("/chat") || path.contains("/message") || path.contains("/conversation") {
        return UsageMetric::Messages;
    }

    if path.contains("/upload") || path.contains("/file") || path.contains("/storage") {
        return UsageMetric::StorageBytes;
    }

    // An outbox write, retry or processing pass uses an existing bot.
    // Meter it as an API call without reserving another bot seat (#4576).
    if path.strip_prefix("/api/bots/").is_some_and(|tail| {
        tail.split_once('/').is_some_and(|(bot, route)| {
            !bot.is_empty() && (route == "publishing/outbox" || route.starts_with("publishing/outbox/"))
        })
    }) {
        return UsageMetric::ApiCalls;
    }

    if path.contains("/bot") && method == "POST" {
        return UsageMetric::Bots;
    }

    if path.contains("/user") && method == "POST" {
        return UsageMetric::Users;
    }

    if path.contains("/kb") || path.contains("/document") {
        return UsageMetric::KbDocuments;
    }

    if path.contains("/app") || path.contains("/form") || path.contains("/site") {
        return UsageMetric::Apps;
    }

    if path.contains("/mail") || path.contains("/email") || path.contains("/smtp") {
        return UsageMetric::EmailsPerDay;
    }

    if path.contains("/build") || path.contains("/deploy") {
        return UsageMetric::BuildsPerDay;
    }

    if path.contains("/invit") {
        return UsageMetric::Users;
    }

    UsageMetric::ApiCalls
}

/// Enforcement classifier for the live HTTP quota middleware (#4645).
///
/// Unlike `determine_metric_from_request` (kept stable for existing callers),
/// this returns `None` for endpoints that must not consume a plan quota:
/// health/auth/catalog/usage-reporting paths and WebSocket handshakes. Chat
/// WebSocket turns are metered inside the socket loop instead.
pub(crate) fn determine_quota_metric(request: &Request<Body>) -> Option<UsageMetric> {
    let path = request.uri().path();
    let method = request.method().as_str();

    if !path.starts_with("/api/") {
        return None;
    }

    const EXEMPT_PREFIXES: &[&str] = &[
        "/api/health",
        "/api/ready",
        "/api/auth",
        "/api/cloud/plans",
        "/api/product",
        "/api/appearance",
        "/api/manifest",
        "/api/whats-new",
        "/api/advisories",
        "/api/client-errors",
        "/api/config/reload",
        "/api/organizations/current/stats",
        "/api/organizations/current/settings",
        "/api/billing/usage",
        "/api/ui/billing/dashboard",
        "/api/admin/billing",
    ];
    if EXEMPT_PREFIXES
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
    {
        return None;
    }

    if path.contains("/chat") || path.contains("/message") || path.contains("/conversation") {
        if matches!(method, "POST" | "PUT" | "PATCH" | "DELETE") {
            return Some(UsageMetric::Messages);
        }
        return Some(UsageMetric::ApiCalls);
    }

    if path.contains("/upload")
        || (path.contains("/files") && (path.contains("/write") || path.contains("/upload")))
    {
        if matches!(method, "POST" | "PUT" | "PATCH") {
            return Some(UsageMetric::UploadsPerHour);
        }
        return Some(UsageMetric::ApiCalls);
    }

    let mutating = matches!(method, "POST" | "PUT" | "PATCH" | "DELETE");
    match determine_metric_from_request(request) {
        // Byte accounting is owned by the Drive storage ledger (#4646); the
        // generic middleware must not treat every storage GET as one byte.
        UsageMetric::StorageBytes => Some(UsageMetric::ApiCalls),
        // Creation/ingestion/gauge metrics are only charged for mutating
        // requests. Reads stay plain API calls instead of inflating a gauge
        // (or blocking a Standard org after five app/KB list requests).
        UsageMetric::Bots
        | UsageMetric::Users
        | UsageMetric::Apps
        | UsageMetric::KbDocuments
        | UsageMetric::EmailsPerDay
        | UsageMetric::BuildsPerDay
            if !mutating =>
        {
            Some(UsageMetric::ApiCalls)
        }
        metric => Some(metric),
    }
}

#[cfg(test)]
#[path = "metric_tests.rs"]
mod metric_tests;
