//! Offline persistence, metadata, search and version-history tests.

use super::*;
use crate::history::{list_versions, load_version};
use crate::state::{CallLlmFn, S3DeleteFn, S3GetFn, S3ListFn, S3PutFn};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Store = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn test_state() -> (Arc<PaperState>, Store) {
    let store: Store = Arc::default();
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
    let s3_delete: S3DeleteFn = {
        let store = store.clone();
        Arc::new(move |bucket, key| {
            let store = store.clone();
            let path = format!("{bucket}/{key}");
            Box::pin(async move {
                store
                    .lock()
                    .map_err(|error| error.to_string())?
                    .remove(&path);
                Ok(())
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    };
    let s3_list: S3ListFn = {
        let store = store.clone();
        Arc::new(move |bucket, prefix| {
            let store = store.clone();
            let needle = format!("{bucket}/{prefix}");
            Box::pin(async move {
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

#[tokio::test]
async fn save_keeps_title_timestamps_and_word_count_in_metadata() {
    let (state, _store) = test_state();
    save_document_to_drive(&state, "user-a", "doc-1", "My titled doc", "hello world", false)
        .await
        .expect("save");
    let docs = list_documents_from_drive(&state, "user-a")
        .await
        .expect("list");
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].title, "My titled doc");
    assert_eq!(docs[0].word_count, 2);
    let loaded = load_document_from_drive(&state, "user-a", "doc-1")
        .await
        .expect("load")
        .expect("document");
    assert_eq!(loaded.title, "My titled doc");
    assert_eq!(loaded.content, "hello world");
}

#[tokio::test]
async fn save_snapshots_history_and_restore_keeps_both_revisions() {
    let (state, _store) = test_state();
    save_document_to_drive(&state, "user-a", "doc-1", "Doc", "first body", false)
        .await
        .expect("first");
    save_document_to_drive(&state, "user-a", "doc-1", "Doc", "second body", false)
        .await
        .expect("second");
    let versions = list_versions(&state, "user-a", "doc-1")
        .await
        .expect("history");
    assert_eq!(versions.len(), 1);
    let found = load_version(&state, "user-a", "doc-1", &versions[0].version)
        .await
        .expect("load version")
        .expect("version exists");
    assert_eq!(found.content, "first body");
    // Another owner cannot see the history.
    assert!(list_versions(&state, "user-b", "doc-1")
        .await
        .expect("other history")
        .is_empty());
}

#[tokio::test]
async fn search_matches_titles_and_body_text() {
    let (state, _store) = test_state();
    save_document_to_drive(&state, "user-a", "doc-1", "Quarterly plan", "alpha beta", false)
        .await
        .expect("save");
    let by_title = search_documents_from_drive(&state, "user-a", "quarterly")
        .await
        .expect("search title");
    assert_eq!(by_title.len(), 1);
    let by_body = search_documents_from_drive(&state, "user-a", "BETA")
        .await
        .expect("search body");
    assert_eq!(by_body.len(), 1);
    let none = search_documents_from_drive(&state, "user-a", "zzz")
        .await
        .expect("search none");
    assert!(none.is_empty());
}

#[tokio::test]
async fn named_copies_are_listed_opened_and_deleted_by_id() {
    let (state, _store) = test_state();
    save_document_to_drive(&state, "user-a", "copy-1", "Meeting Copy", "agenda", true)
        .await
        .expect("save named");
    let docs = list_documents_from_drive(&state, "user-a")
        .await
        .expect("list");
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].id, "copy-1");
    assert_eq!(docs[0].storage_type, "named");
    let loaded = load_document_from_drive(&state, "user-a", "copy-1")
        .await
        .expect("load named")
        .expect("named exists");
    assert_eq!(loaded.content, "agenda");
    delete_document_from_drive(&state, "user-a", "copy-1")
        .await
        .expect("delete named");
    assert!(load_document_from_drive(&state, "user-a", "copy-1")
        .await
        .expect("load after delete")
        .is_none());
}

#[tokio::test]
async fn unsafe_ids_are_rejected() {
    let (state, _store) = test_state();
    assert!(save_document_to_drive(&state, "user-a", "../escape", "T", "x", false)
        .await
        .is_err());
    assert!(load_document_from_drive(&state, "user-a", "../../other")
        .await
        .expect("load")
        .is_none());
    assert!(delete_document_from_drive(&state, "user-a", "../escape")
        .await
        .is_err());
}
