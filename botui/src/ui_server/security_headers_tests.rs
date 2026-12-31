//! IMP-09 header tests for the three BotUI servers (suite :3000, cloud :4000,
//! login :5000).
//!
//! Every router is built the way `main.rs` builds it and driven in-process, so
//! the assertions cover the wiring itself — not a hand-made router that happens
//! to look like it. `harden()` (the same call the routers make) is additionally
//! exercised against a 404, a 500 and a 401, because a header layer that only
//! decorates 200s is the classic regression: the error page is what an attacker
//! reads.
//!
//! Production terminates TLS at the proxy, so `send()` forwards
//! `X-Forwarded-Proto: https`; `send_plain()` covers the local-HTTP case where
//! HSTS must be withheld (#2376).

use super::*;
use axum::http::{HeaderMap, Request, StatusCode};
use botsecurity_core::headers::{hsts_enabled, SecurityHeadersConfig};
use tower::ServiceExt;

/// The six headers IMP-09 requires on every response. On the browser-facing
/// ports CSP is report-only so the inline-handler ratchet can finish without
/// breaking the app (#2376).
const REQUIRED: [&str; 6] = [
    "content-security-policy-report-only",
    "strict-transport-security",
    "x-frame-options",
    "x-content-type-options",
    "referrer-policy",
    "permissions-policy",
];

async fn send_with_proto(router: Router, path: &str, https: bool) -> (StatusCode, HeaderMap) {
    let mut builder = Request::builder().uri(path);
    if https {
        builder = builder.header("x-forwarded-proto", "https");
    }
    let request = builder
        .body(axum::body::Body::empty())
        .expect("test request is well formed");
    let response = router.oneshot(request).await.expect("router answers");
    (response.status(), response.headers().clone())
}

/// Simulates the production path: Caddy terminates TLS and forwards HTTPS.
async fn send(router: Router, path: &str) -> (StatusCode, HeaderMap) {
    send_with_proto(router, path, true).await
}

