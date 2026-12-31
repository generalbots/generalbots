//! #4201 — source version/digest reconciliation on Drive PPTX reopens:
//! same-version reuse, clean refresh, changed-with-pending-work conflict,
//! transient package read failure and inaccessible vs missing storage errors.

use super::*;
use crate::storage::{
    content_digest, get_presentation_pptx_path, get_presentation_source_path,
    get_user_presentations_path, list_presentations_from_drive, load_presentation_by_id,
    save_presentation_to_drive,
};
use crate::types::Presentation;
use axum::http::StatusCode;

async fn parse(response: axum::response::Response) -> (StatusCode, serde_json::Value) {
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body");
    let value: serde_json::Value = serde_json::from_slice(&body).expect("response JSON");
    (status, value)
}

fn variant_fixture(marker: &str) -> Vec<u8> {
    zip_with(&[
        (
            "[Content_Types].xml",
            b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>"
                .to_vec(),
        ),
        (
            "ppt/presentation.xml",
            b"<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldIdLst/></p:presentation>"
                .to_vec(),
        ),
        (
            "ppt/slides/slide1.xml",
            format!("<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><!-- {marker} --></p:cSld></p:sld>").into_bytes(),
        ),
    ])
}

async fn run_import(drive: MemoryDrive, bytes: &[u8]) -> (StatusCode, serde_json::Value) {
    install_clean_scanner();
    let app = import_app(slides_state(drive));
    let response = app
        .oneshot(multipart_request(
            "deck.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            bytes,
        ))
        .await
        .expect("import response");
    parse(response).await
}

#[tokio::test]
async fn same_version_reopen_resumes_without_overwriting_the_package_or_duplicating_the_deck() {
    let drive = MemoryDrive::default();
    let bytes = pptx_fixture(false);
    let (status, first) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["source_state"], "created");
    assert_eq!(first["source_changed"], false);
    let id = first["id"].as_str().expect("presentation id").to_string();
    let digest = content_digest(&bytes);
    assert_eq!(first["source_digest"].as_str(), Some(digest.as_str()));

    let package_path = get_presentation_pptx_path("user-a", &id);
    let marker = b"preserved-edited-package".to_vec();
    drive
        .put_object("gbo", &package_path, marker.clone(), "application/octet-stream")
        .await
        .expect("seed kept package marker");

    let (status, second) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["id"], id, "no duplicate deck for an unchanged source");
    assert_eq!(second["source_state"], "resumed");
    assert_eq!(second["source_changed"], false);
    assert_eq!(second["source_digest"].as_str(), Some(digest.as_str()));
    assert_eq!(
        drive.get(&format!("gbo/{package_path}")),
        Some(marker),
        "a same-version reopen must preserve the kept package"
    );
    let listed = list_presentations_from_drive(&drive, "user-a")
        .await
        .expect("list");
    assert_eq!(listed.len(), 1, "source sidecar must not be listed as a deck");
    assert_eq!(listed[0].id, id);
}

#[tokio::test]
async fn a_changed_clean_source_refreshes_the_deck_package_and_baseline() {
    let drive = MemoryDrive::default();
    let first_bytes = variant_fixture("Version A");
    let second_bytes = variant_fixture("Version B");
    let (status, first) = run_import(drive.clone(), &first_bytes).await;
    assert_eq!(status, StatusCode::OK);
    let id = first["id"].as_str().expect("presentation id").to_string();
    let first_digest = content_digest(&first_bytes);
    let second_digest = content_digest(&second_bytes);
    assert_eq!(first["source_digest"].as_str(), Some(first_digest.as_str()));
    assert_eq!(first["pending_edits"], false);

    let (status, second) = run_import(drive.clone(), &second_bytes).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["id"], id);
    assert_eq!(second["source_state"], "refreshed");
    assert_eq!(second["source_changed"], true);
    assert_eq!(second["source_digest"].as_str(), Some(second_digest.as_str()));
    assert_eq!(second["pending_edits"], false);
    let package_path = get_presentation_pptx_path("user-a", &id);
    assert_eq!(
        drive
            .get(&format!("gbo/{package_path}"))
            .expect("refreshed package"),
        second_bytes,
        "a clean changed source must replace the kept package with the new sanitized one"
    );
    let binding = crate::storage::load_source_binding(&drive, "user-a", &id)
        .await
        .expect("binding read")
        .expect("binding present");
    let stored_digest = binding.digest.clone().unwrap_or_default();
    assert_eq!(stored_digest, second_digest);
    assert_eq!(binding.model_revision, binding.baseline_revision);
    let listed = list_presentations_from_drive(&drive, "user-a")
        .await
        .expect("list");
    assert_eq!(listed.len(), 1, "refresh must not duplicate the deck");
}

