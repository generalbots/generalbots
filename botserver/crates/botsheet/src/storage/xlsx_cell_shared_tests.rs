//! Executable shared-formula round-trip tests for #4253.
//!
//! Each case starts from pristine synthetic bytes (independently authored, no
//! third-party workbook bytes vendored). The package is imported through the
//! real model, edited, recalculated, saved through the preserve path, and the
//! actual saved worksheet parts are inspected for concrete formulas, caches,
//! group membership and structural separation from array/data-table formulas.

use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{CellData, PassthroughWarningCode, Spreadsheet};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
    r#"</Types>"#
);

const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

const WORKBOOK_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
    r#"</Relationships>"#
);

const SHARED_STRINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="0" uniqueCount="0"></sst>"#
);

fn zip_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

fn package(sheet_xml: &str, defined_names: bool) -> Vec<u8> {
    let mut named = String::new();
    if defined_names {
        named.push_str(
            r#"<definedNames><definedName name="NamedRate">Sheet1!$B$1</definedName></definedNames>"#,
        );
    }
    let workbook = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>{named}</workbook>"#
        ),
        named = named
    );
    zip_entries(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", PACKAGE_RELS.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_xml.as_bytes()),
        ("xl/sharedStrings.xml", SHARED_STRINGS.as_bytes()),
        ("xl/styles.xml", br#"<styleSheet/>"#),
    ])
}

fn part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut file = archive.by_name(name).expect("part");
    let mut content = Vec::new();
    file.read_to_end(&mut content).expect("read");
    content
}

fn text_part(bytes: &[u8], name: &str) -> String {
    String::from_utf8_lossy(&part(bytes, name)).to_string()
}

fn cell(typed: CellValue) -> CellData {
    CellData {
        value: Some(typed.display()),
        typed: Some(typed),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn set_number(sheet: &mut Spreadsheet, key: &str, value: f64) {
    sheet.worksheets[0]
        .data
        .insert(key.to_string(), cell(CellValue::Number(value)));
}

fn set_formula(sheet: &mut Spreadsheet, key: &str, formula: &str, value: f64) {
    let mut entry = cell(CellValue::Number(value));
    entry.formula = Some(formula.to_string());
    sheet.worksheets[0].data.insert(key.to_string(), entry);
}

fn number_at(sheet: &Spreadsheet, key: &str) -> f64 {
    match sheet.worksheets[0]
        .data
        .get(key)
        .and_then(|entry| entry.typed.as_ref())
    {
        Some(CellValue::Number(value)) => *value,
        other => panic!("cell {key} is not numeric: {other:?}"),
    }
}

/// A small workbook with a shared master D5/E5 (si=0, ref=D5:E5), its
/// expressionless follower E5, and two independent shared formulas D6/E6.
fn small_sheet() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="2"><c r="D2"><v>2</v></c><c r="E2"><v>4</v></c></row>"#,
        r#"<row r="3"><c r="D3"><v>5</v></c><c r="E3"><v>6</v></c></row>"#,
        r#"<row r="4"><c r="D4"><v>8</v></c><c r="E4"><v>8</v></c></row>"#,
        r#"<row r="5"><c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>15</v></c>"#,
        r#"<c r="E5"><f t="shared" si="0"/><v>18</v></c></row>"#,
        r#"<row r="6"><c r="D6"><f t="shared" si="1" ref="D6">D5+13</f><v>28</v></c>"#,
        r#"<c r="E6"><f t="shared" si="2" ref="E6">E5+15</f><v>33</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    )
    .to_string()
}

fn fresh_small() -> Spreadsheet {
    let bytes = package(&small_sheet(), false);
    crate::storage::import_spreadsheet_bytes(&bytes, "shared.xlsx", "owner").expect("import")
}

fn assert_valid_shared_groups(xml: &str) {
    let scan = super::xlsx_cell_scan::scan_sheet(xml).expect("scan saved sheet");
    let mut masters: HashMap<String, String> = HashMap::new();
    for entry in &scan.cells {
        let Some(formula) = &entry.formula else {
            continue;
        };
        if formula
            .formula_type
            .as_deref()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("shared"))
        {
            if let Some(si) = formula.si.as_ref().filter(|si| !si.is_empty()) {
                if !formula.text.trim().is_empty() {
                    masters
                        .entry(si.clone())
                        .or_insert_with(|| formula.text.trim().to_string());
                }
            }
        }
    }
    for entry in &scan.cells {
        let Some(formula) = &entry.formula else {
            continue;
        };
        if !formula
            .formula_type
            .as_deref()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("shared"))
        {
            continue;
        }
        let si = formula.si.as_deref().unwrap_or("");
        assert!(
            !si.is_empty(),
            "shared formula at {} has no si",
            entry.reference
        );
        assert!(
            masters.get(si).is_some_and(|text| !text.is_empty()),
            "shared formula at {} has no master for si={si}",
            entry.reference
        );
    }
}

