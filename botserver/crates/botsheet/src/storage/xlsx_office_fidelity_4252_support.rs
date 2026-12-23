//! Shared runtime helpers for the #4252 xlsx fidelity regressions.

use botsheet_core::dependency_graph::{DepGraph, WorkbookDepGraph};
use botsheet_core::engine::value::CellValue;
use std::path::PathBuf;

use crate::handlers::cascade::{recalc_after_edit, CascadeOutcome};
use crate::storage::import_spreadsheet_bytes;
use crate::storage::xlsx_zip_preserve::{read_entries, write_package};
use crate::storage::{produce_xlsx, XlsxPlan};
use crate::types::Spreadsheet;

pub(super) type Parts = Vec<(String, Vec<u8>)>;

pub(super) fn fixture_bytes() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx");
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

pub(super) fn import(bytes: &[u8]) -> Spreadsheet {
    import_spreadsheet_bytes(bytes, "Painel_Financeiro_Completo.xlsx", "owner")
        .expect("financial control fixture must import")
}

pub(super) fn sheet_index(sheet: &Spreadsheet, name: &str) -> usize {
    sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == name)
        .unwrap_or_else(|| panic!("missing worksheet {name}"))
}

/// Maps an A1 reference such as `L2` to the worksheet data key `1,11`.
/// Plain `row,col` keys are returned unchanged.
pub(super) fn cell_key(reference: &str) -> String {
    if reference.contains(',') {
        return reference.to_string();
    }
    let split = reference
        .find(|ch: char| ch.is_ascii_digit())
        .unwrap_or_else(|| panic!("invalid cell reference {reference}"));
    let (letters, digits) = reference.split_at(split);
    let mut column = 0u32;
    for ch in letters.chars() {
        let upper = ch.to_ascii_uppercase();
        assert!(upper.is_ascii_alphabetic(), "invalid cell reference {reference}");
        column = column * 26 + (upper as u32 - 'A' as u32 + 1);
    }
    let row: u32 = digits
        .parse()
        .unwrap_or_else(|_| panic!("invalid cell reference {reference}"));
    assert!(row > 0 && column > 0, "invalid cell reference {reference}");
    format!("{},{}", row - 1, column - 1)
}

pub(super) fn number(sheet: &Spreadsheet, sheet_name: &str, key: &str) -> f64 {
    let index = sheet_index(sheet, sheet_name);
    let key = cell_key(key);
    let cell = sheet.worksheets[index]
        .data
        .get(&key)
        .unwrap_or_else(|| panic!("missing cell {sheet_name}!{key}"));
    match &cell.typed {
        Some(CellValue::Number(value)) => *value,
        _ => cell
            .value
            .as_deref()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or_else(|| panic!("{sheet_name}!{key} is not numeric: {:?}", cell.value)),
    }
}

pub(super) fn close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= 1e-12,
        "{label}: got {actual:.17}, expected {expected:.17}"
    );
}

pub(super) fn apply_k2_correction(sheet: &mut Spreadsheet, value: f64) {
    let index = sheet_index(sheet, "Dados");
    let k2 = sheet.worksheets[index]
        .data
        .get_mut("1,10")
        .expect("Dados!K2");
    k2.value = Some(CellValue::Number(value).display());
    k2.typed = Some(CellValue::Number(value));
    k2.formula = None;
    let mut graphs: Vec<DepGraph> = sheet.worksheets.iter().map(DepGraph::build).collect();
    let mut workbook = WorkbookDepGraph::build(&sheet.worksheets);
    let outcome = recalc_after_edit(
        &mut sheet.worksheets,
        &mut graphs,
        index,
        &[(1, 10)],
        100_000,
        Some(&mut workbook),
    );
    match outcome {
        CascadeOutcome::Workbook(outcome) => {
            assert!(outcome.is_complete(), "cascade must cover every dependent");
        }
        CascadeOutcome::Sheet(_) => panic!("multi-sheet workbook must use the workbook cascade"),
    }
}

pub(super) fn assert_no_errors(sheet: &Spreadsheet) {
    for worksheet in &sheet.worksheets {
        for (key, cell) in &worksheet.data {
            if let Some(CellValue::Error(code)) = &cell.typed {
                panic!("{}!{key} carries error {code}", worksheet.name);
            }
            if let Some(value) = cell.value.as_deref() {
                if matches!(
                    value,
                    "#REF!" | "#VALUE!" | "#DIV/0!" | "#NAME?" | "#NUM!" | "#ERROR!"
                ) {
                    panic!("{}!{key} carries error {value}", worksheet.name);
                }
            }
        }
    }
}