#[tokio::test]
async fn changed_source_with_pending_work_returns_conflict_options_and_mixes_nothing() {
    let drive = MemoryDrive::default();
    let first_bytes = variant_fixture("Version A");
    let second_bytes = variant_fixture("Version B");
    let (status, first) = run_import(drive.clone(), &first_bytes).await;
    assert_eq!(status, StatusCode::OK);
    let id = first["id"].as_str().expect("presentation id").to_string();

    let mut edited = load_presentation_by_id(&drive, "user-a", &id)
        .await
        .expect("stored deck");
    edited.name = "Edited in Slides".to_string();
    edited.updated_at = edited.updated_at + chrono::Duration::seconds(5);
    save_presentation_to_drive(&drive, "user-a", &edited)
        .await
        .expect("seed pending edit");
    let deck_key = format!(
        "gbo/{}/{id}.json",
        get_user_presentations_path("user-a")
    );
    let package_key = format!(
        "gbo/{}",
        get_presentation_pptx_path("user-a", &id)
    );
    let deck_before = drive.get(&deck_key).expect("edited deck bytes");
    let package_before = drive.get(&package_key).expect("package bytes");
    let keys_before = drive.keys();

    let (status, conflict) = run_import(drive.clone(), &second_bytes).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["code"], "source_changed_conflict");
    let first_digest = content_digest(&first_bytes);
    let second_digest = content_digest(&second_bytes);
    assert_eq!(conflict["retryable"], false);
    assert_eq!(conflict["stored_digest"].as_str(), Some(first_digest.as_str()));
    assert_eq!(conflict["incoming_digest"].as_str(), Some(second_digest.as_str()));
    assert_eq!(conflict["pending_edits"], true);
    let options = conflict["options"].as_array().expect("conflict options");
    for expected in ["review_changes", "reload_from_drive", "save_my_copy"] {
        assert!(
            options.iter().any(|option| option == expected),
            "missing conflict option {expected}"
        );
    }
    assert_eq!(drive.get(&deck_key), Some(deck_before), "edited deck kept");
    assert_eq!(
        drive.get(&package_key),
        Some(package_before),
        "old package kept"
    );
    assert_eq!(drive.keys(), keys_before, "conflict must write nothing");
    let stored: Presentation = serde_json::from_slice(&drive.get(&deck_key).expect("deck"))
        .expect("deck JSON");
    assert_eq!(stored.name, "Edited in Slides");
}

#[tokio::test]
async fn a_transient_package_read_failure_on_reopen_is_retryable_not_absence() {
    let drive = MemoryDrive::default();
    let bytes = pptx_fixture(false);
    let (status, first) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    let id = first["id"].as_str().expect("presentation id").to_string();
    let deck_key = format!(
        "gbo/{}/{id}.json",
        get_user_presentations_path("user-a")
    );
    let package_key = format!(
        "gbo/{}",
        get_presentation_pptx_path("user-a", &id)
    );
    let deck_before = drive.get(&deck_key).expect("deck bytes");
    let package_before = drive.get(&package_key).expect("package bytes");
    let keys_before = drive.keys();

    // Read #1 deck, read #2 source binding, read #3 preserved package fails.
    drive.fail_reads_after_with(2, "request timed out after 30s");
    let (status, body) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);
    assert_eq!(drive.get(&deck_key), Some(deck_before));
    assert_eq!(drive.get(&package_key), Some(package_before));
    assert_eq!(drive.keys(), keys_before, "failure must write nothing");
}

#[tokio::test]
async fn inaccessible_storage_is_reported_distinctly_from_missing() {
    let drive = MemoryDrive::default();
    drive.fail_reads_after_with(0, "403 AccessDenied");
    let (status, body) = run_import(drive.clone(), &pptx_fixture(false)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "storage_inaccessible");
    assert_eq!(body["retryable"], false);
    assert!(drive.keys().is_empty());
}

fn source_only_request(bucket: &str, path: &str) -> axum::http::Request<axum::body::Body> {
    let boundary = "----gbSlidesSourceOnly";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"bucket\"\r\n\r\n{bucket}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\n{path}\r\n--{boundary}--\r\n"
    );
    axum::http::Request::builder()
        .method("POST")
        .uri("/api/slides/import")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("content-length", body.len())
        .body(axum::body::Body::from(body))
        .expect("source-only request")
}

#[tokio::test]
async fn a_server_side_drive_reference_requires_an_authorised_bucket() {
    install_clean_scanner();
    let drive = MemoryDrive::default();
    let app = import_app(slides_state(drive.clone()));
    let response = app
        .oneshot(source_only_request("other-bucket", "users/user-a/deck.pptx"))
        .await
        .expect("import response");
    let (status, body) = parse(response).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "source_not_writable");
    assert!(drive.keys().is_empty());
}

