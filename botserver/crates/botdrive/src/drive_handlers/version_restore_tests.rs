//! #3761 — restore ordering and retention regression tests.
//!
//! The fixture is a deterministic `DriveRepository` that keeps objects in
//! memory and records calls. It can simulate a concurrent prune deleting the
//! selected revision right after the restore pins its bytes.

use super::{restore_revision, VERSIONS_KEPT};
use crate::drive_types::FileScope;

#[path = "version_restore_fixture.rs"]
mod fake_drive;

use fake_drive::{delete_calls, fixture, BUCKET, CURRENT, UID};

async fn restore(fixture: &fake_drive::Fixture) -> Result<(), String> {
    restore_revision(
        &fixture.drive,
        BUCKET,
        &fixture.key,
        &fixture.selected,
        &FileScope::User,
        UID,
    )
    .await
    .map_err(|(status, _)| status.to_string())
}

#[tokio::test]
async fn restoring_the_oldest_revision_keeps_it_readable_until_the_restore_commits() {
    let fixture = fixture(VERSIONS_KEPT);
    fixture
        .fake
        .observe_present_on_put(&fixture.key, &fixture.selected);

    restore(&fixture)
        .await
        .expect("restoring the oldest retained revision must succeed");

    assert_eq!(
        fixture.fake.bytes(&fixture.key),
        Some(fixture.selected_bytes.clone()),
        "the live key must hold the selected revision"
    );
    assert_eq!(
        fixture.fake.observed_present(),
        Some(true),
        "the selected revision must still be readable when the restore commits"
    );
    assert!(
        fixture.fake.contains(&fixture.selected),
        "pruning must not delete the revision the restore is using"
    );
    assert!(
        fixture
            .fake
            .version_keys(&fixture.prefix)
            .iter()
            .any(|key| fixture.fake.bytes(key).as_deref() == Some(CURRENT)),
        "the pre-restore current bytes must be preserved in history"
    );
    assert!(
        !fixture
            .fake
            .contains(&format!("{}20260101T000001Z", fixture.prefix)),
        "the second-oldest revision is pruned instead of the selected one"
    );
}

#[tokio::test]
async fn restore_at_the_retention_limit_prunes_only_after_the_restore_commits() {
    let fixture = fixture(VERSIONS_KEPT);

    restore(&fixture)
        .await
        .expect("restoring at the retention limit must succeed");

    let calls = fixture.fake.calls();
    let selected_read = calls
        .iter()
        .position(|call| call == &format!("get {}", fixture.selected))
        .expect("the selected revision is pinned first");
    let target_write = calls
        .iter()
        .position(|call| call == &format!("put {}", fixture.key))
        .expect("the restore writes the live key");
    let first_prune = calls
        .iter()
        .position(|call| call.starts_with("delete "))
        .expect("retention runs after the restore");
    assert!(
        selected_read < target_write && target_write < first_prune,
        "order must be pin -> restore commit -> prune, calls: {calls:?}"
    );
    assert!(
        !delete_calls(&fixture.fake)
            .iter()
            .any(|call| call == &format!("delete {}", fixture.selected)),
        "the selected revision must not be pruned"
    );
    assert_eq!(
        fixture.fake.version_keys(&fixture.prefix).len(),
        VERSIONS_KEPT,
        "history stays at the documented limit"
    );
    assert!(
        fixture
            .fake
            .version_keys(&fixture.prefix)
            .iter()
            .any(|key| fixture.fake.bytes(key).as_deref() == Some(CURRENT)),
        "the pre-restore revision survives the post-commit prune"
    );
}

#[tokio::test]
async fn concurrent_prune_after_pinning_still_restores_the_selected_revision() {
    let fixture = fixture(VERSIONS_KEPT);
    fixture
        .fake
        .delete_after_reading(&fixture.selected, &[fixture.selected.clone()]);

    restore(&fixture)
        .await
        .expect("pinned bytes must survive a concurrent prune of the source key");

    assert_eq!(
        fixture.fake.bytes(&fixture.key),
        Some(fixture.selected_bytes.clone()),
        "the restore must commit the pinned bytes"
    );
    assert!(
        !fixture.fake.contains(&fixture.selected),
        "the fixture simulates another operation deleting the source"
    );
    assert!(
        fixture
            .fake
            .version_keys(&fixture.prefix)
            .iter()
            .any(|key| fixture.fake.bytes(key).as_deref() == Some(CURRENT)),
        "the pre-restore current bytes must still be recoverable"
    );
}

#[tokio::test]
async fn failed_restore_keeps_the_current_bytes_and_history_for_a_retry() {
    let fixture = fixture(VERSIONS_KEPT);
    fixture.fake.fail_next_put(&fixture.key);

    let failed = restore(&fixture).await;
    assert!(failed.is_err(), "the injected write failure must surface");
    assert_eq!(
        fixture.fake.bytes(&fixture.key),
        Some(CURRENT.to_vec()),
        "a failed restore must not touch the live bytes"
    );
    assert_eq!(
        fixture.fake.version_keys(&fixture.prefix).len(),
        VERSIONS_KEPT,
        "a failed restore must not add or prune history"
    );

    restore(&fixture)
        .await
        .expect("the retry must succeed after the transient write failure");
    assert_eq!(
        fixture.fake.bytes(&fixture.key),
        Some(fixture.selected_bytes),
        "the retry restores the selected revision"
    );
}
