//! #4130 — the shared workbook catalogue reads the owner's sidecar.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::*;

#[derive(Default)]
struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

#[async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.0.lock().expect("drive lock").insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.0
            .lock()
            .expect("drive lock")
            .get(key)
            .cloned()
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self
            .0
            .lock()
            .expect("drive lock")
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.0.lock().expect("drive lock").remove(key);
        Ok(())
    }
}

fn state_with(drive: Arc<MemDrive>) -> SheetState {
    SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

fn workbook(owner: &str) -> crate::types::Spreadsheet {
    crate::types::Spreadsheet {
        id: "s1".to_string(),
        name: "Report".to_string(),
        owner_id: owner.to_string(),
        worksheets: vec![crate::types::Worksheet::default()],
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

#[tokio::test]
async fn a_shared_workbook_is_listed_from_the_owners_namespace() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let owner = workbook("owner");
    save_sheet_to_drive(&state, "owner", &owner).await.unwrap();

    let targets = [SharedSheetTarget {
        owner_id: "owner".to_string(),
        owner_candidates: vec!["owner".to_string()],
        sheet_id: owner.id.clone(),
        role: "edit".to_string(),
    }];
    let mut listed = Vec::new();
    super::drive_catalog_shared::append_shared_targets(&state, "bob", &targets, &mut listed).await;

    assert_eq!(listed.len(), 1, "the granted workbook is listed once");
    assert_eq!(listed[0].name, "Report");
    assert_eq!(
        listed[0].acl.get("bob").map(String::as_str),
        Some("edit"),
        "the caller's role travels with the shared row"
    );

    // A workbook already present from the caller's own namespace is not
    // duplicated by the shared pass.
    let mut own = vec![listed[0].clone()];
    super::drive_catalog_shared::append_shared_targets(&state, "bob", &targets, &mut own).await;
    assert_eq!(own.len(), 1);
}

#[tokio::test]
async fn a_shared_workbook_is_found_through_the_canonical_owner_candidate() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let canonical = "50f36b7a-a15f-5c1a-a34e-85258af4d548";
    let sheet = workbook(canonical);
    save_sheet_to_drive(&state, canonical, &sheet).await.unwrap();

    let targets = [SharedSheetTarget {
        owner_id: "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string(),
        owner_candidates: vec![
            "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string(),
            canonical.to_string(),
        ],
        sheet_id: sheet.id.clone(),
        role: "edit".to_string(),
    }];
    let mut listed = Vec::new();
    super::drive_catalog_shared::append_shared_targets(&state, "bob", &targets, &mut listed).await;
    assert_eq!(listed.len(), 1, "the canonical namespace candidate is probed");
    assert_eq!(listed[0].owner_id, canonical);
}

