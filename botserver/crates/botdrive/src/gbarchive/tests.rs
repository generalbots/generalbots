//! #4545 — Offline regressions for the mirrored archive bucket.

use chrono::{DateTime, Utc};

use super::fixture::FakeDrive;
use super::*;

const ACTIVE_BUCKET: &str = "pragmatismo.gborg";
const ARCHIVE_BUCKET: &str = "pragmatismo.gbarchive";
const ACTIVE_KEY: &str = "pragmatismo.gbai/pragmatismo.gbdrive/Clients/Acme/Proposals/2026/p.pdf";
const RELATIVE: &str = "Clients/Acme/Proposals/2026/p.pdf";

fn actor() -> ArchiveActor {
    ArchiveActor {
        id: Some("user-1".to_string()),
        email: Some("alice@example.com".to_string()),
    }
}

fn fixed_now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-27T12:00:00Z")
        .expect("fixed timestamp")
        .with_timezone(&Utc)
}

fn move_input(dry_run: bool) -> ArchiveMoveInput {
    ArchiveMoveInput {
        active_bucket: ACTIVE_BUCKET.to_string(),
        active_key: ACTIVE_KEY.to_string(),
        relative_path: RELATIVE.to_string(),
        archive_bucket: ARCHIVE_BUCKET.to_string(),
        archive_key: ACTIVE_KEY.to_string(),
        actor: actor(),
        reason: Some("Client offboarding".to_string()),
        record_link: Some("xrm://deal/deal-42".to_string()),
        retention_until: None,
        dry_run,
    }
}

fn restore_input(overwrite: bool, dry_run: bool) -> ArchiveRestoreInput {
    ArchiveRestoreInput {
        active_bucket: ACTIVE_BUCKET.to_string(),
        active_key: ACTIVE_KEY.to_string(),
        relative_path: RELATIVE.to_string(),
        archive_bucket: ARCHIVE_BUCKET.to_string(),
        archive_key: ACTIVE_KEY.to_string(),
        actor: actor(),
        reason: Some("Client returned".to_string()),
        record_link: Some("xrm://deal/deal-42".to_string()),
        overwrite,
        dry_run,
    }
}

#[test]
fn resolver_builds_branch_sibling_and_mirrors_the_relative_path() {
    let org = botbasic_core::utils::resolve_bot_drive_location(
        "oppbot",
        Some("opportunity-oppbot"),
        Some("opportunity"),
    );
    let targets = build_targets(
        "opportunity.gborg",
        "",
        "opportunity-oppbot.gbai/oppbot.gbdrive/Clients/Acme/p.pdf",
        Some(&org),
    );
    assert_eq!(targets.archive_bucket, "opportunity-oppbot.gbarchive");
    assert_eq!(
        targets.active_prefix,
        "opportunity-oppbot.gbai/oppbot.gbdrive/"
    );
    assert_eq!(targets.archive_prefix, targets.active_prefix);
    assert_eq!(targets.workspace, "opportunity-oppbot");
    assert!(targets.is_org);

    assert_eq!(
        fallback_archive_bucket(
            "pragmatismo.gborg",
            "pragmatismo.gbai/pragmatismo.gbdrive/Clients/a.pdf"
        ),
        "pragmatismo.gbarchive"
    );
    assert_eq!(
        infer_bot_name_from_key(ACTIVE_KEY),
        Some("pragmatismo".to_string())
    );
    assert_eq!(
        resolve_active_key(RELATIVE, "pragmatismo.gbai/pragmatismo.gbdrive/")
            .expect("valid relative path"),
        (ACTIVE_KEY.to_string(), RELATIVE.to_string())
    );
    assert!(resolve_active_key("../escape.txt", "pragmatismo.gbai/pragmatismo.gbdrive/").is_err());
    assert!(ensure_archivable_key(".trash/pragmatismo.gbai/pragmatismo.gbdrive/a").is_err());
}

