//! Offline typed pivot-cache emission tests (#4838).
//!
//! The reader parses emitted OOXML independently of the writer's helpers,
//! resolves every record/field index through sharedItems and checks fixture
//! groups, metadata, determinism and index bounds.

use super::xlsx_pivot_cache_reader::{
    attr_is, read_definition, read_pivot_fields, read_records, resolve, ReadCell, ReadValue,
};
use super::xlsx_pivots_emit::{cache_definition_xml, cache_records_xml, pivot_table_xml};
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::pivot_cache::{plan_pivot_items, PivotCacheValue};
use botsheet_core::types::{
    CellData, PivotAggregation, PivotAxis, PivotField, PivotSource, PivotSourceStatus,
    PivotTable, Spreadsheet, Worksheet,
};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};

fn typed(value: &str, typed: CellValue) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: Some(typed),
        ..CellData::default()
    }
}

fn plain(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn pivot_book(source: Worksheet, range: &str) -> Spreadsheet {
    let mut pivot_sheet = Worksheet {
        name: "Pivot".to_string(),
        ..Worksheet::default()
    };
    pivot_sheet.pivots = Some(vec![PivotTable {
        name: "ByCode".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Pivot".to_string()),
        location: Some("A1:B4".to_string()),
        source: PivotSource {
            cache_id: Some(1),
            sheet: Some(source.name.clone()),
            range: Some(range.to_string()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: true,
            grouped: false,
        },
        fields: vec![
            PivotField {
                axis: PivotAxis::Row,
                index: 0,
                name: Some("Code".to_string()),
                aggregation: None,
            },
            PivotField {
                axis: PivotAxis::Data,
                index: 1,
                name: Some("Amount (SUM)".to_string()),
                aggregation: Some(PivotAggregation::Sum),
            },
        ],
        parts: Vec::new(),
    }]);
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.worksheets = vec![source, pivot_sheet];
    sheet
}

fn sheet_with(headers: &[&str], rows: &[Vec<Option<CellData>>]) -> Worksheet {
    let mut data = HashMap::new();
    for (col, header) in headers.iter().enumerate() {
        data.insert(format!("0,{col}"), plain(header));
    }
    for (row, cells) in rows.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            if let Some(cell) = cell {
                data.insert(format!("{},{}", row + 1, col), cell.clone());
            }
        }
    }
    Worksheet {
        name: "Source".to_string(),
        data,
        ..Worksheet::default()
    }
}

fn part(bytes: &[u8], prefix: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().unwrap_or_default().to_string();
        if name.starts_with(prefix) {
            let mut text = String::new();
            file.read_to_string(&mut text).expect("utf8 xml");
            return text;
        }
    }
    panic!("missing part prefix {prefix}");
}

fn pivot_parts(bytes: &[u8]) -> (String, String, String) {
    (
        part(bytes, "xl/pivotTables/pivotTable"),
        part(bytes, "xl/pivotCache/pivotCacheDefinition"),
        part(bytes, "xl/pivotCache/pivotCacheRecords"),
    )
}

