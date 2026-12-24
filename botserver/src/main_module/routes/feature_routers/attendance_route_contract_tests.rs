//! #3287 — route/caller parity guard for the Suite attendant panel.
//!
//! The panel (`botui/ui/suite/attendant/attendant-transfer.js`) calls
//! `/api/attendance/llm/*`. For two releases no build enabled
//! `botattendance/llm`, so the whole assist was `#[cfg]`-compiled out and every
//! one of those calls was a 404 while the buttons stayed on screen.
//!
//! These tests drive the production assembly seam (`attendance_router_with_state`)
//! and assert three things: the paths the panel calls are mounted, the panel
//! source and the registrations still agree, and an unregistered path is a 404
//! (so a green test cannot be vacuous).
//!
//! A `DELETE` against a registered `GET`/`POST` path answers 405, which proves
//! the route is mounted without running a handler or touching the database.

use super::attendance_router_with_state;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use botattendance::{AttendanceConfig, DbPool};
use diesel::r2d2::{ConnectionManager, Pool};
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

/// The paths the Suite panel calls, with the session id the panel substitutes.
const PANEL_PATHS: [&str; 6] = [
    "/api/attendance/llm/tips",
    "/api/attendance/llm/polish",
    "/api/attendance/llm/smart-replies",
    "/api/attendance/llm/summary/6f1d9c62-0000-4000-8000-000000000001",
    "/api/attendance/llm/sentiment",
    "/api/attendance/llm/config/default",
];

/// A pool that never connects: `build_unchecked` skips the handshake, and the
/// short timeout keeps a stray `get()` cheap. No handler runs in these tests.
fn test_config() -> Arc<AttendanceConfig> {
    let manager = ConnectionManager::<diesel::PgConnection>::new(
        "postgres://attendant:attendant@127.0.0.1:9/attendant_route_contract",
    );
    let pool: DbPool = Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(200))
        .build_unchecked(manager);
    Arc::new(AttendanceConfig {
        pool: Arc::new(pool),
        master_key: Vec::new(),
        get_default_bot: Arc::new(|_: &mut diesel::PgConnection| Uuid::nil()),
        llm_generate: Arc::new(
            |_: &str, _: &serde_json::Value, _: &str, _: &str| Ok(String::new()),
        ),
        process_content: Arc::new(|_: &str, raw: &str| raw.to_string()),
        config_get: Arc::new(|_: &Uuid, _: &str| String::new()),
        send_bot_response: None,
        broadcast_notification: None,
        save_message: None,
    })
}

async fn status(method: Method, uri: &str) -> StatusCode {
    attendance_router_with_state(test_config())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("router response")
        .status()
}

#[tokio::test]
async fn panel_llm_paths_are_mounted() {
    for path in PANEL_PATHS {
        let observed = status(Method::DELETE, path).await;
        assert_eq!(
            observed,
            StatusCode::METHOD_NOT_ALLOWED,
            "{path} is not mounted by configure_attendance_routes: a 404 here is \
             what the panel saw while `botattendance/llm` was never enabled"
        );
    }
}

#[tokio::test]
async fn unregistered_llm_path_is_still_404() {
    assert_eq!(
        status(Method::DELETE, "/api/attendance/llm/definitely-not-a-route").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn assist_routes_report_themselves() {
    let registered = botattendance::routes::llm_assist_route_paths();
    assert!(
        !registered.is_empty(),
        "this build mounts no LLM-assist route: botattendance was compiled \
         without the `llm` feature, which botserver's `attendance` feature must enable"
    );
    for path in PANEL_PATHS {
        assert!(
            matches_registered(path, registered),
            "the panel calls {path} but llm_assist_route_paths() lists {registered:?}"
        );
    }
}

/// The panel source and the registrations must keep the same spelling.
#[test]
fn suite_panel_calls_match_the_registered_routes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let panel = root.join("../botui/ui/suite/attendant/attendant-transfer.js");
    let source = std::fs::read_to_string(&panel).expect("attendant panel source");
    let called = panel_llm_paths(&source);
    assert!(
        !called.is_empty(),
        "no /api/attendance/llm path found in {} — the panel moved or was renamed, \
         update this guard with it",
        panel.display()
    );
    let registered = botattendance::routes::llm_assist_route_paths();
    for path in called {
        assert!(
            matches_registered(&path, registered),
            "the panel calls {path} but configure_attendance_routes registers {registered:?}"
        );
    }
}

/// #3239 — Settings > Agent saves the five `attendant-*` switches through
/// `PUT` on the same path the panel reads. `PATCH` stays unregistered, so the
/// assertion below cannot pass vacuously: only `GET` and `PUT` are mounted.
#[tokio::test]
async fn the_config_path_accepts_the_write_the_settings_panel_sends() {
    const WRITE_PATHS: [&str; 2] = [
        "/api/attendance/llm/config/default",
        "/api/attendance/llm-assist/config/default",
    ];
    for path in WRITE_PATHS {
        assert_eq!(
            status(Method::PATCH, path).await,
            StatusCode::METHOD_NOT_ALLOWED,
            "{path}: PATCH must stay unregistered so the PUT check is real"
        );
        let put = status(Method::PUT, path).await;
        assert!(
            put != StatusCode::METHOD_NOT_ALLOWED && put != StatusCode::NOT_FOUND,
            "{path} must accept PUT (an empty body fails validation, not routing): {put}"
        );
    }
}

/// The editor that owns the toggles calls the same route the handler registers.
/// The five switches moved out of `settings-agent-runtime.js` into
/// `settings-attendant-assist.js`; that module owns the load/save calls now.
/// A rename in either place fails here, which is the exact drift that left the
/// five switches without a writer (#3239).
#[test]
fn settings_agent_module_calls_the_registered_config_route() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let module = root.join("../botui/ui/suite/settings/settings-attendant-assist.js");
    let source = std::fs::read_to_string(&module).expect("settings attendant assist module");
    let called = panel_llm_paths(&source);
    assert!(
        called
            .iter()
            .any(|path| path.starts_with("/api/attendance/llm/config/")),
        "{} no longer calls /api/attendance/llm/config/…, so the toggles write \
         nothing; calls found: {called:?}",
        module.display()
    );
    let registered = botattendance::routes::llm_assist_route_paths();
    for path in called {
        // The module appends the bot reference to the literal, so the scan can
        // end on the separator; that segment is the `:bot_id` parameter.
        let shaped = if path.ends_with('/') {
            format!("{path}:param")
        } else {
            path.clone()
        };
        assert!(
            matches_registered(&shaped, registered),
            "the settings module calls {shaped} but configure_attendance_routes \
             registers {registered:?}"
        );
    }
}

