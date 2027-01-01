//! #3734 — the Drive PPTX reopen failure paths. A reopen that cannot read the
//! edited deck must keep that deck and its preserved package byte for byte,
//! write nothing and answer a retryable failure. Timeout and malformed JSON are
//! both read failures, never absence.
//!
//! Kept in its own file so `import_persistence_tests.rs` and this module stay
//! inside the repository size limit.

use super::*;
use super::super::persist_import;
use crate::storage::{
    create_new_presentation, get_presentation_pptx_path, get_user_presentations_path,
    save_presentation_to_drive,
};
use crate::types::Presentation;

async fn seed_edited_deck(drive: &MemoryDrive, id: &str) -> (String, Vec<u8>, String, Vec<u8>) {
    let mut deck = crate::storage::create_new_presentation("user-a");
    deck.id = id.to_string();
    deck.name = "Edited deck".to_string();
    save_presentation_to_drive(drive, "user-a", &deck)
        .await
        .expect("seed edited deck");
    let path = format!("{}/{id}.json", get_user_presentations_path("user-a"));
    let key = format!("gbo/{path}");
    let before = drive.get(&key).expect("seeded deck bytes");
    let package_path = get_presentation_pptx_path("user-a", id);
    let package = b"preserved-original-package".to_vec();
    drive
        .put_object("gbo", &package_path, package.clone(), "application/octet-stream")
        .await
        .expect("seed preserved package");
    (key, before, format!("gbo/{package_path}"), package)
}

async fn reopen(drive: MemoryDrive) -> (StatusCode, serde_json::Value) {
    install_clean_scanner();
    let app = import_app(slides_state(drive));
    let response = app
        .oneshot(multipart_request(
            "deck.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            &pptx_fixture(false),
        ))
        .await
        .expect("reopen response");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("reopen body");
    let body: serde_json::Value = serde_json::from_slice(&body).expect("reopen JSON");
    (status, body)
}

#[tokio::test]
async fn a_reopen_read_failure_preserves_the_deck_package_and_writes() {
    let drive = MemoryDrive::default();
    let id = super::super::stable_source_id("notes", "deck.pptx");
    let (key, before, package_key, package) = seed_edited_deck(&drive, &id).await;
    let keys_before = drive.keys();

    drive.fail_reads_after(0);
    let (status, body) = reopen(drive.clone()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);

    let after = drive.get(&key).expect("stored deck must still exist");
    assert_eq!(after, before, "the edited deck must not be replaced");
    let stored: Presentation = serde_json::from_slice(&after).expect("stored deck JSON");
    assert_eq!(stored.name, "Edited deck");
    assert_eq!(
        drive.get(&package_key),
        Some(package),
        "the preserved PPTX must not be overwritten or deleted"
    );
    assert_eq!(
        drive.keys(),
        keys_before,
        "a failed reopen must not write or delete any object"
    );
}

#[tokio::test]
async fn a_reopen_malformed_deck_preserves_the_deck_package_and_writes() {
    let drive = MemoryDrive::default();
    let id = super::super::stable_source_id("notes", "deck.pptx");
    let path = format!("{}/{id}.json", get_user_presentations_path("user-a"));
    let key = format!("gbo/{path}");
    let broken = b"{ this is not a presentation".to_vec();
    drive
        .put_object("gbo", &path, broken.clone(), "application/json")
        .await
        .expect("seed malformed deck");
    let package_path = get_presentation_pptx_path("user-a", &id);
    let package = b"preserved-original-package".to_vec();
    drive
        .put_object("gbo", &package_path, package.clone(), "application/octet-stream")
        .await
        .expect("seed preserved package");
    let keys_before = drive.keys();

    let (status, body) = reopen(drive.clone()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);
    assert_eq!(
        drive.get(&key),
        Some(broken),
        "a parse failure must not be rewritten as an imported deck"
    );
    assert_eq!(
        drive.get(&format!("gbo/{package_path}")),
        Some(package),
        "a parse failure must not touch the preserved package"
    );
    assert_eq!(
        drive.keys(),
        keys_before,
        "a parse failure must not write or delete any object"
    );
}

#[tokio::test]
async fn a_reopen_timed_out_read_keeps_the_edited_deck() {
    let drive = MemoryDrive::default();
    let id = super::super::stable_source_id("notes", "deck.pptx");
    let (key, before, package_key, package) = seed_edited_deck(&drive, &id).await;
    let keys_before = drive.keys();

    drive.fail_reads_after_with(0, "request timed out after 30s");
    let (status, body) = reopen(drive.clone()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);
    assert_eq!(
        drive.get(&key).expect("stored deck must still exist"),
        before,
        "a timed-out read must not replace the edited deck"
    );
    assert_eq!(
        drive.get(&package_key),
        Some(package),
        "a timed-out read must not touch the preserved package"
    );
    assert_eq!(
        drive.keys(),
        keys_before,
        "a timed-out read must not write or delete any object"
    );
}

/// #3734 — a new import writes the package before the metadata row. When the
/// metadata write fails, a package that was already on Drive must be restored
/// byte for byte, not deleted as if this import had created it.
#[tokio::test]
async fn a_new_import_metadata_failure_restores_the_previous_package() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    let path = get_presentation_pptx_path("user-a", &deck.id);
    let previous = b"previous-package".to_vec();
    drive
        .put_object("gbo", &path, previous.clone(), "application/octet-stream")
        .await
        .expect("seed previous package");
    drive.fail_json_writes();

    let result = persist_import(
        Some(&drive),
        "user-a",
        &deck,
        Some(&b"new-package"[..]),
        Vec::new(),
        true,
    )
    .await;
    let (status, _body) = result.err().expect("a metadata failure must not answer success");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        drive.get(&format!("gbo/{path}")),
        Some(previous),
        "the previous package must be restored byte for byte"
    );
    let deck_key = format!("gbo/{}/{}.json", get_user_presentations_path("user-a"), deck.id);
    assert!(
        drive.get(&deck_key).is_none(),
        "a failed metadata write must not leave a deck row"
    );
}
