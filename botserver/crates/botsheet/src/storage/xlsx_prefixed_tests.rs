//! Prefixed-worksheet binding and scan regressions (#4249).

use super::xlsx_prefixed_fixture::{
    alt_style, default_style, entries_text, fin204_entries, fin204_entries_with, fin204_merges,
    fin204_formula, fin204_number, fin204_text, replace_entry, workbook_rels_xml, x_style,
    Style, R_NS, S_NS,
};
use crate::types::{CellData, Spreadsheet};
use botsheet_core::engine::value::{format_number, CellValue};
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

pub(super) fn fin204_cell(row: u32, col: u32) -> CellData {
    let mut cell = CellData {
        value: None,
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    };
    if let Some(text) = fin204_text(row, col) {
        cell.value = Some(text.clone());
        cell.typed = Some(CellValue::Text(text));
    } else if let Some((formula, cached)) = fin204_formula(row, col) {
        let number = if cached == "1" { 1.0 } else { 0.0 };
        cell.value = Some(cached);
        cell.typed = Some(CellValue::Number(number));
        cell.formula = Some(format!("={formula}"));
    } else {
        let number = fin204_number(row, col).expect("fixture number cell");
        cell.value = Some(format_number(number));
        cell.typed = Some(CellValue::Number(number));
    }
    cell
}

pub(super) fn fin204_model(original: &[u8]) -> Spreadsheet {
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(original.to_vec());
    model.source_path = Some("drive/fin-204.xlsx".to_string());
    model.source_bucket = Some("gbo".to_string());
    let worksheet = &mut model.worksheets[0];
    worksheet.name = "Daily review".to_string();
    worksheet.merged_cells = Some(fin204_merges());
    for row in 1..=15u32 {
        for col in 0..8u32 {
            worksheet
                .data
                .insert(format!("{},{}", row - 1, col), fin204_cell(row, col));
        }
    }
    model
}