#[tokio::test]
async fn move_archives_with_metadata_audit_and_verified_checksum() {
    let fake = FakeDrive::default();
    let data = b"proposal bytes v1";
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, data);

    let outcome = move_to_archive(&fake, &move_input(false), fixed_now())
        .await
        .expect("archive move succeeds");

    assert!(!outcome.dry_run);
    assert!(!outcome.conflict);
    assert!(fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));
    assert!(!fake.contains(ACTIVE_BUCKET, ACTIVE_KEY));
    assert!(fake.bucket_created(ARCHIVE_BUCKET));
    assert_eq!(
        fake.bytes(ARCHIVE_BUCKET, ACTIVE_KEY).as_deref(),
        Some(&data[..])
    );
    assert_eq!(outcome.metadata.original_bucket, ACTIVE_BUCKET);
    assert_eq!(outcome.metadata.original_key, ACTIVE_KEY);
    assert_eq!(outcome.metadata.original_path, RELATIVE);
    assert_eq!(outcome.metadata.archive_bucket, ARCHIVE_BUCKET);
    assert_eq!(outcome.metadata.archive_key, ACTIVE_KEY);
    assert_eq!(outcome.metadata.archived_by, "alice@example.com");
    assert_eq!(outcome.metadata.reason.as_deref(), Some("Client offboarding"));
    assert_eq!(outcome.metadata.record_link.as_deref(), Some("xrm://deal/deal-42"));
    assert_eq!(outcome.metadata.checksum_sha256, sha256_hex(data));
    assert_eq!(outcome.metadata.size, data.len() as u64);

    let metadata_key = outcome.metadata_key.clone().expect("metadata key");
    let stored_meta: ArchiveMetadata = serde_json::from_slice(
        &fake
            .bytes(ARCHIVE_BUCKET, &metadata_key)
            .expect("metadata sidecar stored"),
    )
    .expect("metadata JSON parses");
    assert_eq!(stored_meta, outcome.metadata);

    let audit_key = outcome.audit_key.clone().expect("audit key");
    let stored_audit: ArchiveAuditEvent = serde_json::from_slice(
        &fake
            .bytes(ARCHIVE_BUCKET, &audit_key)
            .expect("audit event stored"),
    )
    .expect("audit JSON parses");
    assert_eq!(stored_audit.action, "move-to-archive");
    assert_eq!(stored_audit.outcome, "archived");
    assert_eq!(stored_audit.source_bucket, ACTIVE_BUCKET);
    assert_eq!(stored_audit.source_key, ACTIVE_KEY);
    assert_eq!(stored_audit.source_path, RELATIVE);
    assert_eq!(stored_audit.destination_bucket, ARCHIVE_BUCKET);
    assert_eq!(stored_audit.destination_key, ACTIVE_KEY);
    assert_eq!(stored_audit.actor_email.as_deref(), Some("alice@example.com"));
    assert_eq!(stored_audit.reason.as_deref(), Some("Client offboarding"));
    assert!(!fake.keys(ARCHIVE_BUCKET, ARCHIVE_INTERNAL_PREFIX).is_empty());

    let list = list_archive_objects(
        &fake,
        ARCHIVE_BUCKET,
        "pragmatismo.gbai/pragmatismo.gbdrive/",
        None,
        None,
        1,
        20,
    )
    .await
    .expect("archive listing succeeds");
    assert_eq!(list.total, 1);
    assert_eq!(list.items[0].path, RELATIVE);
    assert_eq!(list.items[0].name, "p.pdf");
    assert_eq!(list.items[0].original_path.as_deref(), Some(RELATIVE));
    assert_eq!(
        list.items[0].record_link.as_deref(),
        Some("xrm://deal/deal-42")
    );

    let audit = list_archive_audit(&fake, ARCHIVE_BUCKET, 10)
        .await
        .expect("audit listing succeeds");
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].id, stored_audit.id);
}

#[tokio::test]
async fn dry_run_reports_without_writing_objects_or_buckets() {
    let fake = FakeDrive::default();
    let data = b"dry run bytes";
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, data);
    let outcome = move_to_archive(&fake, &move_input(true), fixed_now())
        .await
        .expect("dry run succeeds");
    assert!(outcome.dry_run);
    assert!(!outcome.conflict);
    assert!(fake.contains(ACTIVE_BUCKET, ACTIVE_KEY));
    assert!(!fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));
    assert!(!fake.bucket_created(ARCHIVE_BUCKET));
    assert_eq!(outcome.metadata.checksum_sha256, sha256_hex(data));
    assert!(outcome.audit.is_none());
    let calls = fake.calls();
    assert!(calls
        .iter()
        .all(|call| !call.starts_with("put ")
            && !call.starts_with("delete ")
            && !call.starts_with("create-bucket ")));

    let restore = restore_from_archive(&fake, &restore_input(false, true), fixed_now())
        .await
        .expect_err("archived object does not exist yet");
    assert!(matches!(restore, ArchiveError::NotFound(_)));
}