/// Simulates local development: plain HTTP, no TLS hop anywhere.
async fn send_plain(router: Router, path: &str) -> (StatusCode, HeaderMap) {
    send_with_proto(router, path, false).await
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

fn assert_all_six(headers: &HeaderMap, context: &str) {
    for name in REQUIRED {
        assert!(
            !header(headers, name).is_empty(),
            "{name} missing from {context}"
        );
    }
}

/// A router with the exact shapes the servers produce: a 200 route, a 404
/// fallback, a 500 route and a 401 route.
fn error_shapes() -> Router {
    async fn ok() -> StatusCode {
        StatusCode::OK
    }
    async fn boom() -> StatusCode {
        StatusCode::INTERNAL_SERVER_ERROR
    }
    async fn private() -> StatusCode {
        StatusCode::UNAUTHORIZED
    }
    harden(
        Router::new()
            .route("/ok", get(ok))
            .route("/boom", get(boom))
            .route("/private", get(private))
            .fallback(|| async { StatusCode::NOT_FOUND }),
    )
}

#[tokio::test]
async fn the_suite_router_answers_a_200_with_every_header() {
    let (status, headers) = send(configure_router(), "/favicon.ico").await;
    assert_eq!(status, StatusCode::OK);
    assert_all_six(&headers, "suite 200");
}

#[tokio::test]
async fn the_cloud_router_answers_a_200_with_every_header() {
    let (status, headers) = send(configure_cloud_router(), "/store").await;
    assert_eq!(status, StatusCode::OK);
    assert_all_six(&headers, "cloud 200");
}

#[tokio::test]
async fn the_login_router_answers_a_200_with_every_header() {
    let (status, headers) = send(configure_login_router(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_all_six(&headers, "login 200");
}

// `/health` reports 503 when botserver is unreachable — the exact shape of an
// error response a browser sees in production during a backend restart, so it
// is the error case each real router is checked against.
#[tokio::test]
async fn the_suite_router_answers_a_503_with_every_header() {
    let (status, headers) = send(configure_router(), "/health").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_all_six(&headers, "suite 503");
}

#[tokio::test]
async fn the_cloud_router_answers_a_503_with_every_header() {
    let (status, headers) = send(configure_cloud_router(), "/health").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_all_six(&headers, "cloud 503");
}

#[tokio::test]
async fn the_login_router_answers_a_503_with_every_header() {
    let (status, headers) = send(configure_login_router(), "/health").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_all_six(&headers, "login 503");
}

#[tokio::test]
async fn the_suite_router_answers_a_static_404_with_every_header() {
    let router = configure_router();
    let (status, headers) = send(router, "/suite/chat/__imp09_missing_probe__.js").await;
    // With `embed-ui` off this is a ServeDir 404; with it on the embedded
    // handler 404s the same way. Either way the layer must have run.
    assert_eq!(status, StatusCode::NOT_FOUND, "static miss must 404");
    assert_all_six(&headers, "suite static 404");
}

#[tokio::test]
async fn the_cloud_router_answers_a_backend_error_with_every_header() {
    // No botserver is running in a unit test, so the /api proxy fails. The
    // point is the failure response: it must still carry the six headers.
    let (status, headers) = send(configure_cloud_router(), "/api/__imp09_probe__").await;
    assert!(
        status.is_client_error() || status.is_server_error(),
        "proxy failure must be an error status, got {status}"
    );
    assert_all_six(&headers, "cloud proxy error");
}

#[tokio::test]
async fn the_login_router_answers_a_backend_error_with_every_header() {
    let (status, headers) = send(configure_login_router(), "/api/__imp09_probe__").await;
    assert!(
        status.is_client_error() || status.is_server_error(),
        "proxy failure must be an error status, got {status}"
    );
    assert_all_six(&headers, "login proxy error");
}

#[tokio::test]
async fn a_404_carries_every_header() {
    let (status, headers) = send(error_shapes(), "/nothing-here").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_all_six(&headers, "404");
}

#[tokio::test]
async fn a_500_carries_every_header() {
    let (status, headers) = send(error_shapes(), "/boom").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_all_six(&headers, "500");
}

#[tokio::test]
async fn a_401_carries_every_header() {
    let (status, headers) = send(error_shapes(), "/private").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_all_six(&headers, "401");
}

#[tokio::test]
async fn a_200_carries_every_header() {
    let (status, headers) = send(error_shapes(), "/ok").await;
    assert_eq!(status, StatusCode::OK);
    assert_all_six(&headers, "200");
}

#[tokio::test]
async fn csp_is_report_only_never_enforced() {
    for (_, headers) in [
        send(configure_router(), "/favicon.ico").await,
        send(configure_cloud_router(), "/store").await,
        send(configure_login_router(), "/").await,
    ] {
        assert!(
            header(&headers, "content-security-policy-report-only").contains("default-src 'self'"),
            "report-only CSP must carry the shared policy"
        );
        let policy = header(&headers, "content-security-policy-report-only");
        assert!(policy.contains("report-uri /csp-report"));
        assert!(policy.contains("report-to gb-csp"));
        assert_eq!(
            header(&headers, "reporting-endpoints"),
            "gb-csp=\"/csp-report\""
        );
        assert!(
            header(&headers, "content-security-policy").is_empty(),
            "an enforcing CSP would blank the inline-handler suite"
        );
    }
}

#[tokio::test]
async fn hsts_is_only_sent_on_tls_responses() {
    let (_, tls) = send(error_shapes(), "/ok").await;
    assert!(!header(&tls, "strict-transport-security").is_empty());
    let (_, plain) = send_plain(error_shapes(), "/ok").await;
    assert!(
        header(&plain, "strict-transport-security").is_empty(),
        "plain HTTP must not pin the host to HTTPS"
    );
    // The remaining five headers still apply on local HTTP.
    for name in REQUIRED {
        if name != "strict-transport-security" {
            assert!(
                !header(&plain, name).is_empty(),
                "{name} missing on plain HTTP"
            );
        }
    }
}

#[tokio::test]
async fn frame_and_sensor_policy_match_the_project_baseline() {
    let (_, headers) = send(configure_router(), "/favicon.ico").await;
    assert_eq!(header(&headers, "x-frame-options"), "SAMEORIGIN");
    assert_eq!(header(&headers, "x-content-type-options"), "nosniff");
    assert_eq!(
        header(&headers, "referrer-policy"),
        "strict-origin-when-cross-origin"
    );
    let policy = header(&headers, "permissions-policy");
    // Weather uses browser geolocation; camera/microphone stay delegated to
    // (self) so chat voice, camera capture and Meet keep working (#1691).
    for directive in ["geolocation=(self)", "camera=(self)", "microphone=(self)"] {
        assert!(
            policy.contains(directive),
            "permissions-policy missing {directive}"
        );
    }
}

#[test]
fn hsts_can_be_turned_off_for_plain_http_local_dev() {
    // `ui_security_headers_config()` reads `GB_SECURITY_HSTS`; the parser is
    // shared with botserver and tested there. Here we only pin that the
    // config honours a disabled HSTS setting, which is what the env flag does.
    let config = SecurityHeadersConfig::from_env();
    if hsts_enabled() {
        assert!(config.strict_transport_security.is_some());
    } else {
        assert!(config.strict_transport_security.is_none());
    }
}

async fn post_report(router: &Router, mime: &str, body: &str, peer: u8) -> StatusCode {
    let request = Request::post("/csp-report")
        .header("content-type", mime)
        .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
            [192, 0, 2, peer],
            1234,
        ))))
        .body(axum::body::Body::from(body.to_owned()))
        .expect("well-formed report");
    router
        .clone()
        .oneshot(request)
        .await
        .expect("report route")
        .status()
}

