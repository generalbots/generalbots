use super::*;

// The /api/user/ prefix also owns personal settings and Integrations.
// Only a user collection or an account creation action reserves a seat here.
// Invitations are classified separately below.
fn creates_user(path: &str) -> bool {
    let mut segments = path.trim_end_matches('/').rsplit('/');
    match segments.next() {
        Some("user" | "users") => true,
        Some("create" | "register" | "provision") => matches!(segments.next(), Some("user" | "users")),
        _ => false,
    }
}

pub(crate) fn determine_metric_from_request(request: &Request<Body>) -> UsageMetric {
    let path = request.uri().path();
    let method = request.method();

    if path.contains("/chat") || path.contains("/message") || path.contains("/conversation") {
        return UsageMetric::Messages;
    }

    if path.contains("/upload") || path.contains("/file") || path.contains("/storage") {
        return UsageMetric::StorageBytes;
    }

    // Publishing and connector operations reference an existing bot. Retries
    // remain available even when the bot creation allowance is exhausted.
    if let Some((id, action)) = path.strip_prefix("/api/bots/").and_then(|p| p.split_once('/')) {
        if !id.is_empty() && matches!(
            action.split('/').next(),
            Some("publishing" | "integrations" | "integration-actions"
                | "integration-automations" | "integration-connections")
        ) {
            return UsageMetric::ApiCalls;
        }
    }
    }

    if path.contains("/bot") && method == "POST" {
        return UsageMetric::Bots;
    }

    if method == "POST" && creates_user(path) {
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