/// Case 1: changing D2 from 2 to 12 refreshes D5/E5/D6/E6 caches while the
/// untouched si=0 and independent groups keep their original shared bytes.
#[test]
fn literal_edit_refreshes_followers_and_keeps_shared_groups_intact() {
    let mut sheet = fresh_small();
    assert_eq!(number_at(&sheet, "4,3"), 15.0);
    assert_eq!(number_at(&sheet, "4,4"), 18.0);
    assert_eq!(number_at(&sheet, "5,3"), 28.0);
    assert_eq!(number_at(&sheet, "5,4"), 33.0);

    set_number(&mut sheet, "1,3", 12.0);
    botsheet_core::recalc::recalculate_workbook(&mut sheet.worksheets);
    assert_eq!(number_at(&sheet, "4,3"), 25.0, "D5 after D2=12");
    assert_eq!(number_at(&sheet, "4,4"), 18.0, "E5 stays live");
    assert_eq!(number_at(&sheet, "5,3"), 38.0, "D6 after D2=12");
    assert_eq!(number_at(&sheet, "5,4"), 33.0, "E6 stays live");

    let produced = crate::storage::produce_xlsx(&sheet).expect("save");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let xml = text_part(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>25</v></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="E5"><f t="shared" si="0"/><v>18</v></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="D6"><f t="shared" si="1" ref="D6">D5+13</f><v>38</v></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="E6"><f t="shared" si="2" ref="E6">E5+15</f><v>33</v></c>"#), "{xml}");
    assert!(!produced.report.is_degraded(), "{:?}", produced.report.warnings);
    assert_valid_shared_groups(&xml);
}

/// Case 2: replacing only D5 with `=SUM(D2:D4)+1` splits si=0, materializes a
/// live concrete E5 formula, and survives reopen plus a second edit to E2.
#[test]
fn replacing_master_splits_group_and_materializes_live_follower() {
    let mut sheet = fresh_small();
    set_formula(&mut sheet, "4,3", "=SUM(D2:D4)+1", 16.0);
    botsheet_core::recalc::recalculate_workbook(&mut sheet.worksheets);
    assert_eq!(number_at(&sheet, "4,3"), 16.0, "D5 replacement");
    assert_eq!(number_at(&sheet, "5,3"), 29.0, "D6 depends on D5");
    assert_eq!(number_at(&sheet, "4,4"), 18.0, "E5 still computes E2:E4");
    assert_eq!(number_at(&sheet, "5,4"), 33.0, "E6 stays live");

    let produced = crate::storage::produce_xlsx(&sheet).expect("save");
    let xml = text_part(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<c r="D5"><f>SUM(D2:D4)+1</f></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="E5"><f>SUM(E2:E4)</f><v>18</v></c>"#), "{xml}");
    assert!(!xml.contains(r#"si="0""#), "si=0 must not survive the split: {xml}");
    assert!(xml.contains(r#"<c r="D6"><f t="shared" si="1" ref="D6">D5+13</f><v>29</v></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="E6"><f t="shared" si="2" ref="E6">E5+15</f><v>33</v></c>"#), "{xml}");
    assert_valid_shared_groups(&xml);

    // Cold reopen from the saved bytes, then change E2 by 1: E5 must still be
    // a live formula (SUM(E2:E4)) and E6 must follow it.
    let mut reopened =
        crate::storage::import_spreadsheet_bytes(&produced.bytes, "shared.xlsx", "owner")
            .expect("reopen");
    assert_eq!(number_at(&reopened, "4,3"), 16.0);
    assert_eq!(number_at(&reopened, "4,4"), 18.0);
    set_number(&mut reopened, "1,4", 5.0);
    botsheet_core::recalc::recalculate_workbook(&mut reopened.worksheets);
    assert_eq!(number_at(&reopened, "4,3"), 16.0);
    assert_eq!(number_at(&reopened, "4,4"), 19.0, "E5 is live after reopen");
    assert_eq!(number_at(&reopened, "5,4"), 34.0, "E6 follows E5");
    let second = crate::storage::produce_xlsx(&reopened).expect("second save");
    let second_xml = text_part(&second.bytes, "xl/worksheets/sheet1.xml");
    assert!(second_xml.contains(r#"<c r="E5"><f>SUM(E2:E4)</f><v>19</v></c>"#), "{second_xml}");
    assert!(second_xml.contains(r#"<c r="E6"><f t="shared" si="2" ref="E6">E5+15</f><v>34</v></c>"#), "{second_xml}");
    assert!(!second_xml.contains(r#"si="0""#));
    assert_valid_shared_groups(&second_xml);
}

/// Case 3: replacing only E5 splits si=0 in place (D5 stays 15), updates E5/E6
/// and leaves the independent D6 shared formula byte-identical.
#[test]
fn replacing_follower_splits_group_without_editing_independent_master() {
    let mut sheet = fresh_small();
    set_formula(&mut sheet, "4,4", "=SUM(E2:E4)+1", 19.0);
    botsheet_core::recalc::recalculate_workbook(&mut sheet.worksheets);
    assert_eq!(number_at(&sheet, "4,3"), 15.0, "D5 remains 15");
    assert_eq!(number_at(&sheet, "4,4"), 19.0, "E5 replacement");
    assert_eq!(number_at(&sheet, "5,4"), 34.0, "E6 follows E5");
    assert_eq!(number_at(&sheet, "5,3"), 28.0, "D6 is untouched");

    let produced = crate::storage::produce_xlsx(&sheet).expect("save");
    let xml = text_part(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(xml.contains(r#"<c r="D5"><f>SUM(D2:D4)</f><v>15</v></c>"#), "{xml}");
    assert!(xml.contains(r#"<c r="E5"><f>SUM(E2:E4)+1</f></c>"#), "{xml}");
    assert!(!xml.contains(r#"si="0""#), "si=0 must not survive the split: {xml}");
    assert!(xml.contains(r#"<c r="D6"><f t="shared" si="1" ref="D6">D5+13</f><v>28</v></c>"#), "D6 bytes changed: {xml}");
    assert!(xml.contains(r#"<c r="E6"><f t="shared" si="2" ref="E6">E5+15</f><v>34</v></c>"#), "{xml}");
    assert!(
        !produced.report.warnings.iter().any(|warning| warning.reference == "D6"),
        "no structured warning may target D6: {:?}",
        produced.report.warnings
    );
    assert_valid_shared_groups(&xml);
}

fn long_sheet(master_formula: &str) -> String {
    let mut rows = String::from(r#"<row r="1"><c r="B1"><v>1</v></c></row>"#);
    for row in 2..=41u32 {
        rows.push_str(&format!(r#"<row r="{row}">"#));
        if row == 2 {
            rows.push_str(&format!(
                r#"<c r="A2"><f t="shared" si="3" ref="A2:A41">{formula}</f><v>2</v></c>"#,
                formula = master_formula
            ));
        } else {
            rows.push_str(&format!(r#"<c r="A{row}"><f t="shared" si="3"/><v>{row}</v></c>"#));
        }
        rows.push_str(&format!(r#"<c r="B{row}"><v>{row}</v></c></row>"#));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
            r#"{rows}</sheetData></worksheet>"#
        ),
        rows = rows
    )
}

/// Case 4: changing only A20 to a literal sentinel materializes all 39
/// surviving translated formulas (endpoints, mixed/absolute refs, named range)
/// with no orphaned si, and preserves the workbook defined name.
#[test]
fn long_group_sentinel_edit_materializes_every_survivor_and_mixed_refs() {
    for master_formula in ["B2+NamedRate", "B$2+$B2+NamedRate"] {
        let bytes = package(&long_sheet(master_formula), true);
        let mut sheet =
            crate::storage::import_spreadsheet_bytes(&bytes, "long.xlsx", "owner")
                .expect("import long group");
        let a20 = sheet.worksheets[0]
            .data
            .get_mut("19,0")
            .expect("A20 model cell");
        a20.formula = None;
        a20.typed = Some(CellValue::Text("SENTINEL".to_string()));
        a20.value = Some("SENTINEL".to_string());

        let produced = crate::storage::produce_xlsx(&sheet).expect("save long group");
        let xml = text_part(&produced.bytes, "xl/worksheets/sheet1.xml");
        assert!(!xml.contains(r#"t="shared""#), "orphaned shared attr: {xml}");
        assert!(!xml.contains("si="), "orphaned si: {xml}");
        assert_eq!(xml.matches("<f>").count(), 39, "39 concrete survivors: {xml}");
        assert!(xml.contains(r#"<c r="A20" t="s"><v>0</v></c>"#), "{xml}");

        let expected = |row: u32| {
            if master_formula == "B2+NamedRate" {
                format!("B{row}+NamedRate")
            } else {
                format!("B$2+$B{row}+NamedRate")
            }
        };
        for row in [2u32, 19, 21, 41] {
            let marker = format!(r#"<c r="A{row}"><f>{}</f>"#, expected(row));
            assert!(xml.contains(&marker), "missing {marker} in {xml}");
        }
        assert!(!xml.contains(r#"<c r="A20"><f>"#), "A20 must be a literal: {xml}");
        let shared = text_part(&produced.bytes, "xl/sharedStrings.xml");
        assert!(shared.contains("SENTINEL"), "{shared}");
        let workbook = text_part(&produced.bytes, "xl/workbook.xml");
        assert!(workbook.contains(r#"<definedName name="NamedRate">Sheet1!$B$1</definedName>"#), "{workbook}");
        assert_valid_shared_groups(&xml);
    }
}

fn formula_cell(formula: &str) -> CellData {
    let mut entry = cell(CellValue::Number(3.0));
    entry.formula = Some(formula.to_string());
    entry
}

/// Array and data-table formulas are distinct range structures: even when a
/// partial edit touches a member, it never enters shared-group reconciliation
/// and never translates siblings as shared followers.
#[test]
fn array_and_datatable_controls_never_enter_shared_reconciliation() {
    let xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c>"#,
        r#"<c r="B2"><f t="array" ref="B2:C3" si="0">SUM(A1:A2)</f><v>3</v></c>"#,
        r#"<c r="E2"><f t="dataTable" ref="E2:F3" dt2D="1" dtr="1" r1="A1" r2="A2"/><v>4</v></c></row>"#,
        r#"<row r="5"><c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>15</v></c>"#,
        r#"<c r="E5"><f t="shared" si="0"/><v>18</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let scan = super::xlsx_cell_scan::scan_sheet(xml).expect("scan structural sheet");
    let derived = super::xlsx_cell_shared::shared_derived_formulas(&scan);
    assert!(derived.contains_key("D5"));
    assert!(!derived.contains_key("B2"));
    assert!(!derived.contains_key("E2"));

    let mut worksheet = crate::types::Worksheet::default();
    worksheet.name = "Sheet1".to_string();
    worksheet.data.insert("1,1".to_string(), formula_cell("=SUM(A1:A2)+1"));
    worksheet.data.insert("1,4".to_string(), formula_cell("=A1*2"));
    let rewrites = super::xlsx_cell_shared::shared_rewrites(&scan, &worksheet, xml);
    assert!(
        rewrites.is_empty(),
        "array/data-table partial edits must not create shared rewrites: {:?}",
        rewrites.keys().collect::<Vec<_>>()
    );

    let mut shared = super::xlsx_shared_strings::SharedStrings::from_xml(None);
    let patch = super::xlsx_cell_patch::patch_cells(
        xml.as_bytes(),
        &worksheet,
        "xl/worksheets/sheet1.xml",
        &mut shared,
    )
    .expect("patch structural controls");
    let out = String::from_utf8_lossy(&patch.xml);
    assert!(out.contains(r#"<c r="B2"><f>SUM(A1:A2)+1</f></c>"#), "{out}");
    assert!(out.contains(r#"<c r="E2"><f>A1*2</f></c>"#), "{out}");
    assert!(out.contains(r#"<c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>15</v></c>"#), "{out}");
    assert!(out.contains(r#"<c r="E5"><f t="shared" si="0"/><v>18</v></c>"#), "{out}");
    for reference in ["B2", "E2"] {
        assert!(
            patch.warnings.iter().any(|warning| warning.reference == reference
                && warning.code == PassthroughWarningCode::FormulaStructureLost),
            "missing FormulaStructureLost for {reference}: {:?}",
            patch.warnings
        );
    }
}
