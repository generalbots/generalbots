//! Route matching and end-to-end HTTP regressions for Paper (#4761).
//!
//! Axum 0.7 (matchit 0.7) uses `:param` placeholders. These tests exercise the
//! real router so a literal `{id}` route regresses immediately instead of only
//! failing in a deployed handler.

use crate::history::write_version;
use crate::state::{CallLlmFn, PaperState, S3DeleteFn, S3GetFn, S3ListFn, S3PutFn};
use crate::storage::save_document_to_drive;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use chrono::{TimeZone, Utc};
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::PgConnection;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

type Store = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn test_state() -> (Arc<PaperState>, Store) {
    let store: Store = Arc::default();
    let s3_put: S3PutFn = {
        let store = store.clone();
        Arc::new(move |bucket, key, data, _content_type| {
            let store = store.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .insert(format!("{bucket}/{key}"), data);
                Ok(())
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    };
    let s3_get: S3GetFn = {
        let store = store.clone();
        Arc::new(move |bucket, key| {
            let store = store.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .get(&format!("{bucket}/{key}"))
                    .cloned()
                    .ok_or_else(|| "404 Not Found".to_string())
            }) as std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Vec<u8>, String>> + Send>,
            >
        })
    };
    let s3_delete: S3DeleteFn = {
        let store = store.clone();
        Arc::new(move |bucket, key| {
            let store = store.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .remove(&format!("{bucket}/{key}"));
                Ok(())
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    };
    let s3_list: S3ListFn = {
        let store = store.clone();
        Arc::new(move |bucket, prefix| {
            let store = store.clone();
            let bucket = bucket.to_string();
            let prefix = prefix.to_string();
            Box::pin(async move {
                let needle = format!("{bucket}/{prefix}");
                let objects = store.lock().map_err(|error| error.to_string())?;
                let mut keys: Vec<String> = objects
                    .keys()
                    .filter(|key| key.starts_with(&needle))
                    .map(|key| key[bucket.len() + 1..].to_string())
                    .collect();
                keys.sort();
                Ok(keys)
            }) as std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Vec<String>, String>> + Send>,
            >
        })
    };
    let call_llm: CallLlmFn = Arc::new(|_prompt, context| {
        let context = context.to_string();
        Box::pin(async move { Ok::<String, String>(format!("Improved: {context}")) })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send>>
    });
    let manager = ConnectionManager::<PgConnection>::new("postgres://localhost/unused");
    let conn = Pool::builder().max_size(1).build_unchecked(manager);
    (
        Arc::new(PaperState {
            conn,
            bucket_name: "test-bot.gbai".to_string(),
            s3_put,
            s3_get,
            s3_delete,
            s3_list,
            call_llm,
        }),
        store,
    )
}

async fn as_alice(
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request
        .extensions_mut()
        .insert(crate::auth::PaperUser::new("user-a", "Alice"));
    next.run(request).await
}

fn app(state: Arc<PaperState>) -> Router {
    crate::configure_paper_routes()
        .layer(axum::middleware::from_fn(as_alice))
        .with_state(state)
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    accept: Option<&str>,
    json: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(accept) = accept {
        builder = builder.header(header::ACCEPT, accept);
    }
    let body = match json {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body")
        .to_vec();
    (status, headers, bytes)
}

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("json body")
}

#[test]
fn dynamic_route_constants_use_axum_07_colon_parameters() {
    assert_eq!(crate::PAPER_BY_ID, "/api/ui/paper/:id");
    assert_eq!(crate::PAPER_DELETE, "/api/ui/paper/delete/:id");
    assert_eq!(crate::PAPER_HISTORY, "/api/ui/paper/history/:id");
    assert_eq!(crate::PAPER_VERSION, "/api/ui/paper/version/:id/:version");
    assert_eq!(crate::PAPER_RESTORE, "/api/ui/paper/restore/:id/:version");
    for path in [
        crate::PAPER_BY_ID,
        crate::PAPER_DELETE,
        crate::PAPER_HISTORY,
        crate::PAPER_VERSION,
        crate::PAPER_RESTORE,
    ] {
        assert!(!path.contains('{'), "route still uses axum 0.8 braces: {path}");
    }
}

#[tokio::test]
async fn dynamic_paper_routes_match_and_round_trip() {
    let (state, store) = test_state();
    save_document_to_drive(&state, "user-a", "doc-a", "Meeting notes", "# body", false)
        .await
        .expect("seed document");
    write_version(
        &state,
        "user-a",
        "doc-a",
        "v1",
        "Meeting notes",
        "# old body",
        Utc.with_ymd_and_hms(2026, 1, 13, 9, 0, 0)
            .single()
            .expect("timestamp"),
    )
    .await
    .expect("seed version");
    let app = app(state.clone());

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/doc-a",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let doc = json_body(&body);
    assert_eq!(doc["id"], "doc-a");
    assert_eq!(doc["title"], "Meeting notes");
    assert_eq!(doc["content"], "# body");

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/history/doc-a",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let versions = json_body(&body);
    assert_eq!(versions.as_array().expect("versions array").len(), 1);
    assert_eq!(versions[0]["version"], "v1");

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/version/doc-a/v1",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["content"], "# old body");

    let (status, _headers, body) = call(
        &app,
        "POST",
        "/api/ui/paper/restore/doc-a/v1",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["ok"], true);
    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/doc-a",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["content"], "# old body");

    let (status, _headers, body) = call(
        &app,
        "POST",
        "/api/ui/paper/delete/doc-a",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["ok"], true);

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/doc-a",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error_key"], "paper-document-not-found");

    let remaining: Vec<String> = store
        .lock()
        .expect("store lock")
        .keys()
        .filter(|key| key.contains("/papers/") && key.contains("doc-a"))
        .cloned()
        .collect();
    assert!(
        remaining.is_empty(),
        "delete removes the current document, metadata and history: {remaining:?}"
    );
}

