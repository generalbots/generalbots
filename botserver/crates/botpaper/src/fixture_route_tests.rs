//! HTTP regressions for the release-safe Paper fixture route (#4761).

use crate::state::{CallLlmFn, PaperState, S3DeleteFn, S3GetFn, S3ListFn, S3PutFn};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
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
    let call_llm: CallLlmFn = Arc::new(|_prompt, _context| {
        Box::pin(async { Err("no llm".to_string()) })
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

async fn as_bob(
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request
        .extensions_mut()
        .insert(crate::auth::PaperUser::new("user-b", "Bob"));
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

async fn call_with_headers(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body")
        .to_vec();
    (status, bytes)
}

fn owner_keys(store: &Store, owner: &str) -> Vec<String> {
    let needle = format!("/users/{owner}/papers/");
    let mut keys: Vec<String> = store
        .lock()
        .expect("store lock")
        .keys()
        .filter(|key| key.contains(&needle))
        .cloned()
        .collect();
    keys.sort();
    keys
}

fn current_document_id(store: &Store, owner: &str) -> String {
    let needle = format!("/users/{owner}/papers/current/");
    let keys = store.lock().expect("store lock");
    keys.keys()
        .find_map(|key| {
            let rest = key.split_once(&needle)?.1;
            rest.strip_suffix(".md").map(str::to_string)
        })
        .expect("seeded current document")
}

#[tokio::test]
async fn fixture_route_requires_auth_and_is_scoped_idempotent() {
    let (state, store) = test_state();
    let unauthenticated = crate::configure_paper_routes().with_state(state.clone());
    let (status, _body) = call_with_headers(
        &unauthenticated,
        "POST",
        "/api/ui/paper/fixture?branch_id=branch-a&locale=pt-BR",
        &[("accept", "application/json")],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let app = app(state.clone());
    let (status, body) = call_with_headers(
        &app,
        "POST",
        "/api/ui/paper/fixture?branch_id=branch-a&locale=pt-BR",
        &[("accept", "application/json")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let first = json_body(&body);
    assert_eq!(first["fixture"], "paper-mvp");
    assert_eq!(first["branch_id"], "branch-a");
    assert_eq!(first["locale"], "pt-BR");
    assert_eq!(first["documents"], 2);
    assert_eq!(first["named_documents"], 1);
    assert_eq!(first["versions"], 2);
    assert_eq!(first["created"], 5);
    let alice_keys = owner_keys(&store, "user-a");
    assert_eq!(alice_keys.len(), 8, "seeded objects stay under owner prefix: {alice_keys:?}");
    let alice_id = current_document_id(&store, "user-a");
    let alice_list = call(&app, "GET", "/api/ui/paper/list", Some("text/html"), None).await;
    assert_eq!(alice_list.0, StatusCode::OK);
    let list_html = String::from_utf8_lossy(&alice_list.2);
    assert!(list_html.contains("Boas-vindas ao Paper"), "localized fixture listed: {list_html}");
    assert_eq!(list_html.matches("data-paper-open=\"1\"").count(), 3);

    let (status, body) = call_with_headers(
        &app,
        "POST",
        "/api/ui/paper/fixture?branch_id=branch-a&locale=en",
        &[("accept", "application/json")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let second = json_body(&body);
    assert_eq!(second["created"], 0, "rerun creates no duplicate objects");
    assert_eq!(second["locale"], "en");
    assert_eq!(owner_keys(&store, "user-a"), alice_keys);

    let bob_app = crate::configure_paper_routes()
        .layer(axum::middleware::from_fn(as_bob))
        .with_state(state.clone());
    let bob_get_alice = call(
        &bob_app,
        "GET",
        &format!("/api/ui/paper/{alice_id}"),
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(bob_get_alice.0, StatusCode::NOT_FOUND, "foreign owner is isolated");

    let (status, body) = call_with_headers(
        &bob_app,
        "POST",
        "/api/ui/paper/fixture?branch_id=branch-a&locale=en",
        &[("accept", "application/json")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["created"], 5);
    assert_eq!(owner_keys(&store, "user-a"), alice_keys, "Bob seed leaves Alice objects untouched");
    let bob_keys = owner_keys(&store, "user-b");
    assert_eq!(bob_keys.len(), 8);
    assert!(!bob_keys.iter().any(|key| key.contains(&alice_id)), "owner-scoped ids differ");
    assert_eq!(
        call(
            &bob_app,
            "GET",
            &format!("/api/ui/paper/{alice_id}"),
            Some("application/json"),
            None,
        )
        .await
        .0,
        StatusCode::NOT_FOUND,
    );
}

#[tokio::test]
async fn fixture_route_uses_accept_language_and_sanitizes_branch_query() {
    let (state, store) = test_state();
    let app = app(state.clone());
    let (status, body) = call_with_headers(
        &app,
        "POST",
        "/api/ui/paper/fixture",
        &[("accept", "application/json"), ("accept-language", "ja-JP,en;q=0.8")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let seeded = json_body(&body);
    assert_eq!(seeded["locale"], "ja");
    assert_eq!(seeded["branch_id"], "personal");
    let list = call(&app, "GET", "/api/ui/paper/list", Some("text/html"), None).await;
    let html = String::from_utf8_lossy(&list.2);
    assert!(html.contains("Paper へようこそ"), "Accept-Language localizes fixture: {html}");

    let (status, body) = call_with_headers(
        &app,
        "POST",
        "/api/ui/paper/fixture?branch_id=../escape&locale=en",
        &[("accept", "application/json")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["branch_id"], "personal");
    assert_eq!(owner_keys(&store, "user-a").len(), 8, "invalid branch does not create duplicates");
}
