//! Offline unit tests for the quota metric classifier (#2075).
//!
//! The quota middleware charges a request to exactly one metric.
//! `determine_metric_from_request` is the whole routing table, and a wrong
//! answer either under-counts usage (free storage) or rejects a request that
//! belongs to another quota. The order of the rules matters: `/chat/upload`
//! is a message, not storage.

use super::{determine_metric_from_request, determine_quota_metric};
use axum::body::Body;
use axum::http::Request;

fn metric(path: &str, method: &str) -> String {
    let request = Request::builder()
        .uri(path)
        .method(method)
        .body(Body::empty())
        .expect("valid request");
    format!("{:?}", determine_metric_from_request(&request))
}

#[test]
fn chat_conversation_paths_are_messages() {
    assert_eq!(metric("/api/chat", "POST"), "Messages");
    assert_eq!(metric("/api/message", "POST"), "Messages");
    assert_eq!(metric("/api/conversation/42", "GET"), "Messages");
}

#[test]
fn upload_and_storage_paths_are_storage() {
    assert_eq!(metric("/api/upload", "POST"), "StorageBytes");
    assert_eq!(metric("/api/file/1", "GET"), "StorageBytes");
    assert_eq!(metric("/api/storage", "GET"), "StorageBytes");
}

#[test]
fn creating_bots_and_users_counts_against_those_metrics() {
    assert_eq!(metric("/api/bot", "POST"), "Bots");
    assert_eq!(metric("/api/bots", "POST"), "Bots");
    // A read does not create a bot.
    assert_eq!(metric("/api/bot", "GET"), "ApiCalls");
    assert_eq!(metric("/api/user", "POST"), "Users");
    assert_eq!(metric("/api/user", "DELETE"), "ApiCalls");
}

#[test]
fn knowledge_base_and_app_paths_have_their_own_metrics() {
    assert_eq!(metric("/api/kb/docs", "POST"), "KbDocuments");
    assert_eq!(metric("/api/document", "PUT"), "KbDocuments");
    assert_eq!(metric("/api/app", "POST"), "Apps");
    assert_eq!(metric("/api/form", "POST"), "Apps");
    assert_eq!(metric("/api/site", "POST"), "Apps");
}

#[test]
fn everything_else_is_an_api_call() {
    assert_eq!(metric("/api/health", "GET"), "ApiCalls");
    assert_eq!(metric("/", "GET"), "ApiCalls");
    assert_eq!(metric("/api/products/7", "PATCH"), "ApiCalls");
}

#[test]
fn the_first_matching_rule_wins() {
    // Both a chat path and an upload path: messages are checked first, so the
    // upload suffix must not move the charge to the storage quota.
    assert_eq!(metric("/api/chat/upload", "POST"), "Messages");
    assert_eq!(metric("/api/conversation/file", "POST"), "Messages");
    // `/bot` beats `/kb` when both appear in the path.
    assert_eq!(metric("/api/bot/kb", "POST"), "Bots");
}

#[test]
fn mail_build_and_invitation_paths_have_dedicated_metrics() {
    assert_eq!(metric("/api/mail/send", "POST"), "EmailsPerDay");
    assert_eq!(metric("/api/email", "POST"), "EmailsPerDay");
    assert_eq!(metric("/api/build", "POST"), "BuildsPerDay");
    assert_eq!(metric("/api/deploy/production", "POST"), "BuildsPerDay");
    assert_eq!(metric("/api/invitations", "POST"), "Users");
}

