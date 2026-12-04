//! #3177 — SSRF policy for connector targets.
//!
//! The connector `base_url`, database `host`/`port`, endpoint URLs and OAuth2
//! token URL are caller-supplied and are dialled from the botserver's network
//! position. This matrix pins the policy offline:
//!
//! * loopback / private / link-local / CGNAT / metadata targets are refused
//!   at creation, at the test endpoint and at sync;
//! * a database probe only ever uses the connector type's own port;
//! * the detail persisted in `connectors.error_log` never carries the target.
//!
//! No test connects out to the network: every refused probe returns before the
//! connect. The only listening socket in this file is loopback-only and exists
//! to prove that a refused target is never contacted.

use botsources::connector_guard::{
    db_target, probe_db_target, probe_http_target, request_url, validate_connector_config,
    validate_db_target, validate_endpoint_url, DbTarget, ProbeFailure, TargetRejection,
};
use botsources::connector_ops::test_connection;
use serde_json::json;

fn base_config(base_url: &str) -> serde_json::Value {
    json!({ "base_url": base_url })
}

const INTERNAL_BASE_URLS: &[&str] = &[
    "http://127.0.0.1:8080/",
    "http://10.0.0.5/api",
    "http://172.16.4.1/",
    "http://192.168.1.10/",
    "http://169.254.169.254/latest/meta-data/",
    "http://100.64.0.1/",
    "http://[::1]/",
    "http://localhost/",
    "http://vault.internal/",
];

#[test]
fn creation_rejects_every_non_global_base_url() {
    for target in INTERNAL_BASE_URLS {
        let rejection = validate_connector_config("rest_api", &base_config(target), &json!([]))
            .expect_err("an internal base_url must be refused");
        assert_eq!(rejection, TargetRejection::NonGlobalAddress, "{target}");
    }
}

#[test]
fn encoded_ipv4_targets_are_refused() {
    // The parser may normalise these to 127.0.0.1 or refuse them outright;
    // either way the guard must not let them through.
    for target in [
        "http://2130706433/",
        "http://0x7f000001/",
        "http://017700000001/",
        "http://127.1/",
    ] {
        assert!(
            validate_connector_config("rest_api", &base_config(target), &json!([])).is_err(),
            "{target} must be refused"
        );
    }
}

#[test]
fn creation_accepts_a_public_base_url_and_a_draft() {
    assert!(validate_connector_config(
        "rest_api",
        &base_config("https://api.example.com/v1"),
        &json!([])
    )
    .is_ok());
    // No target yet: there is nothing to reach, so a draft is allowed.
    assert!(validate_connector_config("rest_api", &json!({}), &json!([])).is_ok());
}

#[test]
fn database_targets_use_only_the_connector_type_port() {
    let mysql = db_target("mysql", &json!({ "host": "db.example.com" })).expect("mysql target");
    assert_eq!(mysql.port(), 3306);

    let postgres = db_target(
        "postgres",
        &json!({ "host": "db.example.com", "port": "5432" }),
    )
    .expect("postgres target");
    assert_eq!(postgres.port(), 5432);

    let numeric = db_target(
        "postgresql",
        &json!({ "host": "db.example.com", "port": 5432 }),
    )
    .expect("numeric port");
    assert_eq!(numeric.port(), 5432);

    for auth in [
        json!({ "host": "db.example.com", "port": "8200" }),
        json!({ "host": "db.example.com", "port": "3306" }),
        json!({ "host": "db.example.com", "port": "not-a-port" }),
    ] {
        assert_eq!(
            db_target("postgres", &auth).expect_err("port must be refused"),
            TargetRejection::UnexpectedPort
        );
    }

    assert_eq!(
        db_target("postgres", &json!({ "port": "5432" })).expect_err("no host"),
        TargetRejection::InvalidTarget
    );
    assert_eq!(
        db_target("postgres", &json!({ "host": "db.example.com:5432" }))
            .expect_err("inline port"),
        TargetRejection::InvalidTarget
    );
}

#[test]
fn database_targets_must_be_global() {
    for host in [
        "127.0.0.1",
        "10.1.2.3",
        "169.254.1.1",
        "100.64.0.7",
        "localhost",
        "db.internal",
        "[::1]",
    ] {
        let target = db_target("postgres", &json!({ "host": host })).expect("parsable host");
        assert_eq!(
            validate_db_target("postgres", &target, &[]).expect_err("must refuse"),
            TargetRejection::NonGlobalAddress,
            "{host}"
        );
    }

    let public = DbTarget::new("db.example.com", 5432);
    assert!(validate_db_target("postgres", &public, &[]).is_ok());
}

#[test]
fn an_allowlisted_internal_database_host_is_permitted() {
    let allowlist = vec!["db.internal".to_string()];
    let target = DbTarget::new("db.internal", 5432);

    assert!(validate_db_target("postgres", &target, &allowlist).is_ok());
    assert_eq!(
        validate_db_target("postgres", &target, &[]).expect_err("no allowlist"),
        TargetRejection::NonGlobalAddress
    );
    // The operator allowlist never widens the port set.
    assert_eq!(
        validate_db_target("postgres", &DbTarget::new("db.internal", 8200), &allowlist)
            .expect_err("port"),
        TargetRejection::UnexpectedPort
    );
}

