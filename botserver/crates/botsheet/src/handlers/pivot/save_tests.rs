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
use botsheet_core::engine::value::CellValue;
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
        mode: String::new(),
        action: None,
        pivot_id: String::new(),
        name: None,
        preview: false,
        commit: false,
        destination: None,
        target: None,
        start_cell: None,
        overwrite: false,
        preserve_formatting: None,
        source: None,
        definition: None,
        row_fields: Vec::new(),
        col_fields: Vec::new(),
        filters: None,
        source_version: None,
    }
}

/// Runs the shipped handler against a fresh in-memory Drive and returns the
/// API answer plus the workbook as it was persisted.
async fn run_pivot(book: Spreadsheet) -> (serde_json::Value, Spreadsheet) {
    run_pivot_request(book, request()).await
}

async fn run_pivot_request(
    book: Spreadsheet,
    request: PivotRequest,
) -> (serde_json::Value, Spreadsheet) {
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
        Json(request),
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
    (answer["result"].clone(), saved)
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

fn text_id_book() -> Spreadsheet {
    let mut book = workbook();
    let sheet = &mut book.worksheets[1];
    sheet.data.clear();
    for (col, header) in ["Region", "Sales", "OrderID"].iter().enumerate() {
        sheet.data.insert(format!("0,{col}"), text(header));
    }
    for (row, (region, sales, order)) in [
        ("East", "10", "X1"),
        ("East", "10", "X2"),
        ("West", "80", "X3"),
    ]
    .iter()
    .enumerate()
    {
        let row = row + 1;
        sheet.data.insert(format!("{row},0"), text(region));
        sheet.data.insert(format!("{row},1"), text(sales));
        sheet.data.insert(format!("{row},2"), text(order));
    }
    book
}

fn row_only_request(field: &str, agg: &str) -> PivotRequest {
    PivotRequest {
        sheet_id: "book".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Actual".to_string()),
        source_range: Some("A1:C4".to_string()),
        rows: vec!["Region".to_string()],
        cols: Vec::new(),
        values: vec![PivotFieldAgg {
            field: field.to_string(),
            agg: agg.to_string(),
        }],
        filter: None,
        mode: String::new(),
        action: None,
        pivot_id: String::new(),
        name: None,
        preview: false,
        commit: false,
        destination: None,
        target: None,
        start_cell: None,
        overwrite: false,
        preserve_formatting: None,
        source: None,
        definition: None,
        row_fields: Vec::new(),
        col_fields: Vec::new(),
        filters: None,
        source_version: None,
    }
}

#[tokio::test]
async fn row_only_count_text_ids_has_no_blank_column_and_saved_cells_match() {
    let (answer, saved) =
        run_pivot_request(text_id_book(), row_only_request("OrderID", "COUNT")).await;

    assert_eq!(answer["colKeys"], json!([]));
    assert_eq!(answer["rowKeys"], json!(["East", "West"]));
    assert_eq!(answer["rowLabel"], json!("Region"));
    assert_eq!(answer["grandTotal"], json!(3.0));
    assert_eq!(
        answer["cells"]["East\u{0000}\u{0000}0"],
        json!(2.0),
        "East count includes both text IDs"
    );
    assert_eq!(
        answer["cells"]["West\u{0000}\u{0000}0"],
        json!(1.0),
        "West count includes its text ID"
    );

    let pivot = saved.worksheets.last().expect("pivot tab");
    let cell = |row: u32, col: u32| {
        pivot
            .data
            .get(&format!("{row},{col}"))
            .and_then(|cell| cell.value.as_deref())
            .unwrap_or("")
            .to_string()
    };
    assert_eq!(cell(0, 0), "Region");
    assert_eq!(cell(1, 0), "East");
    assert_eq!(cell(1, 1), "2");
    assert_eq!(cell(2, 0), "West");
    assert_eq!(cell(2, 1), "1");
    assert_eq!(cell(3, 0), "Total");
    assert_eq!(cell(3, 1), "3");
    assert_eq!(cell(0, 2), "", "no duplicate blank/total column");
}

#[tokio::test]
async fn row_only_sum_keeps_one_measure_column_and_numeric_count_on_text_is_zero() {
    let (sum, saved) =
        run_pivot_request(text_id_book(), row_only_request("Sales", "SUM")).await;
    assert_eq!(sum["grandTotal"], json!(100.0));
    let pivot = saved.worksheets.last().expect("pivot tab");
    assert_eq!(
        pivot.data["1,1"].value.as_deref(),
        Some("20"),
        "East sales cell"
    );
    assert_eq!(
        pivot.data["2,1"].value.as_deref(),
        Some("80"),
        "West sales cell"
    );

    let (count_numbers, saved) =
        run_pivot_request(text_id_book(), row_only_request("OrderID", " count_numbers ")).await;
    assert_eq!(count_numbers["grandTotal"], json!(0.0));
    assert_eq!(
        count_numbers["values"][0]["agg"],
        json!("COUNT_NUMBERS"),
        "alias and whitespace normalize in the response metadata"
    );
    assert_eq!(count_numbers["cells"]["East\u{0000}\u{0000}0"], json!(0.0));
    assert_eq!(
        saved.worksheets.last().expect("pivot tab").data["0,1"]
            .value
            .as_deref(),
        Some("OrderID (COUNT_NUMBERS)"),
        "saved header uses the canonical token"
    );
}

fn typed_count_book() -> Spreadsheet {
    fn put(data: &mut HashMap<String, CellData>, row: u32, col: u32, value: Option<&str>, typed: CellValue) {
        data.insert(
            format!("{row},{col}"),
            CellData {
                value: value.map(str::to_string),
                typed: Some(typed),
                ..CellData::default()
            },
        );
    }
    let mut book = workbook();
    let sheet = &mut book.worksheets[1];
    sheet.data.clear();
    for (col, header) in ["Region", "OrderID", "Amount"].iter().enumerate() {
        sheet.data.insert(format!("0,{col}"), text(header));
    }
    put(&mut sheet.data, 1, 0, Some("East"), CellValue::Text("East".into()));
    put(&mut sheet.data, 1, 1, Some("X1"), CellValue::Text("X1".into()));
    put(&mut sheet.data, 1, 2, Some("10"), CellValue::Number(10.0));
    put(&mut sheet.data, 2, 0, Some("East"), CellValue::Text("East".into()));
    put(&mut sheet.data, 2, 1, Some("X2"), CellValue::Text("X2".into()));
    put(&mut sheet.data, 2, 2, Some("20"), CellValue::Number(20.0));
    put(&mut sheet.data, 3, 0, Some("   "), CellValue::Text("   ".into()));
    put(&mut sheet.data, 3, 1, Some(""), CellValue::Empty);
    put(&mut sheet.data, 3, 2, Some("30"), CellValue::Number(30.0));
    put(&mut sheet.data, 4, 0, Some("West"), CellValue::Text("West".into()));
    put(&mut sheet.data, 4, 1, Some("   "), CellValue::Text("   ".into()));
    put(&mut sheet.data, 4, 2, Some("40"), CellValue::Number(40.0));
    put(&mut sheet.data, 5, 0, Some("West"), CellValue::Text("West".into()));
    put(&mut sheet.data, 5, 1, Some("#DIV/0!"), CellValue::Error("#DIV/0!".into()));
    put(&mut sheet.data, 5, 2, Some("50"), CellValue::Number(50.0));
    book
}

#[tokio::test]
async fn count_typed_text_skips_blank_error_cells_and_blank_group_keys() {
    let mut request = row_only_request("OrderID", " count ");
    request.source_range = Some("A1:C6".to_string());
    let (answer, saved) = run_pivot_request(typed_count_book(), request).await;

    assert_eq!(answer["rowKeys"], json!(["", "East", "West"]));
    assert_eq!(answer["values"][0]["agg"], json!("COUNT"));
    assert_eq!(answer["grandTotal"], json!(2.0));
    assert_eq!(answer["cells"]["East\u{0000}\u{0000}0"], json!(2.0));
    assert_eq!(answer["cells"]["West\u{0000}\u{0000}0"], json!(0.0));
    assert_eq!(answer["cells"]["\u{0000}\u{0000}0"], json!(0.0));
    assert_eq!(answer["rowTotals"][""], json!(0.0));
    assert_eq!(answer["rowTotals"]["East"], json!(2.0));
    assert_eq!(answer["rowTotals"]["West"], json!(0.0));

    let pivot = saved.worksheets.last().expect("pivot tab");
    let cell = |row: u32, col: u32| {
        pivot.data.get(&format!("{row},{col}")).and_then(|cell| cell.value.as_deref()).unwrap_or("").to_string()
    };
    assert_eq!(cell(0, 0), "Region");
    assert_eq!(cell(0, 1), "OrderID (COUNT)");
    assert_eq!(cell(1, 0), "(blank)");
    assert_eq!(cell(1, 1), "0");
    assert_eq!(cell(2, 0), "East");
    assert_eq!(cell(2, 1), "2");
    assert_eq!(cell(3, 0), "West");
    assert_eq!(cell(3, 1), "0");
    assert_eq!(cell(4, 0), "Total");
    assert_eq!(cell(4, 1), "2");
    assert_eq!(cell(0, 2), "");
}
