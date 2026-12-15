use super::*;
use crate::state::{load_sheet_from_drive, save_sheet_to_drive, DriveOps};
use crate::types::{Spreadsheet, Worksheet};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

#[async_trait::async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .get(key)
            .cloned()
            .ok_or_else(|| format!("404 {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let map = self.0.lock().map_err(|_| "poisoned".to_string())?;
        Ok(map
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .remove(key);
        Ok(())
    }
}

fn sheet(owner: &str) -> Spreadsheet {
    Spreadsheet {
        id: "s1".to_string(),
        name: "Report".to_string(),
        owner_id: owner.to_string(),
        worksheets: vec![Worksheet::default()],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

fn state() -> SheetState {
    SheetState {
        drive: Some(Arc::new(MemDrive::default())),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

#[tokio::test]
async fn a_cached_session_is_never_handed_to_another_user() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("alice's sheet is persisted");

    let first = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("alice loads her sheet");
    let again = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("alice reuses her live session");
    assert!(
        Arc::ptr_eq(&first, &again),
        "the owner must keep working on the same live document"
    );

    let stolen = state.sessions.get_or_load(&state, "u-bob", "s1").await;
    assert!(
        stolen.is_err(),
        "bob must never receive alice's live workbook session (#2127)"
    );
}

#[tokio::test]
async fn closing_a_sheet_drops_its_live_session() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("sheet persisted");

    let live = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");
    live.sheet.write().await.name = "Edited in memory".to_string();

    state.sessions.close("s1").await;

    let reloaded = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("reloaded from drive");
    assert_eq!(
        reloaded.sheet.read().await.name,
        "Report",
        "close must drop the session so the next load reads Drive again"
    );
}

/// #3208 — a restart must continue the version counter, never reset it: a
/// client that holds `seq = N` has to be answered from the durable tail.
#[tokio::test]
async fn the_version_cursor_survives_a_restart() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("alice's sheet is persisted");

    let live = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");
    let first = live.record_op(
        "u-alice",
        "cell_update",
        serde_json::json!({ "row": 0, "col": 0, "value": "a", "worksheet_index": 0 }),
    );
    let second = live.record_op(
        "u-bob",
        "cell_update",
        serde_json::json!({ "row": 0, "col": 1, "value": "b", "worksheet_index": 0 }),
    );
    assert_eq!(
        (first, second),
        (1, 2),
        "seq starts at one and moves forward"
    );
    live.persist_now(&state)
        .await
        .expect("persisted with its oplog");

    // Simulate a restart: the live session is gone, the workbook and its oplog
    // mirror stay in Drive.
    state.sessions.close("s1").await;
    let reloaded = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("reloaded from drive");

    assert_eq!(
        reloaded.latest_seq(),
        second,
        "a restart resumes the counter instead of restarting at zero"
    );
    assert_eq!(reloaded.ops_since(0).len(), 2, "the op tail survived");
    assert!(!reloaded.is_truncated(first), "the cursor is still covered");
    let third = reloaded.record_op(
        "u-alice",
        "cell_update",
        serde_json::json!({ "row": 1, "col": 0, "value": "c", "worksheet_index": 0 }),
    );
    assert_eq!(third, second + 1, "the next write continues the sequence");
}

/// #3210 — an offline replay carries its own Lamport claim, which can be higher
/// than the next reserved number. Folding it in keeps every later write strictly
/// above the replayed one instead of being rejected by it.
#[tokio::test]
async fn an_observed_claim_raises_the_version_cursor() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("alice's sheet is persisted");
    let live = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");

    let first = live.reserve_seq();
    assert_eq!(first, 1);
    live.observe_seq(40);
    let next = live.reserve_seq();
    assert!(
        next > 40,
        "a write after the replay must outrank the claim, got {next}"
    );
    // Observing a lower clock never lowers the counter.
    live.observe_seq(3);
    assert!(live.reserve_seq() > next);
}

/// Waits until the durable oplog mirror reaches `min_version`, or returns the
/// last read. The debounce is 600 ms, so this is the only reliable signal that
/// a background persist completed.
async fn mirror_at_least(state: &SheetState, min_version: u64) -> crate::collab_log::OplogFile {
    for _ in 0..50 {
        let mirror = crate::collab_log::load_oplog_mirror(state, "u-alice", "s1").await;
        if mirror.version >= min_version {
            return mirror;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    crate::collab_log::load_oplog_mirror(state, "u-alice", "s1").await
}

/// #3705 — the debounce task used the `JoinHandle` slot as its own "already
/// scheduled" guard and never cleared it after the task exited. Every later
/// edit batch was silently dropped, so a workbook that accepted seq 1–6 was
/// reopened from a mirror at seq 2 (plus the lost operations). A second batch
/// after a quiet period must still be persisted, and a reopen must restore
/// the highest accepted revision.
#[tokio::test]
async fn a_later_edit_batch_survives_a_quiet_period_and_reopen() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("alice's sheet is persisted");
    let live = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");

    let first = live.record_op(
        "u-alice",
        "cell_update",
        serde_json::json!({ "row": 0, "col": 0, "value": "a", "worksheet_index": 0 }),
    );
    live.schedule_save(&state);
    let mirror = mirror_at_least(&state, first).await;
    assert_eq!(mirror.version, first, "the first batch reached Drive");

    // The first debounce window has long drained here: the old code left the
    // handle `Some`, which made this second schedule a no-op.
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    let second = live.record_op(
        "u-alice",
        "sheet_mutation",
        serde_json::json!({ "sheet_id": "s1", "range": "A1:C5" }),
    );
    let third = live.record_op(
        "u-bob",
        "cell_update",
        serde_json::json!({ "row": 1, "col": 1, "value": "b", "worksheet_index": 0 }),
    );
    live.schedule_save(&state);
    let mirror = mirror_at_least(&state, third).await;
    assert_eq!(
        mirror.version,
        third,
        "the later batch must be persisted after the first quiet period"
    );
    assert_eq!(
        mirror.ops.iter().map(|op| op.seq).collect::<Vec<_>>(),
        vec![first, second, third],
        "every accepted revision keeps its place in the durable tail"
    );

    // Simulate the reopen/restart path: the live session is gone, only the
    // mirror remains.
    state.sessions.close("s1").await;
    let reloaded = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("reloaded from Drive");
    assert_eq!(
        reloaded.latest_seq(),
        third,
        "reopen resumes the highest accepted revision, not a lagging snapshot"
    );
    assert_eq!(
        reloaded.ops_since(0).len(),
        3,
        "the lost operations of the old regression are gone"
    );
}

/// #3705 — a persist that captured a lower version must not complete after a
/// newer one and roll the durable mirror back. This is the race between the
/// REST save path and the debounce task.
#[tokio::test]
async fn a_stale_mirror_snapshot_cannot_replace_a_newer_revision() {
    let state = state();
    save_sheet_to_drive(&state, "u-alice", &sheet("u-alice"))
        .await
        .expect("alice's sheet is persisted");
    let live = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");

    live.record_op(
        "u-alice",
        "cell_update",
        serde_json::json!({ "row": 0, "col": 0, "value": "old", "worksheet_index": 0 }),
    );
    live.persist_now(&state)
        .await
        .expect("first revision persisted");
    let stale = live.oplog_snapshot();
    assert_eq!(stale.version, 1, "the captured snapshot is the lagging one");

    for value in ["b", "c", "d", "e", "f"] {
        live.record_op(
            "u-alice",
            "cell_update",
            serde_json::json!({ "row": 0, "col": 0, "value": value, "worksheet_index": 0 }),
        );
    }
    live.persist_now(&state)
        .await
        .expect("later revision persisted");
    let newest = live.oplog_snapshot();
    assert_eq!(newest.version, 6);

    // The older PUT finishing late must be refused, not written.
    live.persist_oplog_snapshot(&state, "u-alice", "s1", stale)
        .await;
    let mirror = crate::collab_log::load_oplog_mirror(&state, "u-alice", "s1").await;
    assert_eq!(
        mirror.version, newest.version,
        "an older snapshot must never lower the durable revision"
    );
    assert_eq!(
        mirror.ops.len(),
        newest.ops.len(),
        "the accepted operations must not be dropped"
    );
}

/// #3705 / #3767 — a second worker can hold a session loaded before another
/// worker persisted a newer revision. Its save is a lagging snapshot and must
/// not replace the later sort/revision. The durable mirror is the revision
/// authority, so the stale worker skips the write instead of clobbering it.
#[tokio::test]
async fn a_stale_worker_snapshot_cannot_replace_a_newer_durable_revision() {
    let drive = Arc::new(MemDrive::default());
    let build = || SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    let writer = build();
    let stale_worker = build();
    save_sheet_to_drive(&writer, "u-alice", &sheet("u-alice"))
        .await
        .expect("the workbook is persisted");

    // The stale worker opens the workbook before the newer revisions exist.
    let stale = stale_worker
        .sessions
        .get_or_load(&stale_worker, "u-alice", "s1")
        .await
        .expect("stale worker loaded");
    let live = writer
        .sessions
        .get_or_load(&writer, "u-alice", "s1")
        .await
        .expect("writer loaded");
    for value in ["a", "b", "d", "c", "e"] {
        live.record_op(
            "u-alice",
            "sheet_mutation",
            serde_json::json!({ "sheet_id": "s1", "order": value }),
        );
    }
    live.persist_now(&writer)
        .await
        .expect("the newer revision is persisted");

    // The stale worker now takes a snapshot of its older state and saves it.
    {
        let mut lagging = stale.sheet.write().await;
        lagging.name = "Lagging sort".to_string();
    }
    stale
        .persist_now(&stale_worker)
        .await
        .expect("a stale persist is skipped, not an error");
    let mirror = crate::collab_log::load_oplog_mirror(&writer, "u-alice", "s1").await;
    assert_eq!(mirror.version, 5, "the newer revision stays authoritative");
    let stored = load_sheet_from_drive(&writer, "u-alice", &Some("s1".to_string()))
        .await
        .expect("the durable workbook loads");
    assert_eq!(
        stored.name, "Report",
        "a lagging worker must not replace the persisted workbook"
    );
    assert_eq!(
        stored.worksheets.len(),
        1,
        "the newer workbook content is untouched"
    );
}