/// Every `/api/attendance/llm…` literal in a JS source, deduplicated.
///
/// A string literal that ends in `/` and is immediately concatenated with a
/// variable (for example `"/api/attendance/llm/config/" + botId`) carries the
/// same dynamic segment a `${...}` template carries, so normalise it to
/// `:param` as well.
fn panel_llm_paths(source: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    let mut rest = source;
    while let Some(index) = rest.find("/api/attendance/llm") {
        let tail = &rest[index..];
        let end = tail
            .find(['"', '\'', '`', '?', ' ', '\\'])
            .unwrap_or(tail.len());
        let mut path = normalise_params(&tail[..end]);
        let delimiter = tail[end..].chars().next();
        let after = tail[end..].chars().skip(1).collect::<String>();
        let concatenated_param = matches!(delimiter, Some('"') | Some('\''))
            && path.ends_with('/')
            && after.trim_start().starts_with('+');
        if concatenated_param {
            path.push_str(":param");
        }
        if !paths.contains(&path) {
            paths.push(path);
        }
        rest = &tail[end..];
    }
    paths
}

/// `${conv?.bot_id || 'default'}` and `${sessionId}` become `:param`, the same
/// shape axum's path segments use.
fn normalise_params(path: &str) -> String {
    let mut normalised = String::new();
    let mut characters = path.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '$' && characters.peek() == Some(&'{') {
            characters.next();
            for inner in characters.by_ref() {
                if inner == '}' {
                    break;
                }
            }
            normalised.push_str(":param");
        } else {
            normalised.push(character);
        }
    }
    normalised
}

/// A registered template matches when every literal segment is equal and every
/// `:param` segment covers a non-empty value.
fn matches_registered(path: &str, registered: &[&str]) -> bool {
    registered.iter().any(|template| {
        let expected: Vec<&str> = template.split('/').collect();
        let observed: Vec<&str> = path.split('/').collect();
        expected.len() == observed.len()
            && expected
                .iter()
                .zip(observed.iter())
                .all(|(expected, observed)| {
                    expected == observed || (expected.starts_with(':') && !observed.is_empty())
                })
    })
}

#[test]
fn panel_param_normalisation_covers_both_spellings() {
    assert_eq!(
        normalise_params("/api/attendance/llm/summary/${sessionId}"),
        "/api/attendance/llm/summary/:param"
    );
    assert_eq!(
        normalise_params("/api/attendance/llm/config/${conv?.bot_id || "),
        "/api/attendance/llm/config/:param"
    );
}

#[test]
fn panel_llm_paths_normalises_concatenated_parameters() {
    assert_eq!(
        panel_llm_paths(r#"fetch("/api/attendance/llm/config/" + encodeURIComponent(id));"#),
        vec!["/api/attendance/llm/config/:param".to_string()]
    );
    assert_eq!(
        panel_llm_paths(r#"fetch("/api/attendance/llm/tips");"#),
        vec!["/api/attendance/llm/tips".to_string()]
    );
}

#[test]
fn matches_registered_distinguishes_paths() {
    let registered = ["/api/attendance/llm/summary/:session_id"];
    assert!(matches_registered(
        "/api/attendance/llm/summary/:param",
        &registered
    ));
    assert!(!matches_registered(
        "/api/attendance/llm/definitely-not-a-route",
        &registered
    ));
}