pub(super) fn zip_entries(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(name.as_str(), options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

pub(super) fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub(super) fn cell_fragment(xml: &str, reference: &str) -> String {
    let scan = super::xlsx_cell_scan::scan_sheet(xml).expect("scan worksheet");
    let cell = scan
        .cells
        .iter()
        .find(|cell| cell.reference == reference)
        .unwrap_or_else(|| panic!("missing cell {reference}"));
    xml[cell.start..cell.end].to_string()
}

fn edited_model(original: &[u8]) -> Spreadsheet {
    let mut model = fin204_model(original);
    let mut edited = model.worksheets[0]
        .data
        .get("6,4")
        .cloned()
        .expect("E7");
    edited.typed = Some(CellValue::Number(18.0));
    edited.value = Some("18".to_string());
    model.worksheets[0].data.insert("6,4".to_string(), edited);
    model
}

#[test]
fn fin204_prefixed_workbook_binds_existing_sheet_and_scans_every_cell() {
    for style in [default_style(), x_style(), alt_style()] {
        let entries = fin204_entries(&style);
        let original = zip_entries(&entries);
        let model = fin204_model(&original);
        let resolution =
            super::xlsx_workbook::resolve_bindings(&entries, &model).expect("resolve bindings");
        assert!(
            !resolution.preserve_structure,
            "style {:?} must resolve structurally",
            style.main
        );
        assert_eq!(resolution.bindings.len(), 1, "style {:?}", style.main);
        let binding = &resolution.bindings[0];
        assert_eq!(binding.name, "Daily review");
        assert_eq!(binding.orig_name, "Daily review");
        assert_eq!(binding.sheet_id, "1");
        assert_eq!(binding.rid, "rId1");
        assert_eq!(binding.target, "xl/worksheets/sheet1.xml");
        assert!(!binding.is_new);
        assert!(resolution.deleted_targets.is_empty());

        let sheet_xml = entries_text(&entries, "xl/worksheets/sheet1.xml");
        let scan = super::xlsx_cell_scan::scan_sheet(&sheet_xml).expect("scan prefixed sheet");
        assert_eq!(scan.rows.len(), 15, "style {:?}", style.main);
        assert_eq!(scan.cells.len(), 120, "style {:?}", style.main);
        assert_eq!(scan.main_prefix, style.main);
        let refs: HashSet<&str> = scan
            .cells
            .iter()
            .map(|cell| cell.reference.as_str())
            .collect();
        assert_eq!(refs.len(), 120, "duplicate cell coordinate");
        assert!(refs.contains("A1") && refs.contains("H15"));
        assert!(!refs.contains("Z99"), "foreign-namespace cell must be ignored");
        let f7 = scan
            .cells
            .iter()
            .find(|cell| cell.reference == "F7")
            .expect("F7");
        assert_eq!(
            f7.formula.as_ref().map(|formula| formula.text.as_str()),
            Some("D7-E7")
        );
        let g7 = scan
            .cells
            .iter()
            .find(|cell| cell.reference == "G7")
            .expect("G7");
        assert_eq!(
            g7.formula.as_ref().map(|formula| formula.text.as_str()),
            Some("IFERROR(E7/D7,0)")
        );

        let merged =
            super::xlsx_passthrough::merge_into_original_report(&original, &model).expect("merge");
        let before = parts(&original);
        let after = parts(&merged.bytes);
        assert_eq!(
            before, after,
            "no-edit save must stay byte-identical for style {:?}",
            style.main
        );
        assert!(
            !after
                .iter()
                .any(|(name, _)| name == "xl/worksheets/sheet2.xml"),
            "no replacement sheet may be added"
        );
    }
}

#[test]
fn hundred_prefixed_workbook_variants_bind_one_sheet_and_scan_120_cells() {
    for index in 0..100u32 {
        let style = Style {
            main: format!("p{index}"),
            rel: format!("rq{index}"),
            rels: format!("rp{index}"),
            ct: format!("ct{index}"),
            multiline: index % 2 == 0,
        };
        let target = match index % 3 {
            0 => "worksheets/sheet1.xml",
            1 => "/xl/worksheets/sheet1.xml",
            _ => "../xl/worksheets/sheet1.xml",
        };
        let entries = fin204_entries_with(&style, Some(target), false);
        let sheet_xml = entries_text(&entries, "xl/worksheets/sheet1.xml");
        let scan = super::xlsx_cell_scan::scan_sheet(&sheet_xml).expect("scan variant");
        assert_eq!(scan.rows.len(), 15, "variant {index}");
        assert_eq!(scan.cells.len(), 120, "variant {index}");
        let model = fin204_model(&[]);
        let resolution =
            super::xlsx_workbook::resolve_bindings(&entries, &model).expect("resolve variant");
        assert_eq!(resolution.bindings.len(), 1, "variant {index}");
        assert!(!resolution.bindings[0].is_new, "variant {index}");
        assert_eq!(
            resolution.bindings[0].target, "xl/worksheets/sheet1.xml",
            "variant {index}"
        );
    }
}

#[test]
fn namespace_variants_and_foreign_elements_are_resolved_by_expanded_name() {
    for style in [default_style(), x_style(), alt_style()] {
        let entries = fin204_entries(&style);
        let workbook = entries_text(&entries, "xl/workbook.xml");
        let rel_attr = format!("{}:id=\"rId1\"", style.rel);
        assert!(
            workbook.contains(&rel_attr),
            "missing relationship attr: {workbook}"
        );
        if style.main.is_empty() {
            assert!(workbook.contains(&format!("xmlns=\"{}\"", S_NS)));
        } else {
            assert!(workbook.contains(&format!("xmlns:{}=\"{}\"", style.main, S_NS)));
        }
        if style.multiline {
            assert!(workbook.contains('\n'), "expected multiline start tags");
        }
        let scan = super::xlsx_cell_scan::scan_sheet(&entries_text(
            &entries,
            "xl/worksheets/sheet1.xml",
        ))
        .expect("scan");
        assert_eq!(scan.cells.len(), 120);
        assert!(!scan.cells.iter().any(|cell| cell.reference == "Z99"));
        let model = fin204_model(&zip_entries(&entries));
        let resolution =
            super::xlsx_workbook::resolve_bindings(&entries, &model).expect("resolve");
        assert_eq!(resolution.bindings.len(), 1);
        assert_eq!(resolution.bindings[0].name, "Daily review");
    }

    // Same local name in a foreign default namespace is not a worksheet sheet.
    let mut entries = fin204_entries(&default_style());
    replace_entry(
        &mut entries,
        "xl/workbook.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"{}\" xmlns:r=\"{}\"><sheets>\
<sheet xmlns=\"urn:example:foreign\" name=\"Ghost\" sheetId=\"9\" r:id=\"rId99\"/>\
<sheet name=\"Daily review\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
            S_NS, R_NS
        ),
    );
    let model = fin204_model(&zip_entries(&entries));
    let resolution = super::xlsx_workbook::resolve_bindings(&entries, &model).expect("resolve");
    assert_eq!(resolution.bindings.len(), 1);
    assert_eq!(resolution.bindings[0].name, "Daily review");
    assert_eq!(resolution.bindings[0].target, "xl/worksheets/sheet1.xml");
}

#[test]
fn missing_or_ambiguous_relationship_targets_never_add_a_sheet() {
    for style in [default_style(), x_style()] {
        let base = fin204_entries(&style);
        let model = edited_model(&zip_entries(&base));

        let mut missing = base.clone();
        replace_entry(
            &mut missing,
            "xl/_rels/workbook.xml.rels",
            workbook_rels_xml(&style, None, false),
        );
        let resolution =
            super::xlsx_workbook::resolve_bindings(&missing, &model).expect("resolve missing");
        assert!(resolution.preserve_structure);
        assert_eq!(resolution.bindings.len(), 1);
        assert_eq!(resolution.bindings[0].name, "Daily review");
        assert_eq!(resolution.bindings[0].target, "");
        assert!(!resolution.bindings[0].is_new);
        let missing_bytes = zip_entries(&missing);
        let merged = super::xlsx_passthrough::merge_into_original_report(&missing_bytes, &model)
            .expect("merge missing");
        assert_eq!(parts(&missing_bytes), parts(&merged.bytes));
        assert!(!parts(&merged.bytes)
            .iter()
            .any(|(name, _)| name == "xl/worksheets/sheet2.xml"));

        let mut ambiguous = base.clone();
        replace_entry(
            &mut ambiguous,
            "xl/_rels/workbook.xml.rels",
            workbook_rels_xml(&style, Some("worksheets/sheet1.xml"), true),
        );
        let resolution =
            super::xlsx_workbook::resolve_bindings(&ambiguous, &model).expect("resolve ambiguous");
        assert!(resolution.preserve_structure);
        assert_eq!(resolution.bindings.len(), 1);
        assert_eq!(resolution.bindings[0].target, "");
        assert!(!resolution.bindings[0].is_new);
        let ambiguous_bytes = zip_entries(&ambiguous);
        let merged =
            super::xlsx_passthrough::merge_into_original_report(&ambiguous_bytes, &model)
                .expect("merge ambiguous");
        assert_eq!(parts(&ambiguous_bytes), parts(&merged.bytes));
        assert!(!parts(&merged.bytes)
            .iter()
            .any(|(name, _)| name == "xl/worksheets/sheet2.xml"));
    }

    let style = x_style();
    let mut no_part = fin204_entries(&style);
    no_part.retain(|(name, _)| name != "xl/worksheets/sheet1.xml");
    let model = edited_model(&zip_entries(&no_part));
    let no_part_bytes = zip_entries(&no_part);
    let merged = super::xlsx_passthrough::merge_into_original_report(&no_part_bytes, &model)
        .expect("merge missing part");
    assert_eq!(parts(&no_part_bytes), parts(&merged.bytes));
    assert_eq!(merged.report.warning_codes(), "worksheet_not_patched");
}

#[test]
fn workbook_meta_rejects_duplicate_sheet_identity_instead_of_binding_first_part() {
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"{S_NS}\" xmlns:r=\"{R_NS}\"><sheets>\
<sheet name=\"Budget\" sheetId=\"1\" r:id=\"rId1\"/>\
<sheet name=\"Budget\" sheetId=\"1\" r:id=\"rId2\"/>\
</sheets></workbook>"
    );
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet2.xml\"/>\
</Relationships>"
        .to_string();
    let entries = vec![
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), rels.into_bytes()),
        ("xl/worksheets/sheet1.xml".to_string(), b"<worksheet/>".to_vec()),
        ("xl/worksheets/sheet2.xml".to_string(), b"<worksheet/>".to_vec()),
    ];
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.worksheets[0].name = "Budget".to_string();
    let resolution = super::xlsx_workbook::resolve_bindings(&entries, &model)
        .expect("resolve duplicate identity");
    assert!(resolution.preserve_structure);
    assert_eq!(resolution.bindings.len(), 1);
    assert_eq!(resolution.bindings[0].name, "Budget");
    assert_eq!(resolution.bindings[0].target, "");
    assert!(!resolution.bindings[0].is_new);
    assert!(resolution.deleted_targets.is_empty());
}