#[tokio::test]
async fn csp_ingestion_is_local_to_all_surfaces_and_bounded() {
    let legacy = "application/csp-report";
    let modern = "application/reports+json; charset=utf-8";
    for router in [
        configure_router(),
        configure_cloud_router(),
        configure_login_router(),
    ] {
        assert_eq!(
            post_report(
                &router,
                legacy,
                r#"{"csp-report":{"effective-directive":"script-src"}}"#,
                1
            )
            .await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            post_report(
                &router,
                modern,
                r#"[{"type":"csp-violation","body":{"effectiveDirective":"img-src"}}]"#,
                1
            )
            .await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            post_report(&router, "text/plain", "{}", 1).await,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert_eq!(
            post_report(&router, modern, "[]", 1).await,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            post_report(&router, legacy, &"x".repeat(32769), 1).await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
}

#[tokio::test]
async fn csp_ingestion_limits_bad_requests_per_peer() {
    let router = error_shapes();
    let mut limited = false;
    for _ in 0..150 {
        let status = post_report(&router, "application/csp-report", "{", 2).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert!(limited);
    assert_eq!(
        post_report(&router, "application/csp-report", "{", 3).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn chat_upgrade_root_never_falls_back_to_the_desktop() {
    let (status, _) = send_plain(configure_router(), "/ws?bot_name=demo").await;
    // An ordinary HTTP request must reach the WebSocket extractor.
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn cloud_auth_redirects_keep_the_public_offer_and_clean_the_return_path() {
    for path in ["/login", "/signup"] {
        let target = format!(
            "{path}?provider=demo&offer=std&plan=shared&redirect=%2Fdashboard%3Fnew%3Dbot%26token%3Dprivate"
        );
        let (status, headers) = send_plain(configure_cloud_router(), &target).await;
        assert!(status.is_redirection());
        let location = headers["location"].to_str().expect("valid redirect");
        let url = url::Url::parse(location).expect("absolute login URL");
        assert_eq!(url.path(), path);
        assert_eq!(
            url.query(),
            Some("provider=demo&offer=std&plan=shared&redirect=%2Fdashboard%3Fnew%3Dbot")
        );
        let clean = &url[url::Position::BeforePath..];
        let (login_status, _) = send_plain(configure_login_router(), clean).await;
        assert_eq!(login_status, StatusCode::OK);
    }
}