#[test]
fn enforcement_classifier_charges_actions_and_skips_health_reports_and_ws_handshakes() {
    let classify = |path: &str, method: &str| {
        let request = Request::builder()
            .uri(path)
            .method(method)
            .body(Body::empty())
            .expect("valid request");
        determine_quota_metric(&request).map(|metric| format!("{metric:?}"))
    };
    assert_eq!(classify("/api/chat/message", "POST").as_deref(), Some("Messages"));
    assert_eq!(classify("/api/chat/history/sessions", "GET").as_deref(), Some("ApiCalls"));
    assert_eq!(classify("/api/xrm/deals", "GET").as_deref(), Some("ApiCalls"));
    assert_eq!(classify("/api/mail/send", "POST").as_deref(), Some("EmailsPerDay"));
    assert_eq!(classify("/api/build", "POST").as_deref(), Some("BuildsPerDay"));
    assert_eq!(classify("/api/files/write", "POST").as_deref(), Some("UploadsPerHour"));
    assert_eq!(classify("/api/files/list", "GET").as_deref(), Some("ApiCalls"));
    assert_eq!(classify("/api/kb/docs", "POST").as_deref(), Some("KbDocuments"));
    assert_eq!(classify("/ws/chat", "GET"), None);
    assert_eq!(classify("/ws/default", "GET"), None);
    assert_eq!(classify("/api/health", "GET"), None);
    assert_eq!(classify("/api/cloud/plans", "GET"), None);
    assert_eq!(classify("/api/organizations/current/stats", "GET"), None);
    assert_eq!(classify("/api/ui/billing/dashboard/quotas", "GET"), None);
    assert_eq!(classify("/", "GET"), None);
}

#[test]
fn self_service_posts_consume_api_calls_without_reserving_users() {
    for path in [
        "/api/user/integrations/connectors?bot_id=example",
        "/api/user/integrations/connectors/42/test",
        "/api/user/integrations/connectors/42/sync",
        "/api/user/integrations/api-keys",
        "/api/user/integrations/api-keys/42/rotate",
        "/api/user/integrations/webhooks",
        "/api/user/integrations/etl",
        "/api/user/integrations/etl/42/run",
        "/api/user/integrations/fixture",
        "/api/user/webhooks/42/test",
        "/api/user/password",
    ] {
        assert_eq!(metric(path, "POST"), "ApiCalls", "{path}");
        let request = Request::post(path).body(Body::empty()).expect("valid POST");
        assert_eq!(determine_quota_metric(&request), Some(super::UsageMetric::ApiCalls), "{path}");
    }
}

#[test]
fn account_creation_provisioning_and_invitations_still_reserve_users() {
    for path in [
        "/api/user", "/api/users", "/api/users/create", "/api/users/register",
        "/api/directory/users/create", "/api/directory/users/provision",
        "/api/organizations/42/users", "/api/invitations",
    ] {
        let request = Request::post(path).body(Body::empty()).expect("valid POST");
        assert_eq!(determine_quota_metric(&request), Some(super::UsageMetric::Users), "{path}");
    }
}

#[test]
fn existing_bot_publishing_and_connections_do_not_reserve_new_bots() {
    for action in [
        "publishing/outbox", "publishing/outbox/receipt/retry", "publishing/outbox/process",
        "integration-connections", "integration-automations", "integration-actions/test",
        "integrations/discord",
    ] {
        let request = Request::builder()
            .uri(format!("/api/bots/70000000-0000-0000-0000-000000000103/{action}"))
            .method("POST").body(Body::empty()).expect("valid request");
        assert_eq!(determine_quota_metric(&request), Some(super::UsageMetric::ApiCalls), "{action}");
    }
    assert_eq!(metric("/api/cloud/bots", "POST"), "Bots");
}

#[test]
fn publishing_receipts_use_an_existing_bot() {
    for path in [
        "/api/bots/test/publishing/outbox",
        "/api/bots/test/publishing/outbox/process",
        "/api/bots/test/publishing/outbox/receipt/retry",
    ] {
        let request = Request::post(path).body(Body::empty()).expect("valid publishing request");
        assert_eq!(metric(path, "POST"), "ApiCalls");
        assert_eq!(determine_quota_metric(&request), Some(super::UsageMetric::ApiCalls));
    }
    assert_eq!(metric("/api/bots", "POST"), "Bots");
}
}