#[test]
fn workbook_meta_binds_reordered_sheets_by_unique_identity() {
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"{S_NS}\" xmlns:r=\"{R_NS}\"><sheets>\
<sheet name=\"Notes\" sheetId=\"5\" r:id=\"rId2\"/>\
<sheet name=\"Budget\" sheetId=\"3\" r:id=\"rId1\"/>\
</sheets></workbook>"
    );
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet2.xml\"/>\
</Relationships>"
        .to_string();
    let entries = vec![
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), rels.into_bytes()),
        ("xl/worksheets/sheet1.xml".to_string(), b"<worksheet/>".to_vec()),
        ("xl/worksheets/sheet2.xml".to_string(), b"<worksheet/>".to_vec()),
    ];
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.worksheets[0].name = "Budget".to_string();
    let mut notes = model.worksheets[0].clone();
    notes.name = "Notes".to_string();
    model.worksheets.push(notes);
    let resolution =
        super::xlsx_workbook::resolve_bindings(&entries, &model).expect("resolve reordered");
    assert!(!resolution.preserve_structure);
    assert_eq!(resolution.bindings.len(), 2);
    assert_eq!(resolution.bindings[0].name, "Budget");
    assert_eq!(resolution.bindings[0].rid, "rId1");
    assert_eq!(resolution.bindings[0].target, "xl/worksheets/sheet1.xml");
    assert_eq!(resolution.bindings[1].name, "Notes");
    assert_eq!(resolution.bindings[1].rid, "rId2");
    assert_eq!(resolution.bindings[1].target, "xl/worksheets/sheet2.xml");
    assert!(resolution.deleted_targets.is_empty());
}