#[test]
fn text_ids_001_and_1_stay_distinct_through_regenerated_xlsx() {
    let source = sheet_with(
        &["Code", "Amount"],
        &[
            vec![
                Some(typed("001", CellValue::Text("001".to_string()))),
                Some(typed("10", CellValue::Number(10.0))),
            ],
            vec![
                Some(typed("1", CellValue::Text("1".to_string()))),
                Some(typed("20", CellValue::Number(20.0))),
            ],
            vec![
                Some(typed("001", CellValue::Text("001".to_string()))),
                Some(typed("5", CellValue::Number(5.0))),
            ],
        ],
    );
    let sheet = pivot_book(source, "A1:B4");
    let first = crate::storage::produce_xlsx(&sheet).expect("first export");
    let second = crate::storage::produce_xlsx(&sheet).expect("second export");
    let first_parts = pivot_parts(&first.bytes);
    let second_parts = pivot_parts(&second.bytes);
    assert_eq!(
        first_parts, second_parts,
        "regenerated pivot parts must be byte-identical across runs"
    );
    let (table_xml, definition_xml, records_xml) = first_parts;
    let (root_attrs, fields) = read_definition(&definition_xml);
    assert_eq!(fields.len(), 2);
    assert_eq!(root_attrs.get("recordCount").map(String::as_str), Some("3"));
    assert_eq!(
        fields[0].items,
        vec![
            ReadValue::Text("001".to_string()),
            ReadValue::Text("1".to_string()),
        ],
        "text 001 and text 1 must remain distinct shared items"
    );
    assert!(attr_is(&fields[0].attrs, "containsString", "1"));
    assert!(attr_is(&fields[0].attrs, "containsNumber", "0"));
    assert!(attr_is(&fields[0].attrs, "count", "2"));
    assert_eq!(
        fields[1].items,
        vec![
            ReadValue::Number(10.0),
            ReadValue::Number(20.0),
            ReadValue::Number(5.0),
        ]
    );
    assert!(attr_is(&fields[1].attrs, "containsNumber", "1"));
    assert!(attr_is(&fields[1].attrs, "containsInteger", "1"));
    assert!(attr_is(&fields[1].attrs, "containsString", "0"));

    let (record_attrs, records) = read_records(&records_xml);
    assert_eq!(record_attrs.get("count").map(String::as_str), Some("3"));
    assert_eq!(records.len(), 3);
    let mut groups: BTreeMap<String, f64> = BTreeMap::new();
    let mut total = 0.0;
    for record in &records {
        let code = match resolve(&fields, 0, &record[0]) {
            Some(ReadValue::Text(text)) => text,
            other => panic!("expected text code, got {other:?}"),
        };
        let amount = match resolve(&fields, 1, &record[1]) {
            Some(ReadValue::Number(number)) => number,
            other => panic!("expected numeric amount, got {other:?}"),
        };
        *groups.entry(code).or_insert(0.0) += amount;
        total += amount;
    }
    assert_eq!(groups["001"], 15.0);
    assert_eq!(groups["1"], 20.0);
    assert_eq!(total, 35.0);
    assert_eq!(records[0][0], ReadCell::Index(0));
    assert_eq!(records[1][0], ReadCell::Index(1));
    assert_eq!(records[2][0], ReadCell::Index(0));

    let pivot_fields = read_pivot_fields(&table_xml);
    assert_eq!(pivot_fields.len(), 2);
    assert_eq!(
        pivot_fields[0].0.get("axis").map(String::as_str),
        Some("axisRow")
    );
    assert_eq!(pivot_fields[0].1, vec![0, 1]);
    assert!(attr_is(&pivot_fields[0].0, "showAll", "0"));
    assert_eq!(table_xml.matches("<items count=").count(), 1);
    assert!(pivot_fields[0]
        .1
        .iter()
        .all(|index| (*index as usize) < fields[0].items.len()));
}

