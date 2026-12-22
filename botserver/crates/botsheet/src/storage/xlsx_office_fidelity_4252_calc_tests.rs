//! Runtime regression for #4252 — the one-unit correction on the pinned
//! `Painel_Financeiro_Completo.xlsx` control must reconcile every dependent
//! total, ratio and chart value through the real workbook engine.

use botsheet_core::dependency_graph::{DepGraph, WorkbookDepGraph};
use botsheet_core::engine::formats::{apply_format_locale, NumberLocale};
use botsheet_core::engine::value::CellValue;
use sha2::Digest;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::handlers::cascade::{recalc_after_edit, CascadeOutcome};
use crate::storage::import_spreadsheet_bytes;
use crate::types::Spreadsheet;

use super::xlsx_office_fidelity_4252_support::cell_key;

const FIXTURE_SHA256: &str = "39e3e650a0fd430cb76424c947acb028344a2d0d402df499d548923b6192a33b";

fn fixture_bytes() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx");
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn import(bytes: &[u8]) -> Spreadsheet {
    import_spreadsheet_bytes(bytes, "Painel_Financeiro_Completo.xlsx", "owner")
        .expect("financial control fixture must import")
}

fn sheet_index(sheet: &Spreadsheet, name: &str) -> usize {
    sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == name)
        .unwrap_or_else(|| panic!("missing worksheet {name}"))
}

fn number(sheet: &Spreadsheet, sheet_name: &str, key: &str) -> f64 {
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

fn close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= 1e-12,
        "{label}: got {actual:.17}, expected {expected:.17}"
    );
}

fn format_of(sheet: &Spreadsheet, sheet_name: &str, key: &str) -> String {
    let index = sheet_index(sheet, sheet_name);
    let key = cell_key(key);
    let cell = sheet.worksheets[index]
        .data
        .get(&key)
        .unwrap_or_else(|| panic!("missing cell {sheet_name}!{key}"));
    cell.format
        .clone()
        .unwrap_or_else(|| panic!("{sheet_name}!{key} has no number format"))
}

fn formula_count(sheet: &Spreadsheet) -> usize {
    sheet
        .worksheets
        .iter()
        .flat_map(|worksheet| worksheet.data.values())
        .filter(|cell| cell.formula.is_some())
        .count()
}

fn assert_no_errors(sheet: &Spreadsheet) {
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

fn charts_of(sheet: &Spreadsheet) -> &[crate::types::ChartConfig] {
    let index = sheet_index(sheet, "Dashboard");
    sheet.worksheets[index]
        .charts
        .as_deref()
        .expect("dashboard charts")
}

fn snapshot(sheet: &Spreadsheet) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    for worksheet in &sheet.worksheets {
        for (key, cell) in &worksheet.data {
            out.insert(
                (worksheet.name.clone(), key.clone()),
                cell.value.clone().unwrap_or_default(),
            );
        }
    }
    out
}

fn apply_k2_correction(sheet: &mut Spreadsheet, value: f64) {
    let index = sheet_index(sheet, "Dados");
    let k2 = sheet.worksheets[index].data.get_mut("1,10").expect("Dados!K2");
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
            assert!(!outcome.hit_cap, "cascade must not hit the recalc cap");
        }
        CascadeOutcome::Sheet(_) => panic!("multi-sheet workbook must use the workbook cascade"),
    }
}

