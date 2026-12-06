use super::*;
use crate::state::{save_sheet_to_drive, DriveOps};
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