fn multipart_request_with_source(
    filename: &str,
    content_type: &str,
    bytes: &[u8],
    bucket: &str,
    path: &str,
) -> axum::http::Request<axum::body::Body> {
    let boundary = "----gbSlidesSourceCoordinates";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"bucket\"\r\n\r\n{bucket}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\n{path}\r\n--{boundary}--\r\n"
        )
        .as_bytes(),
    );
    axum::http::Request::builder()
        .method("POST")
        .uri("/api/slides/import")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("content-length", body.len())
        .body(axum::body::Body::from(body))
        .expect("coordinate request")
}

#[tokio::test]
async fn source_coordinates_are_trimmed_before_stable_id_and_binding() {
    let drive = MemoryDrive::default();
    let bytes = pptx_fixture(false);
    let (status, first) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    let id = first["id"].as_str().expect("presentation id").to_string();

    install_clean_scanner();
    let app = import_app(slides_state(drive.clone()));
    let response = app
        .oneshot(multipart_request_with_source(
            "deck.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            &bytes,
            " notes ",
            " deck.pptx ",
        ))
        .await
        .expect("trimmed import response");
    let (status, second) = parse(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["id"], id, "trimmed coordinates resolve the same deck");
    assert_eq!(second["source_state"], "resumed");
    let binding = crate::storage::load_source_binding(&drive, "user-a", &id)
        .await
        .expect("binding read")
        .expect("binding present");
    assert_eq!(binding.bucket, "notes");
    assert_eq!(binding.path, "deck.pptx");
    let listed = list_presentations_from_drive(&drive, "user-a")
        .await
        .expect("list");
    assert_eq!(listed.len(), 1, "trimmed coordinates must not duplicate the deck");
}

#[tokio::test]
async fn legacy_deck_without_sidecar_migrates_a_pending_sidecar_and_keeps_the_package() {
    let drive = MemoryDrive::default();
    let bytes = pptx_fixture(false);
    let (status, first) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    let id = first["id"].as_str().expect("presentation id").to_string();
    let sidecar = get_presentation_source_path("user-a", &id);
    drive
        .delete_object("gbo", &sidecar)
        .await
        .expect("remove legacy sidecar");

    let mut edited = load_presentation_by_id(&drive, "user-a", &id)
        .await
        .expect("stored deck");
    edited.name = "Edited legacy".to_string();
    edited.updated_at = edited.updated_at + chrono::Duration::seconds(3);
    save_presentation_to_drive(&drive, "user-a", &edited)
        .await
        .expect("seed legacy edit");
    let package_path = get_presentation_pptx_path("user-a", &id);
    let marker = b"legacy kept package".to_vec();
    drive
        .put_object("gbo", &package_path, marker.clone(), "application/octet-stream")
        .await
        .expect("seed kept package");

    let (status, second) = run_import(drive.clone(), &bytes).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["id"], id);
    assert_eq!(second["source_state"], "resumed");
    assert_eq!(second["pending_edits"], true);
    let digest = content_digest(&bytes);
    assert_eq!(second["source_digest"].as_str(), Some(digest.as_str()));
    assert_eq!(
        drive.get(&format!("gbo/{package_path}")),
        Some(marker),
        "migrating the sidecar must preserve the kept package"
    );
    let binding = crate::storage::load_source_binding(&drive, "user-a", &id)
        .await
        .expect("binding read")
        .expect("migrated sidecar");
    assert_eq!(binding.bucket, "notes");
    assert_eq!(binding.path, "deck.pptx");
    assert_eq!(binding.digest.as_deref(), Some(digest.as_str()));
    assert_eq!(binding.model_revision, binding.baseline_revision);
    assert_eq!(
        binding.model_revision,
        Some(crate::types::presentation_revision(&edited))
    );
    assert!(binding.pending_edits);
}

#[tokio::test]
async fn a_drive_sourced_import_without_metadata_gets_the_explicit_internal_default() {
    let drive = MemoryDrive::default();
    let bytes = pptx_fixture(false);
    install_clean_scanner();
    let app = import_app(slides_state(drive.clone()));
    let response = app
        .oneshot(multipart_request_with_source(
            "deck.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            &bytes,
            "notes",
            "users/user-a/deck.pptx",
        ))
        .await
        .expect("drive-backed import response");
    let (status, body) = parse(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["classification"]["level"], "internal");
    assert_eq!(body["classification"]["exportAuthorized"], true);
    assert_eq!(body["classification"]["shareable"], false);
    let id = body["id"].as_str().expect("presentation id");
    let stored = load_presentation_by_id(&drive, "user-a", id)
        .await
        .expect("stored deck");
    assert_eq!(
        stored
            .classification
            .as_ref()
            .and_then(|value| value.get("level"))
            .and_then(|level| level.as_str()),
        Some("internal")
    );
}