#[test]
fn first_product_render_matches_the_pinned_native_control() {
    let bytes = fixture_bytes();
    let digest = sha2::Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(hex, FIXTURE_SHA256, "fixture identity");

    let package = crate::storage::xlsx_zip_preserve::read_entries(&bytes).expect("package");
    let part = |name: &str| -> String {
        package
            .iter()
            .find(|(entry, _)| entry == name)
            .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
            .unwrap_or_else(|| panic!("missing part {name}"))
    };
    let workbook_xml = part("xl/workbook.xml");
    assert!(workbook_xml.contains(r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#));
    assert!(!workbook_xml.contains("date1904"));
    assert!(workbook_xml.contains("'Dados'!$A$1:$M$457"));
    assert!(workbook_xml.contains("<workbookPr/>"));
    let (sheet2, sheet3, styles) = (
        part("xl/worksheets/sheet2.xml"),
        part("xl/worksheets/sheet3.xml"),
        part("xl/styles.xml"),
    );
    assert!(sheet2.contains(r#"<c r="L2" s="20"><f>K2-J2</f><v></v></c>"#));
    assert!(sheet2.contains(r#"<c r="M2" s="21"><f>IFERROR(K2/J2,0)</f><v></v></c>"#));
    assert!(sheet3.contains(r#"<c r="D5" s="24"><f>B5-C5</f><v></v></c>"#));
    assert!(sheet3.contains(r#"<c r="E5" s="25"><f>IFERROR(D5/B5,0)</f><v></v></c>"#));
    assert!(styles.contains(r#"numFmtId="166" formatCode="R$ #,##0""#));
    assert!(styles.contains(r#"numFmtId="167" formatCode="0.0%""#));

    // Original caches are present but empty (unknown), never a plausible zero.
    let worksheet_parts: Vec<String> = package
        .iter()
        .filter(|(name, _)| name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"))
        .map(|(name, _)| part(name))
        .collect();
    assert_eq!(
        worksheet_parts
            .iter()
            .map(|xml| xml.matches("<f>").count())
            .sum::<usize>(),
        1436
    );
    assert_eq!(
        worksheet_parts
            .iter()
            .map(|xml| xml.matches("<c ").count())
            .sum::<usize>(),
        6773,
        "source workbook entity count"
    );
    assert_eq!(
        worksheet_parts
            .iter()
            .map(|xml| xml.matches("</f><v></v></c>").count())
            .sum::<usize>(),
        1436,
        "all original formula caches are empty/unknown"
    );
    assert_eq!(
        package
            .iter()
            .filter(|(name, _)| name.starts_with("xl/charts/") && name.ends_with(".xml"))
            .map(|(name, _)| part(name).matches("<numCache").count())
            .sum::<usize>(),
        0,
        "original charts carry no value caches"
    );

    let sheet = import(&bytes);
    assert_eq!(
        sheet
            .worksheets
            .iter()
            .map(|worksheet| worksheet.name.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Dashboard",
            "Dados",
            "Pivot Mensal",
            "Pivot Categoria",
            "Pivot C. Custo",
            "DRE Comparativo",
            "Leia-me",
        ]
    );
    assert_eq!(
        sheet
            .worksheets
            .iter()
            .map(|worksheet| worksheet.data.len())
            .sum::<usize>(),
        6630,
        "model keeps every non-empty cell (6,773 source cells minus 143 empty placeholders)"
    );
    assert_eq!(formula_count(&sheet), 1436);
    assert_no_errors(&sheet);

    close(number(&sheet, "Dados", "L2"), -3076.0, "Dados!L2 baseline");
    close(
        number(&sheet, "Dados", "M2"),
        34144.0 / 37220.0,
        "Dados!M2 baseline",
    );
    close(
        number(&sheet, "Pivot Mensal", "B5"),
        193311.0,
        "Pivot Mensal!B5 baseline",
    );
    close(
        number(&sheet, "Pivot Mensal", "C5"),
        185509.0,
        "Pivot Mensal!C5 baseline",
    );
    close(
        number(&sheet, "Pivot Mensal", "D5"),
        7802.0,
        "Pivot Mensal!D5 baseline",
    );
    close(
        number(&sheet, "Pivot Mensal", "E5"),
        7802.0 / 193311.0,
        "Pivot Mensal!E5 baseline",
    );

    // Stored formats and their localized display agree with the control.
    let money = format_of(&sheet, "Pivot Mensal", "B5");
    assert_eq!(money, "R$ #,##0");
    assert_eq!(
        apply_format_locale(&CellValue::Number(193311.0), &money, NumberLocale::PT),
        "R$ 193.311"
    );
    let percent = format_of(&sheet, "Pivot Mensal", "E5");
    assert_eq!(percent, "0.0%");
    assert_eq!(
        apply_format_locale(
            &CellValue::Number(7802.0 / 193311.0),
            &percent,
            NumberLocale::PT
        ),
        "4,0%"
    );
    assert_eq!(
        apply_format_locale(
            &CellValue::Number(34144.0),
            &format_of(&sheet, "Dados", "K2"),
            NumberLocale::PT
        ),
        "R$ 34.144"
    );

    let charts = charts_of(&sheet);
    assert_eq!(charts.len(), 4, "four native charts survive import");
    assert_eq!(charts[0].datasets.len(), 2);
    assert_eq!(charts[0].datasets[0].data.len(), 24);
    close(
        charts[0].datasets[0].data[0],
        193311.0,
        "chart1 revenue point",
    );
    close(
        charts[0].datasets[1].data[0],
        185509.0,
        "chart1 expense point",
    );
    assert_eq!(charts[0].labels.len(), 24);
    assert_eq!(charts[0].labels[0], "Jan/23");
    close(
        charts[1].datasets[0].data[0],
        7802.0 / 193311.0,
        "chart2 margin point",
    );
}

#[test]
fn one_unit_correction_reconciles_dependents_other_months_and_charts() {
    let mut sheet = import(&fixture_bytes());
    let before = snapshot(&sheet);
    apply_k2_correction(&mut sheet, 34145.0);
    assert_no_errors(&sheet);
    assert_eq!(formula_count(&sheet), 1436);

    let expected_after = [
        ("Dados", "K2", 34145.0),
        ("Dados", "L2", -3075.0),
        ("Dados", "M2", 34145.0 / 37220.0),
        ("Pivot Mensal", "B5", 193312.0),
        ("Pivot Mensal", "D5", 7803.0),
        ("Pivot Mensal", "E5", 7803.0 / 193312.0),
        ("Pivot Mensal", "H5", 193312.0 / 199942.0),
        ("Pivot Mensal", "B29", 6684517.0),
        ("Pivot Mensal", "D29", 914056.0),
        ("Pivot Mensal", "E29", 914056.0 / 6684517.0),
        ("Pivot Mensal", "H29", 6684517.0 / 6736549.0),
        ("Pivot Categoria", "C5", 108769.0),
        ("Pivot Categoria", "C9", 614301.0),
        ("Pivot Categoria", "K5", 1198181.0),
        ("Pivot Categoria", "K9", 6684517.0),
        ("Pivot Categoria", "L5", 0.20764042942149682),
        ("Pivot Categoria", "L9", 1.1584025955638553),
        ("DRE Comparativo", "B6", 526751.0),
        ("DRE Comparativo", "C6", 0.17691340680333614),
        ("DRE Comparativo", "C7", 0.050738366475216554),
        ("DRE Comparativo", "C8", 0.31870448917547256),
        ("DRE Comparativo", "C9", 0.4536437375459747),
        ("DRE Comparativo", "F6", 144679.0),
        ("DRE Comparativo", "G6", 0.27466298118086163),
        ("DRE Comparativo", "B10", 2977451.0),
        ("DRE Comparativo", "C12", 0.06347510001004214),
        ("DRE Comparativo", "C13", 0.04526086239538451),
        ("DRE Comparativo", "C14", 0.40681274015928387),
        ("DRE Comparativo", "C15", 0.04569243960689865),
        ("DRE Comparativo", "C16", 0.0886577142663305),
        ("DRE Comparativo", "C17", 0.0822062227052603),
        ("DRE Comparativo", "C18", 0.12629830012315904),
        ("DRE Comparativo", "C19", 0.04554499805370433),
        ("DRE Comparativo", "C20", 0.9039483773200634),
        ("DRE Comparativo", "F10", 729615.0),
        ("DRE Comparativo", "G10", 0.24504685383571378),
        ("DRE Comparativo", "B21", 285989.0),
        ("DRE Comparativo", "F21", 342078.0),
        ("DRE Comparativo", "G21", 1.1961229278049155),
        ("DRE Comparativo", "B22", 0.09605162267993662),
        ("DRE Comparativo", "F22", 0.07337266056724591),
        ("DRE Comparativo", "G22", 0.763887777427128),
    ];
    for (sheet_name, key, expected) in expected_after {
        close(
            number(&sheet, sheet_name, key),
            expected,
            &format!("{sheet_name}!{key} after correction"),
        );
    }

    let after = snapshot(&sheet);
    let changed: BTreeSet<(String, String)> = after
        .iter()
        .filter(|entry| {
            let (key, value) = *entry;
            before.get(key) != Some(value)
        })
        .map(|(key, _)| key.clone())
        .collect();
    let expected_changed: BTreeSet<(String, String)> = expected_after
        .iter()
        .map(|(sheet_name, key, _)| (sheet_name.to_string(), key.to_string()))
        .collect();
    assert_eq!(changed, expected_changed, "complete dependent set");

    // Another month, unrelated 2024 cost centers and 2024 sums stay put.
    close(number(&sheet, "Pivot Mensal", "B6"), 201038.0, "Feb/23 revenue");
    close(number(&sheet, "Pivot Mensal", "C6"), 189993.0, "Feb/23 expense");
    close(number(&sheet, "Pivot Mensal", "D6"), 11045.0, "Feb/23 result");
    close(
        number(&sheet, "Pivot Mensal", "E6"),
        11045.0 / 201038.0,
        "Feb/23 margin",
    );
    close(number(&sheet, "Pivot Categoria", "D5"), 124103.0, "Q2/23 fixed");
    close(number(&sheet, "Pivot Categoria", "F5"), 152414.0, "Q4/23 fixed");
    close(
        number(&sheet, "Pivot C. Custo", "B11"),
        3707066.0,
        "2024 cost-center revenue",
    );
    close(
        number(&sheet, "Pivot C. Custo", "C11"),
        3078999.0,
        "2024 cost-center expense",
    );
    close(
        number(&sheet, "Dashboard", "A7"),
        3707066.0,
        "2024 annual revenue",
    );
    close(
        number(&sheet, "DRE Comparativo", "D6"),
        671430.0,
        "2024 DRE category",
    );

    let charts = charts_of(&sheet);
    close(
        charts[0].datasets[0].data[0],
        193312.0,
        "chart1 refreshed revenue point",
    );
    close(
        charts[0].datasets[1].data[0],
        185509.0,
        "chart1 refreshed expense point",
    );
    assert_eq!(charts[0].labels[0], "Jan/23");
    close(
        charts[1].datasets[0].data[0],
        7803.0 / 193312.0,
        "chart2 refreshed margin point",
    );
    close(
        charts[2].datasets[0].data[0],
        1198181.0,
        "chart3 refreshed category total",
    );
}
