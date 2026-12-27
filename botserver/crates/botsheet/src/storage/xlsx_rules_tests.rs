//! Executable resolver and round-trip regressions for #4262.
//!
//! Uses the synthetic County Ranking fixture from `xlsx_rules_test_fixture`.

use super::import::parse_xlsx_to_worksheets;
use super::xlsx_passthrough::merge_into_original;
use super::xlsx_rules::literal_list_values;
use super::xlsx_rules_context::resolve_workbook_rules;
use super::xlsx_rules_eval::resolve_list_source;
use super::xlsx_rules_tables::{DefinedName, TableInfo};
use super::xlsx_rules_test_fixture::{
    assert_county_rules, cell, county_ranking_xlsx, county_ranking_xlsx_with_states, part, parts,
    text, worksheet,
};
use crate::types::CellData;
use botsheet_core::engine::value::CellValue;

#[test]
fn literal_and_dynamic_sources_resolve_distinctly() {
    assert_eq!(
        literal_list_values(r#""Alpha, Beta""#),
        Some(vec!["Alpha".to_string(), "Beta".to_string()])
    );
    assert_eq!(
        literal_list_values(r#"="Yes,No""#),
        Some(vec!["Yes".to_string(), "No".to_string()])
    );
    for non_literal in [
        "states",
        "Table_Query_from_RDS310[STATE]",
        "xdropdown!$A$1:$A$2",
        r#"IF($G$5="StateCol",Table_Query_from_RDS310[STATE],Table_Query_from_RDS_6[data_year])"#,
    ] {
        assert_eq!(literal_list_values(non_literal), None, "{non_literal}");
    }
    let sheets = vec![
        worksheet("Sheet1", &[("1,0", "localA"), ("2,0", "localB")]),
        worksheet(
            "Sheet2",
            &[
                ("1,0", "State1"),
                ("2,0", "State2"),
                ("1,1", "One"),
                ("2,1", "Two"),
            ],
        ),
    ];
    let defined = vec![
        DefinedName {
            name: "pick".to_string(),
            local_sheet: None,
            value: "Sheet2!$A$2:$A$3".to_string(),
        },
        DefinedName {
            name: "pick".to_string(),
            local_sheet: Some(0),
            value: "Sheet1!$A$2:$A$3".to_string(),
        },
        DefinedName {
            name: "col".to_string(),
            local_sheet: None,
            value: "Table1[State]".to_string(),
        },
        DefinedName {
            name: "broken".to_string(),
            local_sheet: None,
            value: "#REF!".to_string(),
        },
    ];
    let tables = vec![TableInfo {
        name: "Table1".to_string(),
        sheet_index: 1,
        start_row: 1,
        start_col: 0,
        end_row: 2,
        end_col: 1,
        columns: vec!["State".to_string(), "Num".to_string()],
    }];
    let resolve = |formula: &str| {
        resolve_list_source(formula, 0, 0, 0, &defined, &tables, &sheets)
    };
    assert_eq!(
        resolve("pick"),
        Some(vec!["localA".to_string(), "localB".to_string()]),
        "sheet-local name wins over the workbook collision"
    );
    assert_eq!(
        resolve("col"),
        Some(vec!["State1".to_string(), "State2".to_string()]),
        "named structured reference resolves through the table"
    );
    assert_eq!(
        resolve("Sheet2!$B$2:$B$3"),
        Some(vec!["One".to_string(), "Two".to_string()]),
        "direct cross-sheet range resolves"
    );
    assert_eq!(
        resolve(r#"IF(Sheet1!$A$2="localA",Table1[State],Table1[Num])"#),
        Some(vec!["State1".to_string(), "State2".to_string()]),
        "IF-based structured expression resolves"
    );
    assert_eq!(resolve("broken"), None, "broken name stays unresolved");
    assert_eq!(
        resolve(r#""Yes,No""#),
        Some(vec!["Yes".to_string(), "No".to_string()])
    );
}

#[test]
fn county_ranking_import_resolves_five_lists_and_conditional_formats() {
    let bytes = county_ranking_xlsx();
    let mut worksheets = parse_xlsx_to_worksheets(&bytes, "xlsx").expect("parse fixture");
    assert_eq!(worksheets.len(), 2);

    let pre = worksheets[0].validations.as_ref().expect("validations");
    let b5 = pre.get("4,1").expect("B5");
    assert_eq!(b5.value1.as_deref(), Some("states"));
    assert_eq!(b5.allowed_values, None, "name token is not a literal at extraction");
    assert_eq!(b5.list_source.as_deref(), Some("unresolved"));
    let c6 = pre.get("5,2").expect("C6");
    assert_eq!(
        c6.allowed_values,
        Some(vec!["Alpha".to_string(), "Beta".to_string()])
    );
    assert_eq!(c6.list_source.as_deref(), Some("literal"));
    assert!(!c6.allow_blank);

    resolve_workbook_rules(&bytes, &mut worksheets);
    let validations = worksheets[0].validations.as_ref().expect("validations");
    let states = vec!["CA".to_string(), "NY".to_string(), "TX".to_string()];
    let years = vec!["2024".to_string(), "2025".to_string(), "2026".to_string()];
    let measures: Vec<String> = (1..=14).map(|index| format!("Measure{index:02}")).collect();
    let highlights = vec!["StateCol".to_string(), "YearCol".to_string()];

    let b5 = validations.get("4,1").expect("B5");
    assert_eq!(b5.allowed_values.as_ref(), Some(&states));
    assert_eq!(b5.list_source.as_deref(), Some("named_range"));
    assert_eq!(
        b5.list_expression.as_deref(),
        Some("Table_Query_from_RDS310[STATE]")
    );
    assert_eq!(b5.input_title.as_deref(), Some("States"));
    assert_eq!(b5.input_message.as_deref(), Some("Select a state"));
    assert_eq!(b5.error_title.as_deref(), Some("Pick a state"));
    assert_eq!(b5.error_message.as_deref(), Some("Choose from the list"));
    assert!(b5.allow_blank);
    assert!(validations.get("5,2").is_some_and(|rule| !rule.allow_blank));
    let serialized = serde_json::to_value(b5).expect("serialize rule");
    assert_eq!(serialized["value1"], "states");
    assert_eq!(serialized["allowed_values"], serde_json::json!(["CA", "NY", "TX"]));
    assert_eq!(
        serialized["list_expression"],
        "Table_Query_from_RDS310[STATE]"
    );
    assert!(!serialized.to_string().contains(r#"["states"]"#));

    assert_eq!(
        validations.get("4,2").expect("C5").allowed_values.as_ref(),
        Some(&measures)
    );
    assert_eq!(
        validations.get("4,2").expect("C5").list_expression.as_deref(),
        Some("xdropdown!$J$3:$J$16")
    );
    assert_eq!(
        validations.get("4,4").expect("E5").allowed_values.as_ref(),
        Some(&years)
    );
    assert_eq!(
        validations.get("4,6").expect("G5").allowed_values.as_ref(),
        Some(&highlights)
    );
    assert_eq!(
        validations.get("8,6").expect("G9").allowed_values.as_ref(),
        Some(&states)
    );
    assert_eq!(
        validations.get("8,6").expect("G9").list_expression.as_deref(),
        Some(r#"IF($G$5="StateCol",Table_Query_from_RDS310[STATE],Table_Query_from_RDS_6[data_year])"#)
    );
    let pick = validations.get("5,1").expect("B6");
    assert_eq!(
        pick.allowed_values,
        Some(vec!["CA".to_string(), "NY".to_string()]),
        "sheet-local pick wins over workbook pick"
    );
    assert_eq!(pick.list_source.as_deref(), Some("scoped_name"));
    assert_eq!(
        pick.list_expression.as_deref(),
        Some("xdropdown!$A$2:$A$3")
    );
    assert_eq!(validations.get("5,2").expect("C6").list_source.as_deref(), Some("literal"));
    let broken = validations.get("5,3").expect("D6");
    assert_eq!(broken.value1.as_deref(), Some("broken_name"));
    assert_eq!(broken.allowed_values, None);
    assert_eq!(broken.list_source.as_deref(), Some("unresolved"));
    assert_eq!(broken.list_expression, None);

    let mut switched = worksheets.clone();
    switched[0]
        .data
        .insert("4,6".to_string(), cell("YearCol"));
    resolve_workbook_rules(&bytes, &mut switched);
    let switched_validations = switched[0].validations.as_ref().expect("validations");
    assert_eq!(
        switched_validations.get("8,6").expect("G9").allowed_values.as_ref(),
        Some(&years),
        "switching G5 changes G9 membership/order"
    );

    let tables = worksheets[1].tables.as_ref().expect("tables");
    let state_table = tables
        .iter()
        .find(|table| table.name == "Table_Query_from_RDS310")
        .expect("state table");
    assert_eq!(
        state_table.columns,
        Some(vec!["STATE".to_string(), "Note".to_string()])
    );
    let year_table = tables
        .iter()
        .find(|table| table.name == "Table_Query_from_RDS_6")
        .expect("year table");
    assert_eq!(
        year_table.columns,
        Some(vec!["data_year".to_string(), "Note".to_string()])
    );

    assert_county_rules(
        worksheets[0]
            .conditional_formats
            .as_ref()
            .expect("conditional formats"),
    );

    let extended_bytes = county_ranking_xlsx_with_states(true);
    let mut extended = parse_xlsx_to_worksheets(&extended_bytes, "xlsx").expect("parse extended");
    resolve_workbook_rules(&extended_bytes, &mut extended);
    assert_eq!(
        extended[0].validations.as_ref().expect("validations").get("4,1").expect("B5").allowed_values,
        Some(vec![
            "CA".to_string(),
            "NY".to_string(),
            "TX".to_string(),
            "FL".to_string()
        ]),
        "a new table row expands the named list without manual repair"
    );
}

#[test]
fn save_roundtrip_keeps_rules_names_tables_and_query_metadata() {
    let bytes = county_ranking_xlsx();
    let mut worksheets = parse_xlsx_to_worksheets(&bytes, "xlsx").expect("parse fixture");
    resolve_workbook_rules(&bytes, &mut worksheets);
    let before = parts(&bytes);

    let mut model = super::create_new_spreadsheet("user-1");
    model.name = "County Ranking".to_string();
    model.worksheets = worksheets;
    model.source_bytes = Some(bytes.clone());
    model.source_path = Some("drive/county.xlsx".to_string());
    model.source_bucket = Some("bucket".to_string());

    let untouched = merge_into_original(&bytes, &model).expect("untouched merge");
    assert_eq!(parts(&untouched), before, "no-edit save must be byte-identical");

    model.worksheets[0].data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("42".to_string()),
            typed: Some(CellValue::Number(42.0)),
            ..Default::default()
        },
    );
    let saved = merge_into_original(&bytes, &model).expect("saved merge");
    let after = parts(&saved);
    assert_eq!(before.len(), after.len());
    for ((before_name, before_data), (after_name, after_data)) in before.iter().zip(after.iter()) {
        assert_eq!(before_name, after_name);
        if before_name != "xl/worksheets/sheet1.xml" {
            assert_eq!(before_data, after_data, "{before_name} must be untouched");
        }
    }
    assert_eq!(
        part(&after, "xl/queries/query1.xml"),
        part(&before, "xl/queries/query1.xml")
    );
    assert_eq!(
        part(&after, "xl/connections.xml"),
        part(&before, "xl/connections.xml")
    );
    let sheet = text(part(&after, "xl/worksheets/sheet1.xml"));
    assert!(sheet.contains(r#"<c r="A1"><v>42</v></c>"#));
    for needle in [
        r#"<dataValidations count="8">"#,
        "<formula1>states</formula1>",
        "<formula1>highlight_list</formula1>",
        r#"<formula1>"Alpha,Beta"</formula1>"#,
        "<formula1>broken_name</formula1>",
        r#"<conditionalFormatting sqref="H9 C9:C46 E9:E46 L8:L10">"#,
        r#"<cfRule type="expression" dxfId="9" priority="2" stopIfTrue="1"><formula>AND($E9&lt;&gt;"",$H$4="DEC")</formula></cfRule>"#,
        r#"<conditionalFormatting sqref="B9:E46">"#,
        r#"allowBlank="1""#,
        r#"promptTitle="States""#,
        r#"error="Choose from the list""#,
    ] {
        assert!(sheet.contains(needle), "saved sheet must retain {needle}");
    }

    let mut reopened = parse_xlsx_to_worksheets(&saved, "xlsx").expect("cold reopen");
    resolve_workbook_rules(&saved, &mut reopened);
    assert_eq!(
        reopened[0].data.get("0,0").and_then(|entry| entry.value.as_deref()),
        Some("42")
    );
    let reopened_validations = reopened[0].validations.as_ref().expect("validations");
    assert_eq!(
        reopened_validations.get("4,1").expect("B5").allowed_values,
        Some(vec!["CA".to_string(), "NY".to_string(), "TX".to_string()])
    );
    assert_eq!(
        reopened_validations.get("5,3").expect("D6").list_source.as_deref(),
        Some("unresolved")
    );
    assert_county_rules(
        reopened[0]
            .conditional_formats
            .as_ref()
            .expect("conditional formats"),
    );

    model.worksheets = reopened;
    model.source_bytes = Some(saved.clone());
    model.worksheets[0].data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("43".to_string()),
            typed: Some(CellValue::Number(43.0)),
            ..Default::default()
        },
    );
    model.worksheets[0]
        .data
        .insert("4,6".to_string(), cell("YearCol"));
    let saved_again = merge_into_original(&saved, &model).expect("second save");
    let after_again = parts(&saved_again);
    assert_eq!(before.len(), after_again.len());
    for ((before_name, before_data), (after_name, after_data)) in
        before.iter().zip(after_again.iter())
    {
        assert_eq!(before_name, after_name);
        if before_name != "xl/worksheets/sheet1.xml" {
            assert_eq!(
                before_data, after_data,
                "second save {before_name} must stay untouched"
            );
        }
    }
    let sheet_again = text(part(&after_again, "xl/worksheets/sheet1.xml"));
    assert!(sheet_again.contains(r#"<c r="A1"><v>43</v></c>"#));
    assert!(sheet_again.contains("<formula1>highlight_list</formula1>"));
    assert!(sheet_again.contains(r#"<conditionalFormatting sqref="H9 C9:C46 E9:E46 L8:L10">"#));

    let mut reopened_again = parse_xlsx_to_worksheets(&saved_again, "xlsx").expect("reopen again");
    resolve_workbook_rules(&saved_again, &mut reopened_again);
    assert_eq!(
        reopened_again[0].data.get("4,6").and_then(|entry| entry.value.as_deref()),
        Some("YearCol")
    );
    assert_eq!(
        reopened_again[0]
            .validations
            .as_ref()
            .expect("validations")
            .get("8,6")
            .expect("G9")
            .allowed_values,
        Some(vec!["2024".to_string(), "2025".to_string(), "2026".to_string()]),
        "saved selection change re-resolves the dynamic list on reopen"
    );
}