#[test]
fn mixed_types_formula_results_blanks_and_metadata_are_preserved() {
    let source = sheet_with(
        &["Code", "Amount", "Flag", "Note"],
        &[
            vec![
                Some(typed("001", CellValue::Text("001".to_string()))),
                Some(typed("1", CellValue::Number(1.0))),
                Some(typed("TRUE", CellValue::Bool(true))),
                Some(typed("#DIV/0!", CellValue::Error("#DIV/0!".to_string()))),
            ],
            vec![
                Some(typed("1", CellValue::Text("1".to_string()))),
                Some(typed("0", CellValue::Number(0.0))),
                None,
                Some(typed("", CellValue::Text(String::new()))),
            ],
            vec![
                Some(typed("1", CellValue::Number(1.0))),
                Some(CellData {
                    value: Some("2".to_string()),
                    formula: Some("=1+1".to_string()),
                    ..CellData::default()
                }),
                Some(typed("FALSE", CellValue::Bool(false))),
                Some(typed(" ", CellValue::Text(" ".to_string()))),
            ],
            vec![
                None,
                Some(typed("1", CellValue::Number(1.0))),
                Some(typed("TRUE", CellValue::Text("TRUE".to_string()))),
                None,
            ],
        ],
    );
    let sheet = pivot_book(source, "A1:D5");
    let first = crate::storage::produce_xlsx(&sheet).expect("first export");
    let second = crate::storage::produce_xlsx(&sheet).expect("second export");
    let first_parts = pivot_parts(&first.bytes);
    let second_parts = pivot_parts(&second.bytes);
    assert_eq!(
        first_parts, second_parts,
        "mixed-type output is deterministic"
    );
    let (table_xml, definition_xml, records_xml) = first_parts;
    let (root_attrs, fields) = read_definition(&definition_xml);
    assert_eq!(fields.len(), 4);
    assert_eq!(root_attrs.get("recordCount").map(String::as_str), Some("4"));
    assert_eq!(
        fields[0].items,
        vec![
            ReadValue::Text("001".to_string()),
            ReadValue::Text("1".to_string()),
            ReadValue::Number(1.0),
        ],
        "numeric 1 is distinct from text 1 and text 001"
    );
    assert!(attr_is(&fields[0].attrs, "containsString", "1"));
    assert!(attr_is(&fields[0].attrs, "containsNumber", "1"));
    assert!(attr_is(&fields[0].attrs, "containsInteger", "1"));
    assert!(attr_is(&fields[0].attrs, "containsBlank", "1"));
    assert!(attr_is(&fields[0].attrs, "containsMixedTypes", "1"));
    assert_eq!(
        fields[1].items,
        vec![
            ReadValue::Number(1.0),
            ReadValue::Number(0.0),
            ReadValue::Number(2.0),
        ],
        "zero is a real number and the formula cached result is numeric"
    );
    assert!(attr_is(&fields[1].attrs, "containsNumber", "1"));
    assert!(attr_is(&fields[1].attrs, "containsInteger", "1"));
    assert!(attr_is(&fields[1].attrs, "containsBlank", "0"));
    assert_eq!(
        fields[2].items,
        vec![
            ReadValue::Bool(true),
            ReadValue::Bool(false),
            ReadValue::Text("TRUE".to_string()),
        ],
        "boolean TRUE stays distinct from text TRUE"
    );
    assert!(attr_is(&fields[2].attrs, "containsBoolean", "1"));
    assert!(attr_is(&fields[2].attrs, "containsString", "1"));
    assert!(attr_is(&fields[2].attrs, "containsBlank", "1"));
    assert_eq!(
        fields[3].items,
        vec![
            ReadValue::Error("#DIV/0!".to_string()),
            ReadValue::Text(String::new()),
            ReadValue::Text(" ".to_string()),
        ],
        "empty and whitespace text are values distinct from missing"
    );
    assert!(attr_is(&fields[3].attrs, "containsError", "1"));
    assert!(attr_is(&fields[3].attrs, "containsString", "1"));
    assert!(attr_is(&fields[3].attrs, "containsBlank", "1"));

    let (record_attrs, records) = read_records(&records_xml);
    assert_eq!(record_attrs.get("count").map(String::as_str), Some("4"));
    assert_eq!(records.len(), 4);
    assert_eq!(records[1][2], ReadCell::Missing);
    assert_eq!(records[1][3], ReadCell::Index(1));
    assert_eq!(
        resolve(&fields, 3, &records[1][3]),
        Some(ReadValue::Text(String::new()))
    );
    assert_eq!(
        resolve(&fields, 1, &records[2][1]),
        Some(ReadValue::Number(2.0))
    );
    assert_eq!(records[3][0], ReadCell::Missing);
    assert_eq!(records[3][3], ReadCell::Missing);
    for record in &records {
        assert_eq!(record.len(), 4);
        for (column, cell) in record.iter().enumerate() {
            if let ReadCell::Index(index) = cell {
                assert!(
                    (*index as usize) < fields[column].items.len(),
                    "record index {index} out of bounds for column {column}"
                );
            }
        }
    }
    let pivot_fields = read_pivot_fields(&table_xml);
    assert_eq!(pivot_fields.len(), 4);
    for (index, (attrs, items)) in pivot_fields.iter().enumerate() {
        if attrs.get("dataField").map(String::as_str) == Some("1") {
            assert!(items.is_empty(), "data fields carry no shared item list");
            continue;
        }
        assert_eq!(
            attrs
                .get("count")
                .and_then(|value| value.parse::<usize>().ok()),
            Some(items.len()),
            "pivot field item count must match its children"
        );
        assert_eq!(items.len(), fields[index].items.len());
        assert!(items
            .iter()
            .all(|item| (*item as usize) < fields[index].items.len()));
    }
}

#[test]
fn unresolved_cache_and_field_indexes_are_rejected_before_xml() {
    let mut bad = plan_pivot_items(1, &[vec![PivotCacheValue::Text("001".to_string())]])
        .expect("plan");
    bad.records[0].cells[0] = Some(9);
    let headers = vec!["Code".to_string()];
    let record_error = cache_records_xml(&headers, &bad).expect_err("bad record index");
    assert!(record_error.contains("unresolved"), "{record_error}");
    let definition_error =
        cache_definition_xml(&headers, &bad, "A1:A2", "Source").expect_err("bad plan");
    assert!(definition_error.contains("unresolved"), "{definition_error}");

    let plan = plan_pivot_items(1, &[vec![PivotCacheValue::Text("001".to_string())]])
        .expect("plan");
    let pivot = PivotTable {
        name: "Bad".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Pivot".to_string()),
        location: Some("A1".to_string()),
        source: PivotSource {
            cache_id: Some(1),
            sheet: Some("Source".to_string()),
            range: Some("A1:A2".to_string()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: true,
            grouped: false,
        },
        fields: vec![PivotField {
            axis: PivotAxis::Row,
            index: 5,
            name: Some("Code".to_string()),
            aggregation: None,
        }],
        parts: Vec::new(),
    };
    let error = pivot_table_xml(&pivot, "Bad", 1, &headers, &plan)
        .expect_err("unresolved pivot field index");
    assert!(error.contains("unresolved"), "{error}");
}
