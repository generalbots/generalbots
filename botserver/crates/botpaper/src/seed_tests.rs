//! Deterministic fixture contract for the Paper sample tenant.

use super::*;
use crate::history::{list_versions, load_version};
use crate::state::{PaperState, S3DeleteFn, S3GetFn, S3ListFn, S3PutFn};
use crate::storage::{list_documents_from_drive, load_document_from_drive};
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
    assert_eq!(keys_after_first.len(), 8, "current, named, metadata and history objects: {keys_after_first:?}");
    let scoped = scope("branch-a", "pt-BR");
    let welcome_id = fixture_id(&scoped, "welcome");
    let brief_id = fixture_id(&scoped, "brief");
    for suffix in [
        format!("papers/current/{welcome_id}.md"),
        format!("papers/current/{welcome_id}.metadata.json"),
        format!("papers/current/{brief_id}.md"),
        format!("papers/current/{brief_id}.metadata.json"),
    ] {
        assert!(
            keys_after_first
                .iter()
                .any(|key| key.ends_with(&format!("/users/70000000-0000-0000-0000-000000000010/{suffix}"))),
            "missing seeded object {suffix}: {keys_after_first:?}"
        );
    }
    let named_folder = format!(
        "{}-{}",
        safe_named_folder(fixture_copy("pt-BR").meeting_title),
        &scope_hash(&scoped, "meeting")[..6]
    );
    for suffix in [
        format!("papers/named/{named_folder}/document.md"),
        format!("papers/named/{named_folder}/metadata.json"),
    ] {
        assert!(
            keys_after_first
                .iter()
                .any(|key| key.ends_with(&format!("/users/70000000-0000-0000-0000-000000000010/{suffix}"))),
            "missing seeded named object {suffix}: {keys_after_first:?}"
        );
    }
    assert_eq!(
        keys_after_first
            .iter()
            .filter(|key| key.contains("/papers/history/"))
            .count(),
        2
    );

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
async fn seeded_documents_are_listed_opened_and_keep_version_history() {
    let (state, _store) = test_state();
    let scoped = scope("branch-a", "en");
    seed_paper_fixture_for_state(&state, &scoped)
        .await
        .expect("seed");

    let docs = list_documents_from_drive(&state, scoped.owner_id)
        .await
        .expect("list seeded documents");
    assert_eq!(docs.len(), 3, "two current documents and one named copy");
    assert_eq!(
        docs.iter().filter(|doc| doc.storage_type == "current").count(),
        2
    );
    assert_eq!(
        docs.iter().filter(|doc| doc.storage_type == "named").count(),
        1
    );

    let welcome_id = fixture_id(&scoped, "welcome");
    let welcome = load_document_from_drive(&state, scoped.owner_id, &welcome_id)
        .await
        .expect("load welcome")
        .expect("welcome document exists");
    let copy = fixture_copy("en");
    assert_eq!(welcome.title, copy.welcome_title);
    assert!(welcome.content.contains(copy.welcome_intro));

    let meeting_id = fixture_id(&scoped, "meeting");
    let meeting = load_document_from_drive(&state, scoped.owner_id, &meeting_id)
        .await
        .expect("load named meeting")
        .expect("named meeting exists");
    assert_eq!(meeting.title, copy.meeting_title);
    assert!(meeting.storage_path.contains("/named/"));

    let versions = list_versions(&state, scoped.owner_id, &welcome_id)
        .await
        .expect("seeded history");
    assert_eq!(versions.len(), 2);
    let first = load_version(&state, scoped.owner_id, &welcome_id, &versions[0].version)
        .await
        .expect("load seeded version")
        .expect("seeded version exists");
    assert!(!first.content.trim().is_empty());

    let other = PaperSeedScope {
        tenant_id: scoped.tenant_id,
        branch_id: "branch-b",
        owner_id: "70000000-0000-0000-0000-000000000099",
        locale: "en",
    };
    assert_ne!(
        fixture_id(&scoped, "welcome"),
        fixture_id(&other, "welcome")
    );
    assert!(list_documents_from_drive(&state, other.owner_id)
        .await
        .expect("other owner list")
        .is_empty());
}

#[test]
fn sample_boot_wires_the_paper_fixture_for_the_sample_tenant() {
    let boot = include_str!("../../../src/main_body.rs");
    assert!(boot.contains("seed_paper_fixture_drive"));
    assert!(boot.contains("botsampledata::sample::SAMPLE_USER_ID"));
    assert!(boot.contains("botsampledata::sample::SAMPLE_TENANT_ID"));
    assert!(boot.contains("botsampledata::sample::SAMPLE_BRANCH_ID"));
    assert!(boot.contains("GB_ALLOW_SAMPLEDATA"));
}

#[tokio::test]
async fn ids_are_branch_and_owner_scoped() {
    let a = scope("branch-a", "en");
    let b = scope("branch-b", "en");
    let other_owner = PaperSeedScope {
        tenant_id: a.tenant_id,
        branch_id: a.branch_id,
        owner_id: "70000000-0000-0000-0000-000000000011",
        locale: a.locale,
    };
    assert_eq!(fixture_id(&a, "welcome"), fixture_id(&a, "welcome"));
    assert_ne!(fixture_id(&a, "welcome"), fixture_id(&b, "welcome"));
    assert_ne!(fixture_id(&a, "welcome"), fixture_id(&other_owner, "welcome"));
    assert!(fixture_id(&a, "welcome").starts_with("paper-"));
}

#[tokio::test]
async fn fixture_copy_localizes_and_falls_back_to_english() {
    assert_eq!(fixture_copy("pt-BR").welcome_title, "Boas-vindas ao Paper");
    assert_eq!(fixture_copy("ja").welcome_title, "Paper へようこそ");
    assert_eq!(fixture_copy("en").welcome_title, "Welcome to Paper");
    assert_eq!(fixture_copy("pt-BR").meeting_title, "Notas da reunião de exemplo");
}
