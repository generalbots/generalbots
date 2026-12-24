//! Offline Rust contracts for #4254 — native pivot definitions, shared
//! caches, local table/range sources and a chart sheet survive XLSX saves.
//! The pivot refresh module is compiled against minimal model stubs so the
//! byte-level behavior is exercised without a build/server/browser.

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_xml.rs"]
mod xlsx_xml;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_cell_scan.rs"]
mod xlsx_cell_scan;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_pivot_refresh.rs"]
mod xlsx_pivot_refresh;

pub mod types {
    #[derive(Default)]
    pub struct Spreadsheet {
        pub worksheets: Vec<Worksheet>,
    }

    #[derive(Default)]
    pub struct Worksheet {
        pub name: String,
        pub tables: Option<Vec<TableConfig>>,
    }

    pub struct TableConfig {
        pub name: String,
        pub start_row: u32,
        pub start_col: u32,
        pub end_row: u32,
        pub end_col: u32,
    }
}

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use types::{Spreadsheet, TableConfig, Worksheet};

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn sheet(name: &str, tables: Option<Vec<TableConfig>>) -> Spreadsheet {
    Spreadsheet {
        worksheets: vec![Worksheet {
            name: name.to_string(),
            tables,
        }],
    }
}

fn cache_definition(source: &str) -> Vec<u8> {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"recordCount="12"><cacheSource type="worksheet">{source}</cacheSource>"#,
            r#"<cacheFields count="2"><cacheField name="Category"/><cacheField name="Cost"/>"#,
            r#"</cacheFields></pivotCacheDefinition>"#
        ),
        source = source
    )
    .into_bytes()
}

fn changed(sheet: &str, row: u32, col: u32) -> HashSet<(String, u32, u32)> {
    let mut set = HashSet::new();
    set.insert((sheet.to_string(), row, col));
    set
}

fn cache_text(entries: &[(String, Vec<u8>)], name: &str) -> String {
    let data = entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("missing part {name}"));
    String::from_utf8(data.clone()).expect("cache xml utf-8")
}

