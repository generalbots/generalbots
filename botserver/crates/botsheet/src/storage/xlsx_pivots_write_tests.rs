use super::*;
use crate::types::{
    CellData, PivotAggregation, PivotAxis, PivotField, PivotSource, PivotSourceStatus, Worksheet,
};
use std::collections::HashMap;

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn workbook() -> Spreadsheet {
    let mut data = HashMap::new();
    for (key, value) in [
        ("0,0", "Region"),
        ("0,1", "Sales"),
        ("1,0", "East"),
        ("1,1", "-40"),
        ("2,0", "West"),
        ("2,1", "80"),
        ("3,0", "East"),
        ("3,1", "50"),
    ] {
        data.insert(key.to_string(), cell(value));
    }
    let source = Worksheet {
        name: "Sheet1".to_string(),
        data,
        ..Worksheet::default()
    };
    let mut pivot_sheet = Worksheet {
        name: "Pivot".to_string(),
        ..Worksheet::default()
    };
    pivot_sheet.pivots = Some(vec![PivotTable {
        name: "ByRegion".to_string(),
        worksheet_index: Some(1),
        worksheet_name: Some("Pivot".to_string()),
        location: Some("A1:B4".to_string()),
        source: PivotSource {
            cache_id: Some(1),
            sheet: Some("Sheet1".to_string()),
            range: Some("A1:B4".to_string()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: true,
            grouped: false,
        },
        fields: vec![
            PivotField {
                axis: PivotAxis::Row,
                index: 0,
                name: Some("Region".to_string()),
                aggregation: None,
            },
            PivotField {
                axis: PivotAxis::Data,
                index: 1,
                name: Some("Sales (SUM)".to_string()),
                aggregation: Some(PivotAggregation::Sum),
            },
        ],
        parts: Vec::new(),
    }]);
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.worksheets = vec![source, pivot_sheet];
    sheet
}

#[test]
fn emitted_package_round_trips_native_pivot_parts() {
    let sheet = workbook();
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let pivots = super::super::xlsx_pivots::extract_pivots(&bytes).expect("extract");
    assert_eq!(pivots.len(), 1);
    assert_eq!(pivots[0].name, "ByRegion");
    assert_eq!(pivots[0].source.sheet.as_deref(), Some("Sheet1"));
    assert_eq!(pivots[0].source.range.as_deref(), Some("A1:B4"));
    assert!(pivots[0].source.cache_definition);
    assert!(pivots[0].source.cache_records);
    assert!(pivots[0]
        .fields
        .iter()
        .any(|field| field.axis == PivotAxis::Row && field.name.as_deref() == Some("Region")));
    assert!(pivots[0].fields.iter().any(|field| {
        field.axis == PivotAxis::Data && field.aggregation == Some(PivotAggregation::Sum)
    }));
    let imported =
        crate::storage::import_spreadsheet_bytes(&bytes, "pivot.xlsx", "owner").expect("reimport");
    assert_eq!(imported.worksheets.len(), 2);
    assert!(imported.worksheets[1].pivots.is_some());
}