#[tokio::test]
async fn static_paper_routes_are_not_captured_by_the_document_id_route() {
    let (state, _store) = test_state();
    let app = app(state.clone());

    let (status, _headers, body) = call(
        &app,
        "POST",
        "/api/ui/paper/new",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let created = json_body(&body);
    let id = created["id"].as_str().expect("created id").to_string();

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/list",
        Some("text/html"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list = String::from_utf8_lossy(&body);
    assert!(list.contains(&format!("data-id=\"{id}\"")), "list route kept: {list}");

    let (status, _headers, body) = call(&app, "POST", "/api/ui/paper/new", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("/api/ui/paper/"), "fallback opens the created document: {html}");
    assert!(!html.contains(":id"), "created document URL keeps the literal placeholder: {html}");
    assert!(!html.contains("{id}"), "created document URL keeps brace syntax: {html}");
}

#[tokio::test]
async fn ai_actions_and_pdf_docx_exports_keep_working() {
    let (state, _store) = test_state();
    save_document_to_drive(&state, "user-a", "doc-a", "Meeting notes", "Hello world", false)
        .await
        .expect("seed document");
    let app = app(state.clone());

    let (status, _headers, body) = call(
        &app,
        "POST",
        "/api/ui/paper/ai/improve",
        Some("application/json"),
        Some(serde_json::json!({ "text": "bad english" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let improved = json_body(&body);
    assert_eq!(improved["ok"], true);
    assert_eq!(improved["result"], "Improved: bad english");

    let (status, _headers, body) = call(
        &app,
        "POST",
        "/api/ui/paper/ai/custom",
        Some("application/json"),
        Some(serde_json::json!({ "text": "hello", "prompt": "make formal" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["result"], "Improved: hello");

    let (status, headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/export/pdf?id=doc-a",
        Some("application/pdf"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/pdf")
    );
    assert!(body.starts_with(b"%PDF"), "PDF builder keeps the PDF signature");

    let (status, headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/export/docx?id=doc-a",
        Some("application/octet-stream"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .contains("wordprocessingml"));
    assert!(body.starts_with(b"PK"), "DOCX builder keeps the ZIP signature");

    let (status, _headers, body) = call(
        &app,
        "GET",
        "/api/ui/paper/export/pdf",
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error_key"], "paper-export-save-first");
}