#[test]
fn endpoint_urls_are_targets_too() {
    for endpoint in [
        "http://169.254.169.254/",
        "http://127.0.0.1/",
        "//169.254.169.254/latest/meta-data/",
        "javascript:alert(1)",
        "  ",
    ] {
        assert!(
            validate_endpoint_url(endpoint).is_err(),
            "{endpoint} must be refused"
        );
    }
    assert_eq!(
        validate_endpoint_url("http://169.254.169.254/").expect_err("internal"),
        TargetRejection::NonGlobalAddress
    );
    assert_eq!(
        validate_endpoint_url("//169.254.169.254/x").expect_err("protocol relative"),
        TargetRejection::InvalidTarget
    );

    assert!(validate_endpoint_url("/services/data/v52.0/").is_ok());
    assert!(validate_endpoint_url("query?page=1").is_ok());
    assert!(validate_endpoint_url("https://api.example.com/records").is_ok());
}

#[test]
fn the_joined_request_url_is_checked() {
    let accepted = request_url(Some("https://api.example.com"), Some("/records")).expect("public");
    assert_eq!(accepted.as_str(), "https://api.example.com/records");

    assert_eq!(
        request_url(Some("http://10.0.0.5"), Some("/records")).expect_err("internal base"),
        TargetRejection::NonGlobalAddress
    );
    assert_eq!(
        request_url(
            Some("https://api.example.com"),
            Some("http://169.254.169.254/latest/meta-data/")
        )
        .expect_err("internal endpoint"),
        TargetRejection::NonGlobalAddress
    );
    assert_eq!(
        request_url(None, None).expect_err("missing target"),
        TargetRejection::MissingTarget
    );
}

#[test]
fn the_oauth_token_url_is_validated_too() {
    let auth = json!({
        "base_url": "https://api.example.com",
        "oauth2_token_url": "http://169.254.169.254/token"
    });
    assert_eq!(
        validate_connector_config("rest_api", &auth, &json!([])).expect_err("token url"),
        TargetRejection::NonGlobalAddress
    );
}

#[test]
fn rejection_messages_never_echo_the_target() {
    for (target, fragment) in [
        ("http://127.0.0.1:8080/", "127.0.0.1"),
        ("http://169.254.169.254/latest/meta-data/", "169.254.169.254"),
        ("http://10.0.0.5/", "10.0.0.5"),
        ("http://vault.internal/", "vault.internal"),
    ] {
        let rejection = validate_connector_config("rest_api", &base_config(target), &json!([]))
            .expect_err("internal target");
        let detail = rejection.to_string();
        assert!(!detail.contains(fragment), "{detail} leaks {fragment}");
        assert!(!detail.contains("8080"), "{detail} leaks the port");
    }

    let port_rejection =
        db_target("postgres", &json!({ "host": "db.example.com", "port": "8200" }))
            .expect_err("port");
    let detail = port_rejection.to_string();
    assert!(!detail.contains("8200"), "{detail} leaks the port");
    assert!(!detail.contains("db.example.com"), "{detail} leaks the host");
}

#[tokio::test]
async fn a_refused_http_target_is_never_requested() {
    // A live loopback listener proves the negative: the guard refuses the
    // address before the fetch loop opens a socket, so nothing is accepted.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind a loopback listener");
    let port = listener.local_addr().expect("listener address").port();

    let target = format!("http://127.0.0.1:{port}/");
    let failure = probe_http_target(&target)
        .await
        .expect_err("must be refused");
    assert_eq!(
        failure,
        ProbeFailure::Refused(TargetRejection::NonGlobalAddress)
    );

    let accepted =
        tokio::time::timeout(std::time::Duration::from_millis(250), listener.accept()).await;
    assert!(
        accepted.is_err(),
        "the guard must not open a connection to a refused target"
    );
}

#[tokio::test]
async fn a_refused_database_target_is_never_dialled() {
    let failure = probe_db_target("postgres", &DbTarget::new("127.0.0.1", 5432), &[])
        .await
        .expect_err("must be refused");
    assert_eq!(
        failure,
        ProbeFailure::Refused(TargetRejection::NonGlobalAddress)
    );
}

#[tokio::test]
async fn a_database_probe_refuses_an_unexpected_port() {
    let failure = probe_db_target("postgres", &DbTarget::new("db.example.com", 8200), &[])
        .await
        .expect_err("must be refused");
    assert_eq!(
        failure,
        ProbeFailure::Refused(TargetRejection::UnexpectedPort)
    );
}

#[tokio::test]
async fn the_test_endpoint_detail_never_carries_the_target() {
    let auth = json!({ "base_url": "http://169.254.169.254/latest/meta-data/" });
    let (ok, _latency, detail) = test_connection("rest_api", &auth, &json!([])).await;
    assert!(!ok);
    assert!(!detail.contains("169.254.169.254"), "{detail}");
    assert!(!detail.contains("latest"), "{detail}");
}

#[tokio::test]
async fn the_test_endpoint_refuses_an_internal_database_target() {
    let auth = json!({ "host": "127.0.0.1", "port": "5432" });
    let (ok, _latency, detail) = test_connection("postgres", &auth, &json!([])).await;
    assert!(!ok);
    assert!(!detail.contains("127.0.0.1"), "{detail}");
    assert!(!detail.contains("5432"), "{detail}");
}
