//! Deterministic fixture contract for the Paper sample tenant.

use super::*;
use crate::state::{PaperState, S3DeleteFn, S3GetFn, S3ListFn, S3PutFn};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn test_state() -> (Arc<PaperState>, Arc<Mutex<HashMap<String, Vec<u8>>>>) {
    let store: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
    let s3_put: S3PutFn = {
        let store = store.clone();
        Arc::new(move |bucket, key, data, _content_type| {
            let store = store.clone();
            let path = format!("{bucket}/{key}");
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .insert(path, data);
                Ok(())
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    };
    let s3_get: S3GetFn = {
        let store = store.clone();
        Arc::new(move |bucket, key| {
            let store = store.clone();
            let path = format!("{bucket}/{key}");
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .get(&path)
                    .cloned()
                    .ok_or_else(|| "404 Not Found".to_string())
            }) as std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Vec<u8>, String>> + Send>,
            >
        })
    };
    let s3_delete: S3DeleteFn = Arc::new(|_bucket, _key| {
        Box::pin(async { Ok(()) })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
    });
    let s3_list: S3ListFn = Arc::new(|_bucket, _prefix| {
        Box::pin(async { Ok(Vec::<String>::new()) })
            as std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Vec<String>, String>> + Send>,
            >
    });
    let call_llm: crate::state::CallLlmFn = Arc::new(|_prompt, _context| {
        Box::pin(async { Err("no llm".to_string()) })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send>>
    });
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://localhost/unused",
    );
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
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

fn scope<'a>(branch: &'a str, locale: &'a str) -> PaperSeedScope<'a> {
    PaperSeedScope {
        tenant_id: "70000000-0000-0000-0000-000000000001",
        branch_id: branch,
        owner_id: "70000000-0000-0000-0000-000000000010",
        locale,
    }
}

#[tokio::test]
async fn seed_is_idempotent_and_keeps_objects_under_the_owner_prefix() {
    let (state, store) = test_state();
    let first = seed_paper_fixture_for_state(&state, &scope("branch-a", "pt-BR"))
        .await
        .expect("first seed");
    assert_eq!(first.documents, 2);
    assert_eq!(first.named_documents, 1);
    assert_eq!(first.versions, 2);
    assert_eq!(first.created, 5);

    let keys_after_first: Vec<String> = store
        .lock()
        .expect("store lock")
        .keys()
        .cloned()
        .collect();
    let second = seed_paper_fixture_for_state(&state, &scope("branch-a", "pt-BR"))
        .await
        .expect("second seed");
    assert_eq!(second.created, 0);
    let keys_after_second: Vec<String> = store
        .lock()
        .expect("store lock")
        .keys()
        .cloned()
        .collect();
    assert_eq!(keys_after_first.len(), keys_after_second.len());
    for key in &keys_after_second {
        assert!(
            key.contains("/users/70000000-0000-0000-0000-000000000010/papers/"),
            "seeded object escaped owner prefix: {key}"
        );
    }
}

#[tokio::test]
async fn ids_are_branch_scoped() {
    let a = scope("branch-a", "en");
    let b = scope("branch-b", "en");
    assert_eq!(fixture_id(&a, "welcome"), fixture_id(&a, "welcome"));
    assert_ne!(fixture_id(&a, "welcome"), fixture_id(&b, "welcome"));
    assert!(fixture_id(&a, "welcome").starts_with("paper-"));
}

#[tokio::test]
async fn fixture_copy_localizes_and_falls_back_to_english() {
    assert_eq!(fixture_copy("pt-BR").welcome_title, "Boas-vindas ao Paper");
    assert_eq!(fixture_copy("ja").welcome_title, "Paper へようこそ");
    assert_eq!(fixture_copy("en").welcome_title, "Welcome to Paper");
    assert_eq!(fixture_copy("pt-BR").meeting_title, "Notas da reunião de exemplo");
}