pub(super) fn save(sheet: &Spreadsheet) -> Vec<u8> {
    let produced = produce_xlsx(sheet).expect("preserve save must succeed");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    assert!(
        !produced.report.is_degraded(),
        "unexpected fidelity warnings: {:?}",
        produced.report.warnings
    );
    produced.bytes
}

pub(super) fn part_text(parts: &Parts, name: &str) -> String {
    parts
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

pub(super) fn part_bytes(parts: &Parts, name: &str) -> Vec<u8> {
    parts
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data.clone())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

pub(super) fn replace_part(parts: &mut Parts, name: &str, from: &str, to: &str) {
    let (_, data) = parts
        .iter_mut()
        .find(|(entry, _)| entry == name)
        .unwrap_or_else(|| panic!("missing part {name}"));
    let text = String::from_utf8_lossy(data.as_slice()).into_owned();
    assert!(text.contains(from), "{name}: replacement source not found");
    *data = text.replacen(from, to, 1).into_bytes();
}

pub(super) fn cell_xml(xml: &str, reference: &str) -> String {
    let needle = format!(r#"<c r="{reference}""#);
    let start = xml
        .find(&needle)
        .unwrap_or_else(|| panic!("missing cell {reference}"));
    let rest = &xml[start..];
    let end = rest
        .find("</c>")
        .map(|offset| start + offset + 4)
        .or_else(|| rest.find("/>").map(|offset| start + offset + 2))
        .unwrap_or_else(|| panic!("unterminated cell {reference}"));
    xml[start..end].to_string()
}

pub(super) fn formula_bodies(parts: &Parts, part: &str) -> Vec<String> {
    let xml = part_text(parts, part);
    let mut bodies = Vec::new();
    let mut rest = xml.as_str();
    while let Some(position) = rest.find("<f>") {
        let after = &rest[position + 3..];
        let Some(close) = after.find("</f>") else {
            break;
        };
        bodies.push(after[..close].to_string());
        rest = &after[close + 4..];
    }
    bodies
}

pub(super) fn total_formulas(parts: &Parts) -> usize {
    parts
        .iter()
        .filter(|(name, _)| name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"))
        .map(|(name, _)| formula_bodies(parts, name).len())
        .sum()
}

pub(super) fn section(xml: &str, open: &str, close: &str) -> String {
    let start = xml
        .find(open)
        .unwrap_or_else(|| panic!("missing section {open}"));
    let end = xml[start..]
        .find(close)
        .map(|offset| start + offset + close.len())
        .unwrap_or_else(|| panic!("unterminated section {open}"));
    xml[start..end].to_string()
}

pub(super) fn stale_control_package() -> Vec<u8> {
    let original = fixture_bytes();
    let mut parts = read_entries(&original).expect("package");
    replace_part(
        &mut parts,
        "xl/worksheets/sheet3.xml",
        r##"<c r="B5" s="24"><f>SUMIFS(Dados!$K$2:$K$457,Dados!$D$2:$D$457,$A5,Dados!$H$2:$H$457,"Receita")</f><v></v></c>"##,
        r##"<c r="B5" s="24"><f>SUMIFS(Dados!$K$2:$K$457,Dados!$D$2:$D$457,$A5,Dados!$H$2:$H$457,"Receita")</f><v>193311</v></c>"##,
    );
    replace_part(
        &mut parts,
        "xl/worksheets/sheet2.xml",
        r#"<c r="L2" s="20"><f>K2-J2</f><v></v></c>"#,
        r#"<c r="L2" s="20"><f>K2-J2</f><v>999</v></c>"#,
    );
    replace_part(
        &mut parts,
        "xl/charts/chart1.xml",
        r#"<numRef><f>'Pivot Mensal'!$B$5:$B$28</f></numRef>"#,
        r#"<numRef><f>'Pivot Mensal'!$B$5:$B$28</f><numCache><formatCode>General</formatCode><ptCount val="24"/><pt idx="0"><v>193311</v></pt></numCache></numRef>"#,
    );
    write_package(&original, &parts).expect("write stale control package")
}