/// WithChartSheet-shaped parts: five pivot definitions sharing cache IDs
/// 0/1/2 and the Chart2 chart-sheet drawing chain.
fn with_chart_sheet_entries() -> Vec<(String, Vec<u8>)> {
    let mut entries = Vec::new();
    for index in 1..=5 {
        let cache_id = match index {
            1 | 2 | 3 => 0,
            4 => 2,
            _ => 1,
        };
        entries.push((
            format!("xl/pivotTables/pivotTable{index}.xml"),
            format!(
                r#"<pivotTableDefinition name="PivotTable{index}" cacheId="{cache_id}"><location ref="A3:D10"/><pageFields count="1"><pageField fld="3" item="0" hier="-1"/></pageFields></pivotTableDefinition>"#
            )
            .into_bytes(),
        ));
    }
    for index in 1..=3 {
        entries.push((
            format!("xl/pivotCache/pivotCacheDefinition{index}.xml"),
            cache_definition(r#"<worksheetSource ref="A1:D13" sheet="Sheet1"/>"#),
        ));
        entries.push((
            format!("xl/pivotCache/pivotCacheRecords{index}.xml"),
            br#"<pivotCacheRecords count="12"><r><n v="889017"/></r></pivotCacheRecords>"#.to_vec(),
        ));
    }
    entries.push((
        "xl/chartsheets/sheet1.xml".to_string(),
        br#"<chartsheet xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="rId1"/></chartsheet>"#.to_vec(),
    ));
    entries.push((
        "xl/chartsheets/_rels/sheet1.xml.rels".to_string(),
        br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#.to_vec(),
    ));
    entries.push((
        "xl/drawings/drawing1.xml".to_string(),
        br#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"><xdr:absoluteAnchor><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId1" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"/></xdr:absoluteAnchor></xdr:wsDr>"#.to_vec(),
    ));
    entries.push((
        "xl/drawings/_rels/drawing1.xml.rels".to_string(),
        br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/></Relationships>"#.to_vec(),
    ));
    entries.push((
        "xl/charts/chart1.xml".to_string(),
        br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>"#.to_vec(),
    ));
    entries
}

#[test]
fn unrelated_edit_keeps_pivots_caches_records_and_chart_sheet_parts_identical() {
    let entries = with_chart_sheet_entries();
    let before = entries.clone();
    assert_eq!(
        entries
            .iter()
            .filter(|(name, _)| name.starts_with("xl/pivotTables/"))
            .count(),
        5
    );
    assert_eq!(
        entries
            .iter()
            .filter(|(name, _)| name.starts_with("xl/pivotCache/pivotCacheDefinition"))
            .count(),
        3
    );
    assert_eq!(
        entries
            .iter()
            .filter(|(name, _)| name.starts_with("xl/pivotCache/pivotCacheRecords"))
            .count(),
        3
    );
    let mut entries = entries;
    let model = sheet("Sheet1", None);
    // Sheet1!J20 is outside the A1:D13 source area.
    xlsx_pivot_refresh::reconcile_pivot_caches(&mut entries, &model, &changed("Sheet1", 19, 9))
        .expect("reconcile");
    assert_eq!(entries, before, "unrelated edits must be byte-identical");
}

#[test]
fn source_edit_marks_every_intersecting_local_cache_and_never_touches_other_parts() {
    let mut entries = vec![
        (
            "xl/pivotTables/pivotTable1.xml".to_string(),
            b"<pivotTableDefinition name=\"PivotTable1\" cacheId=\"0\"/>".to_vec(),
        ),
        (
            "xl/pivotCache/pivotCacheDefinition1.xml".to_string(),
            cache_definition(r#"<worksheetSource ref="A1:D13" sheet="Sheet1"/>"#),
        ),
        (
            "xl/pivotCache/pivotCacheDefinition2.xml".to_string(),
            cache_definition(r#"<worksheetSource ref="$A$1:$D$13" sheet="Sheet1"/>"#),
        ),
        (
            "xl/pivotCache/pivotCacheDefinition3.xml".to_string(),
            b"<pivotCacheDefinition xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cacheSource type=\"external\"><worksheetSource ref=\"A1:D13\" sheet=\"Sheet1\"/></cacheSource></pivotCacheDefinition>".to_vec(),
        ),
        (
            "xl/chartsheets/sheet1.xml".to_string(),
            b"<chartsheet><drawing r:id=\"rId1\"/></chartsheet>".to_vec(),
        ),
    ];
    let pivot_before = entries[0].1.clone();
    let chart_before = entries[4].1.clone();
    let external_before = entries[3].1.clone();
    let model = sheet("Sheet1", None);
    // Sheet1!C2 is inside the shared source range.
    xlsx_pivot_refresh::reconcile_pivot_caches(&mut entries, &model, &changed("Sheet1", 1, 2))
        .expect("reconcile");

    for name in [
        "xl/pivotCache/pivotCacheDefinition1.xml",
        "xl/pivotCache/pivotCacheDefinition2.xml",
    ] {
        let xml = cache_text(&entries, name);
        assert!(
            xml.contains(r#"refreshOnLoad="1""#),
            "{name} must carry an explicit pending refresh marker: {xml}"
        );
        assert!(
            xml.contains(r#"<worksheetSource"#),
            "{name} must keep the local worksheet source: {xml}"
        );
        assert!(
            xml.contains(r#"<cacheField name="Category"/>"#)
                && xml.contains(r#"<cacheField name="Cost"/>"#),
            "{name} must keep cache field order: {xml}"
        );
    }
    assert_eq!(
        entries[0].1, pivot_before,
        "pivot definitions must never be replaced with rendered values"
    );
    assert_eq!(
        entries[3].1, external_before,
        "external caches must not be marked for refresh"
    );
    assert_eq!(
        entries[4].1, chart_before,
        "the chart sheet part must stay untouched"
    );

    let fixture = with_chart_sheet_entries();
    let mut entries = fixture.clone();
    xlsx_pivot_refresh::reconcile_pivot_caches(&mut entries, &model, &changed("Sheet1", 1, 2))
        .expect("reconcile shared caches");
    for index in 1..=3 {
        let name = format!("xl/pivotCache/pivotCacheDefinition{index}.xml");
        assert_eq!(
            cache_text(&entries, &name)
                .matches(r#"refreshOnLoad="1""#)
                .count(),
            1,
            "{name} must carry one pending refresh marker"
        );
    }
    for (index, (name, data)) in entries.iter().enumerate() {
        if name.starts_with("xl/pivotTables/")
            || name.starts_with("xl/pivotCache/pivotCacheRecords")
            || name.starts_with("xl/chartsheets/")
            || name.starts_with("xl/drawings/")
            || name.starts_with("xl/charts/")
        {
            assert_eq!(data, &fixture[index].1, "{name} must stay untouched");
        }
    }
}

#[test]
fn named_table_source_refreshes_without_rewriting_it_to_a_range() {
    let table = TableConfig {
        name: "Tabelle1".to_string(),
        start_row: 0,
        start_col: 4,
        end_row: 3,
        end_col: 6,
    };
    let model = sheet("Tabelle1", Some(vec![table]));
    let source = r#"<worksheetSource name="Tabelle1"/>"#;
    let mut entries = vec![(
        "xl/pivotCache/pivotCacheDefinition2.xml".to_string(),
        cache_definition(source),
    )];
    xlsx_pivot_refresh::reconcile_pivot_caches(
        &mut entries,
        &model,
        &changed("Tabelle1", 1, 5),
    )
    .expect("reconcile table");
    let xml = cache_text(&entries, "xl/pivotCache/pivotCacheDefinition2.xml");
    assert!(xml.contains(r#"refreshOnLoad="1""#), "{xml}");
    assert!(
        xml.contains(r#"<worksheetSource name="Tabelle1"/>"#),
        "named table source must stay a table, not a range: {xml}"
    );

    let mut untouched = vec![(
        "xl/pivotCache/pivotCacheDefinition2.xml".to_string(),
        cache_definition(source),
    )];
    let before = untouched.clone();
    xlsx_pivot_refresh::reconcile_pivot_caches(&mut untouched, &model, &changed("Tabelle1", 1, 0))
        .expect("reconcile unrelated");
    assert_eq!(untouched, before, "unrelated table edit stays byte-identical");
}

#[test]
fn pivot_extraction_and_emission_contracts_preserve_native_parts() {
    let pivots = repo_file("botserver/crates/botsheet/src/storage/xlsx_pivots.rs");
    assert_contains(
        &pivots,
        "relationship.external || !relationship.kind.ends_with(\"/worksheet\")",
        "chart-sheet relationships are not worksheets",
    );
    assert_contains(
        &pivots,
        "let table_ranges = table_sources(&files);",
        "named table sources resolve to local sheet/range",
    );
    assert_contains(
        &pivots,
        "budget. An\n/// oversized definition still leaves a path-only marker",
        "skipped extraction keeps a preservation marker",
    );
    assert_contains(
        &pivots,
        "relationship.kind.ends_with(\"/pivotCacheDefinition\")",
        "cache mapping follows only cache-definition relationships",
    );
    let lines = pivots.lines().count();
    assert!(lines <= 450, "xlsx_pivots.rs has {lines} lines (>450)");

    let xml = repo_file("botserver/crates/botsheet/src/storage/xlsx_pivots_xml.rs");
    assert_contains(
        &xml,
        "cache.table_name = attr(element, \"name\");",
        "named worksheetSource table is parsed",
    );
    assert_contains(&xml, "pub fn table_sources(", "table source resolver");
    let lines = xml.lines().count();
    assert!(lines <= 450, "xlsx_pivots_xml.rs has {lines} lines (>450)");

    let write = repo_file("botserver/crates/botsheet/src/storage/xlsx_pivots_write.rs");
    assert_contains(
        &write,
        "relationship.external || !relationship.kind.ends_with(\"/worksheet\")",
        "pivot emission resolves worksheet relationships only",
    );

    let refresh = repo_file("botserver/crates/botsheet/src/storage/xlsx_pivot_refresh.rs");
    assert_contains(
        &refresh,
        "changed cells intersect pivot cache source",
        "intersecting caches are refused instead of writing a stale refresh marker",
    );
    assert_contains(
        &refresh,
        "kind.eq_ignore_ascii_case(\"worksheet\")",
        "external caches are never refreshed",
    );
    let lines = refresh.lines().count();
    assert!(lines <= 450, "xlsx_pivot_refresh.rs has {lines} lines (>450)");
}

#[test]
fn workbook_and_relationships_distinguish_chart_sheets() {
    let workbook = repo_file("botserver/crates/botsheet/src/storage/xlsx_workbook.rs");
    assert_contains(
        &workbook,
        "kind.ends_with(WORKSHEET_REL_SUFFIX)",
        "workbook binds worksheet relationships only",
    );
    assert_contains(
        &workbook,
        "return Ok(preserve_only_bindings(&orig, &rels, &meta, sheet));",
        "chart/dialog/macro sheets keep structure unchanged",
    );
    let patch = repo_file("botserver/crates/botsheet/src/storage/xlsx_workbook_patch.rs");
    assert_contains(
        &patch,
        "if resolution.preserve_structure {\n        return Ok(());",
        "chart sheet structure is never rewritten",
    );
    assert_contains(
        &patch,
        "part.contains(\"/worksheets/sheet\")",
        "content-type cleanup never drops chartsheet overrides",
    );
    assert_contains(
        &workbook,
        "pub fn worksheet_sheet_names(",
        "import filters chart sheets out of the worksheet model",
    );
    let import = repo_file("botserver/crates/botsheet/src/storage/import/xlsx.rs");
    assert_contains(
        &import,
        "worksheet_sheet_names(bytes)",
        "umya sheet collection is filtered by raw workbook relationship type",
    );
}