#[tokio::test]
async fn move_refuses_to_overwrite_an_existing_archive_object() {
    let fake = FakeDrive::default();
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, b"active version");
    fake.seed(ARCHIVE_BUCKET, ACTIVE_KEY, b"older archived version");
    let failure = move_to_archive(&fake, &move_input(false), fixed_now())
        .await
        .expect_err("existing archive copy must conflict");
    assert!(matches!(failure, ArchiveError::Conflict(_)));
    assert_eq!(
        fake.bytes(ACTIVE_BUCKET, ACTIVE_KEY).as_deref(),
        Some(&b"active version"[..])
    );
    assert_eq!(
        fake.bytes(ARCHIVE_BUCKET, ACTIVE_KEY).as_deref(),
        Some(&b"older archived version"[..])
    );
}

#[tokio::test]
async fn checksum_verification_failure_keeps_the_active_file() {
    let fake = FakeDrive::default();
    let data = b"important proposal";
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, data);
    fake.corrupt_next_put(ARCHIVE_BUCKET, ACTIVE_KEY);
    let failure = move_to_archive(&fake, &move_input(false), fixed_now())
        .await
        .expect_err("corrupted copy must fail verification");
    assert!(matches!(failure, ArchiveError::Storage(_)));
    assert_eq!(fake.bytes(ACTIVE_BUCKET, ACTIVE_KEY).as_deref(), Some(&data[..]));
    assert!(!fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));
    assert!(fake.keys(ARCHIVE_BUCKET, ARCHIVE_INTERNAL_PREFIX).is_empty());
}

#[tokio::test]
async fn restore_refuses_a_newer_active_file_and_honours_explicit_overwrite() {
    let fake = FakeDrive::default();
    let archived_data = b"archived proposal";
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, archived_data);
    move_to_archive(&fake, &move_input(false), fixed_now())
        .await
        .expect("initial archive move succeeds");
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, b"newer active proposal");

    let conflict = restore_from_archive(&fake, &restore_input(false, false), fixed_now())
        .await
        .expect_err("active conflict must be refused");
    assert!(matches!(conflict, ArchiveError::Conflict(_)));
    assert_eq!(
        fake.bytes(ACTIVE_BUCKET, ACTIVE_KEY).as_deref(),
        Some(&b"newer active proposal"[..])
    );
    assert!(fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));

    let dry_run = restore_from_archive(&fake, &restore_input(false, true), fixed_now())
        .await
        .expect("dry run reports the conflict");
    assert!(dry_run.dry_run);
    assert!(dry_run.conflict);

    let restored = restore_from_archive(&fake, &restore_input(true, false), fixed_now())
        .await
        .expect("explicit overwrite restores");
    assert!(!restored.conflict);
    assert_eq!(
        fake.bytes(ACTIVE_BUCKET, ACTIVE_KEY).as_deref(),
        Some(&archived_data[..])
    );
    assert!(!fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));
    let metadata_key = metadata_object_key(ACTIVE_KEY);
    assert!(!fake.contains(ARCHIVE_BUCKET, &metadata_key));
    let audit = list_archive_audit(&fake, ARCHIVE_BUCKET, 10)
        .await
        .expect("audit listing succeeds");
    assert!(audit.iter().any(|event| event.action == "restore-from-archive"));
    assert!(audit.iter().any(|event| event.action == "move-to-archive"));
}

#[tokio::test]
async fn restore_missing_archive_and_delete_failure_leave_safe_state() {
    let fake = FakeDrive::default();
    let missing = restore_from_archive(&fake, &restore_input(false, false), fixed_now())
        .await
        .expect_err("missing archive object must be reported");
    assert!(matches!(missing, ArchiveError::NotFound(_)));

    let data = b"archive delete failure";
    fake.seed(ACTIVE_BUCKET, ACTIVE_KEY, data);
    move_to_archive(&fake, &move_input(false), fixed_now())
        .await
        .expect("archive move succeeds");
    // Restore rollback is exercised by failing the archive delete after the
    // active copy is written: the active file is removed again so the
    // operation stays retryable.
    fake.seed_bucket(ACTIVE_BUCKET);
    fake.fail_delete(ARCHIVE_BUCKET, ACTIVE_KEY);
    let failure = restore_from_archive(&fake, &restore_input(false, false), fixed_now())
        .await
        .expect_err("archive delete failure must surface");
    assert!(matches!(failure, ArchiveError::Storage(_)));
    assert!(fake.contains(ARCHIVE_BUCKET, ACTIVE_KEY));
    assert!(!fake.contains(ACTIVE_BUCKET, ACTIVE_KEY));
}
