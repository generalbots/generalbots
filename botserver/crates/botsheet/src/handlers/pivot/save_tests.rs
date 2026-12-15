//! #3788 — a pivot started on the second worksheet must save a report built
//! from that worksheet and leave the source tabs untouched.
//!
//! Runs the shipped `handle_pivot` against an in-memory Drive. Both tabs have
//! the same headers: Plan sums to 60, Actual to 600. A request bound to index 1
//! must answer 600 and append a saved Pivot tab holding 600; reloading the
//! persisted workbook must still show Plan 10/20/30 and Actual 100/200/300.

use super::*;
use async_trait::async_trait;
use axum::extract::State;
use axum::Extension;
use botsheet_core::state::DriveOps;
use botsheet_core::types::{CellData, PivotFieldAgg, Spreadsheet, Worksheet};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryDrive {
    fn objects(&self) -> MutexGuard<'_, HashMap<String, Vec<u8>>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[async_trait]
impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.objects().insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.objects()
            .get(key)
            .cloned()
            .ok_or_else(|| format!("no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = self
            .objects()
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.objects().remove(key);
        Ok(())
    }
}

fn text(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn tab(name: &str, amounts: [i64; 3]) -> Worksheet {
    let mut data = HashMap::new();
    for (col, header) in ["Category", "Region", "Amount"].iter().enumerate() {
        data.insert(format!("0,{col}"), text(header));
    }
    for (row, amount) in amounts.iter().enumerate() {
        let row = row + 1;
        data.insert(format!("{row},0"), text("All"));
        data.insert(format!("{row},1"), text("East"));
        data.insert(format!("{row},2"), text(&amount.to_string()));
    }
    Worksheet {
        name: name.to_string(),
        data,
        ..Worksheet::default()
    }
}

fn workbook() -> Spreadsheet {
    let now = chrono::Utc::now();
    Spreadsheet {
        id: "book".to_string(),
        name: "Budget".to_string(),
        owner_id: "u-1".to_string(),
        worksheets: vec![tab("Plan", [10, 20, 30]), tab("Actual", [100, 200, 300])],
        created_at: now,
        updated_at: now,
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

fn request() -> PivotRequest {
    PivotRequest {
        sheet_id: "book".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Actual".to_string()),
        source_range: Some("A1:C4".to_string()),
        rows: vec!["Category".to_string()],
        cols: vec!["Region".to_string()],
        values: vec![PivotFieldAgg {
            field: "Amount".to_string(),
            agg: "SUM".to_string(),
        }],
        filter: None,
    }
}

/// Runs the shipped handler against a fresh in-memory Drive and returns the
/// API answer plus the workbook as it was persisted.
async fn run_pivot(book: Spreadsheet) -> (serde_json::Value, Spreadsheet) {
    const KEY: &str = "users/u-1/sheets/book.json";
    let drive = Arc::new(MemoryDrive::default());
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let state = Arc::new(SheetState::new(Some(drive_ops)));
    drive
        .put_object(
            "gbo",
            KEY,
            serde_json::to_vec(&book).expect("workbook json"),
            "application/json",
        )
        .await
        .expect("seed workbook");

    let user = SheetUser::verified("u-1", "Tester");
    let Json(answer) = handle_pivot(
        State(Arc::clone(&state)),
        Some(Extension(user)),
        Json(request()),
    )
    .await
    .expect("pivot succeeds");
    let saved = serde_json::from_slice(
        &drive
            .get_object("gbo", KEY)
            .await
            .expect("saved workbook exists"),
    )
    .expect("saved workbook parses");
    (answer.result, saved)
}

#[tokio::test]
async fn pivot_started_on_the_second_sheet_saves_its_own_report() {
    let (answer, saved) = run_pivot(workbook()).await;

    assert_eq!(
        answer["grandTotal"],
        json!(600.0),
        "the response reads Actual (600), not Plan (60)"
    );

    assert_eq!(saved.worksheets.len(), 3, "two sources plus one report");
    assert_eq!(saved.worksheets[0].name, "Plan");
    assert_eq!(saved.worksheets[1].name, "Actual");
    assert_eq!(
        saved.worksheets[0].data["3,2"].value.as_deref(),
        Some("30"),
        "Plan row is untouched"
    );
    assert_eq!(
        saved.worksheets[1].data["3,2"].value.as_deref(),
        Some("300"),
        "Actual row is untouched"
    );

    let pivot = saved.worksheets.last().expect("pivot tab");
    assert_eq!(pivot.name, "Pivot");
    assert_eq!(
        pivot.data["2,2"].value.as_deref(),
        Some("600"),
        "the saved report keeps Actual's total"
    );
    assert_ne!(
        pivot.data["2,2"].value.as_deref(),
        Some("60"),
        "the saved report never carries Plan's total"
    );
}

#[tokio::test]
async fn plan_headers_cannot_break_a_pivot_on_actual() {
    let mut book = workbook();
    // Plan carries different columns, so resolving "Amount" there would fail
    // with Unknown field even though Actual has it.
    book.worksheets[0].data.insert("0,2".to_string(), text("Budget"));
    book.worksheets[0].data.insert("0,0".to_string(), text("Kind"));

    let (answer, saved) = run_pivot(book).await;
    assert_eq!(
        answer["grandTotal"],
        json!(600.0),
        "Actual still resolves its own Amount header"
    );
    assert_eq!(
        saved.worksheets.last().expect("pivot tab").name,
        "Pivot",
        "a valid Actual pivot is saved, not refused"
    );
}
