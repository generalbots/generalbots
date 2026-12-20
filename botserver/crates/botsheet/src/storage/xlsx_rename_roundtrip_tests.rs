//! Full save / cold reopen / second save regression for #4251.
//!
//! Drives the real import → model rename → preserve save → import loop on the
//! pinned finance workbook, proves rename-back restores every chart part and
//! that an edit after rename still drives the intended chart series. Also
//! proves a stale chart reference with plausible cached points aborts the save.

use crate::storage::xlsx_rename_model::rename_worksheet_model;
use crate::storage::xlsx_zip_preserve::{read_entries, write_package};
use crate::storage::{import_spreadsheet_bytes, produce_xlsx, XlsxPlan};
use crate::types::{ChartConfig, Spreadsheet};
use botsheet_core::engine::value::CellValue;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    read_entries(bytes).expect("zip entries")
}

fn entry_bytes(entries: &[(String, Vec<u8>)], name: &str) -> Vec<u8> {
    entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data.clone())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

fn entry_text(entries: &[(String, Vec<u8>)], name: &str) -> String {
    String::from_utf8(entry_bytes(entries, name)).expect("UTF-8 part")
}

fn formula_bodies(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while let Some(relative) = xml[offset..].find("<f") {
        let start = offset + relative;
        let after = &xml[start + 2..];
        let Some(gt) = after.find('>') else {
            break;
        };
        let next = after.as_bytes().first().copied().unwrap_or(b'>');
        if !(next == b'>' || next.is_ascii_whitespace()) {
            offset = start + 2;
            continue;
        }
        let body_start = start + 2 + gt + 1;
        let Some(close_relative) = xml[body_start..].find("</f>") else {
            break;
        };
        let close = body_start + close_relative;
        out.push(xml[body_start..close].to_string());
        offset = close + 4;
    }
    out
}

fn assert_series_close(actual: &[f64], expected: &[f64], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: length");
    for (index, (left, right)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (left - right).abs() < 1e-6,
            "{label}[{index}]: {left} != {right}"
        );
    }
}

fn chart_by_part<'a>(sheet: &'a Spreadsheet, part: &str) -> &'a ChartConfig {
    sheet
        .worksheets
        .iter()
        .filter_map(|worksheet| worksheet.charts.as_ref())
        .flatten()
        .find(|chart| {
            chart
                .definition
                .as_ref()
                .is_some_and(|definition| definition.part == part)
        })
        .unwrap_or_else(|| panic!("chart part {part} missing from model"))
}

fn monthly_chart1() -> Vec<&'static str> {
    vec![
        "'Monthly Totals'!B4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$B$5:$B$28",
        "'Monthly Totals'!C4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$C$5:$C$28",
    ]
}

fn monthly_chart2() -> Vec<&'static str> {
    vec![
        "'Monthly Totals'!E4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$E$5:$E$28",
    ]
}

#[test]
fn finance_workbook_rename_save_reopen_second_save_rename_back_and_source_edit() {
    let original = fs::read(fixture_path()).expect("finance fixture");
    assert_eq!(
        sha256_hex(&original),
        "39e3e650a0fd430cb76424c947acb028344a2d0d402df499d548923b6192a33b",
        "fixture identity"
    );
    let original_entries = entries(&original);
    let original_chart1 = entry_bytes(&original_entries, "xl/charts/chart1.xml");
    let original_chart2 = entry_bytes(&original_entries, "xl/charts/chart2.xml");
    let original_chart3 = entry_bytes(&original_entries, "xl/charts/chart3.xml");
    let original_chart4 = entry_bytes(&original_entries, "xl/charts/chart4.xml");

    let mut sheet = import_spreadsheet_bytes(
        &original,
        "Painel_Financeiro_Completo.xlsx",
        "owner",
    )
    .expect("import finance workbook");
    assert_eq!(sheet.source_bytes.as_deref(), Some(original.as_slice()));
    let pivot_index = sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Pivot Mensal")
        .expect("Pivot Mensal tab");
    assert_eq!(pivot_index, 2, "third tab is Pivot Mensal");

    let chart1_before = chart_by_part(&sheet, "xl/charts/chart1.xml")
        .definition
        .clone()
        .expect("chart1 definition");
    let chart2_before = chart_by_part(&sheet, "xl/charts/chart2.xml")
        .definition
        .clone()
        .expect("chart2 definition");
    let values_chart1_0 = chart1_before.series[0].values.clone();
    let values_chart1_1 = chart1_before.series[1].values.clone();
    let values_chart2_0 = chart2_before.series[0].values.clone();
    assert_eq!(values_chart1_0.len(), 24, "chart1 revenue series values");
    assert_eq!(values_chart1_1.len(), 24, "chart1 expense series values");
    assert_eq!(values_chart2_0.len(), 24, "chart2 margin series values");

    rename_worksheet_model(&mut sheet, pivot_index, "Monthly Totals");
    assert_eq!(sheet.worksheets[pivot_index].name, "Monthly Totals");
    let renamed_chart1 = chart_by_part(&sheet, "xl/charts/chart1.xml")
        .definition
        .clone()
        .expect("chart1 definition after rename");
    assert_eq!(
        renamed_chart1.series[0].name_ref.as_deref(),
        Some("'Monthly Totals'!B4")
    );
    assert_eq!(
        renamed_chart1.series[1].values_ref.as_deref(),
        Some("'Monthly Totals'!$C$5:$C$28")
    );
    assert!(!renamed_chart1.is_degraded());
    assert!(!renamed_chart1
        .series
        .iter()
        .any(|series| series
            .values_ref
            .as_deref()
            .is_some_and(|reference| reference.contains("Pivot Mensal"))));

    let first = produce_xlsx(&sheet).expect("first save after rename");
    assert_eq!(first.plan, XlsxPlan::Preserve);
    let first_entries = entries(&first.bytes);
    let chart1_xml = entry_text(&first_entries, "xl/charts/chart1.xml");
    let chart2_xml = entry_text(&first_entries, "xl/charts/chart2.xml");
    assert_eq!(formula_bodies(&chart1_xml), monthly_chart1());
    assert_eq!(formula_bodies(&chart2_xml), monthly_chart2());
    assert!(!chart1_xml.contains("Pivot Mensal"), "{chart1_xml}");
    assert!(!chart2_xml.contains("Pivot Mensal"), "{chart2_xml}");
    assert!(chart1_xml.contains("<a:t>Receita vs Despesa — mensal</a:t>"));
    assert!(chart1_xml.contains("val=\"2E7D5B\"") && chart1_xml.contains("val=\"C1443C\""));
    assert_eq!(
        entry_bytes(&first_entries, "xl/charts/chart3.xml"),
        original_chart3,
        "chart3 stays untouched"
    );
    assert_eq!(
        entry_bytes(&first_entries, "xl/charts/chart4.xml"),
        original_chart4,
        "chart4 stays untouched"
    );
    assert_eq!(
        entry_bytes(&first_entries, "xl/worksheets/sheet7.xml"),
        entry_bytes(&original_entries, "xl/worksheets/sheet7.xml"),
        "unrelated worksheet stays byte-identical"
    );

    let reopened = import_spreadsheet_bytes(&first.bytes, "monthly.xlsx", "owner")
        .expect("cold reopen after first save");
    assert_eq!(reopened.source_bytes.as_deref(), Some(first.bytes.as_slice()));
    let reopened_pivot = reopened
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Monthly Totals")
        .expect("renamed tab persisted");
    assert_eq!(reopened_pivot, 2);
    let reopened_chart1 = chart_by_part(&reopened, "xl/charts/chart1.xml")
        .definition
        .clone()
        .expect("chart1 after reopen");
    let reopened_chart2 = chart_by_part(&reopened, "xl/charts/chart2.xml")
        .definition
        .clone()
        .expect("chart2 after reopen");
    assert!(!reopened_chart1.is_degraded());
    assert!(!reopened_chart2.is_degraded());
    assert_series_close(
        &reopened_chart1.series[0].values,
        &values_chart1_0,
        "reopened chart1 series0",
    );
    assert_series_close(
        &reopened_chart1.series[1].values,
        &values_chart1_1,
        "reopened chart1 series1",
    );
    assert_series_close(
        &reopened_chart2.series[0].values,
        &values_chart2_0,
        "reopened chart2 series0",
    );

    let mut reloaded = reopened;
    let second = produce_xlsx(&reloaded).expect("second save");
    assert_eq!(second.plan, XlsxPlan::Preserve);
    let second_entries = entries(&second.bytes);
    for (name, data) in &first_entries {
        assert_eq!(
            entry_bytes(&second_entries, name),
            *data,
            "part {name} changed on a no-edit second save"
        );
    }

    let reloaded_pivot = reloaded
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Monthly Totals")
        .expect("renamed tab before rename back");
    rename_worksheet_model(&mut reloaded, reloaded_pivot, "Pivot Mensal");
    let back = produce_xlsx(&reloaded).expect("save after rename back");
    let back_entries = entries(&back.bytes);
    assert_eq!(
        entry_bytes(&back_entries, "xl/charts/chart1.xml"),
        original_chart1,
        "chart1 must return byte-for-byte after rename back"
    );
    assert_eq!(
        entry_bytes(&back_entries, "xl/charts/chart2.xml"),
        original_chart2,
        "chart2 must return byte-for-byte after rename back"
    );
    assert_eq!(
        formula_bodies(&entry_text(&back_entries, "xl/charts/chart1.xml")),
        vec![
            "'Pivot Mensal'!B4",
            "'Pivot Mensal'!$A$5:$A$28",
            "'Pivot Mensal'!$B$5:$B$28",
            "'Pivot Mensal'!C4",
            "'Pivot Mensal'!$A$5:$A$28",
            "'Pivot Mensal'!$C$5:$C$28",
        ]
    );

    let mut back_reloaded = import_spreadsheet_bytes(&back.bytes, "back.xlsx", "owner")
        .expect("reopen after rename back");
    assert!(back_reloaded
        .worksheets
        .iter()
        .any(|worksheet| worksheet.name == "Pivot Mensal"));
    let back_chart1_before = chart_by_part(&back_reloaded, "xl/charts/chart1.xml")
        .definition
        .clone()
        .expect("chart1 after rename back");
    assert!(!back_chart1_before.is_degraded());
    let before_edit_0 = back_chart1_before.series[0].values.clone();
    let before_edit_1 = back_chart1_before.series[1].values.clone();
    assert_series_close(&before_edit_0, &values_chart1_0, "round-trip series0");

    let dados_index = back_reloaded
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Dados")
        .expect("Dados tab");
    let new_value = 999_999.0;
    let delta = new_value - 34_144.0;
    let cell = back_reloaded.worksheets[dados_index]
        .data
        .get_mut("1,10")
        .expect("Dados!K2 source cell");
    cell.value = Some("999999".to_string());
    cell.typed = Some(CellValue::Number(new_value));
    cell.formula = None;
    botsheet_core::recalc::recalculate_workbook(&mut back_reloaded.worksheets);
    let refreshed = botsheet_core::chart_data::refresh_chart_data(&mut back_reloaded.worksheets);
    assert!(refreshed > 0, "visibility: chart refresh must report updates");
    let chart1_after = chart_by_part(&back_reloaded, "xl/charts/chart1.xml")
        .definition
        .clone()
        .expect("chart1 after source edit");
    assert!(
        (chart1_after.series[0].values[0] - (before_edit_0[0] + delta)).abs() < 0.001,
        "intended revenue series must follow the edited source value: {} vs {}",
        chart1_after.series[0].values[0],
        before_edit_0[0] + delta
    );
    assert_series_close(
        &chart1_after.series[1].values,
        &before_edit_1,
        "expense series stays unchanged when a revenue row changes",
    );
    assert!(!chart1_after.is_degraded());
}

#[test]
fn stale_chart_reference_with_cached_points_aborts_save_after_rename() -> Result<(), &'static str> {
    let original = fs::read(fixture_path()).expect("finance fixture");
    let mut poisoned_entries = entries(&original);
    let chart1 = entry_text(&poisoned_entries, "xl/charts/chart1.xml");
    let live_ref = "<val><numRef><f>'Pivot Mensal'!$C$5:$C$28</f></numRef></val>";
    let stale_ref = "<val><numRef><f>'Gone'!$C$5:$C$28</f><numCache><formatCode>General</formatCode><ptCount val=\"2\"/><pt idx=\"0\"><v>111</v></pt><pt idx=\"1\"><v>222</v></pt></numCache></numRef></val>";
    assert!(chart1.contains(live_ref), "fixture chart1 shape changed");
    let poisoned_xml = chart1.replacen(live_ref, stale_ref, 1);
    let slot = poisoned_entries
        .iter_mut()
        .find(|(name, _)| name == "xl/charts/chart1.xml")
        .expect("chart1 part");
    slot.1 = poisoned_xml.into_bytes();
    let poisoned = write_package(&original, &poisoned_entries).expect("repack poisoned fixture");
    let cached_chart1 = entry_text(&entries(&poisoned), "xl/charts/chart1.xml");
    assert!(
        cached_chart1.contains("<pt idx=\"0\"><v>111</v></pt>"),
        "poisoned chart has plausible cached pixels"
    );

    let mut sheet = import_spreadsheet_bytes(&poisoned, "poisoned.xlsx", "owner")
        .expect("poisoned workbook still opens");
    let pivot_index = sheet
        .worksheets
        .iter()
        .position(|worksheet| worksheet.name == "Pivot Mensal")
        .expect("Pivot Mensal tab");
    rename_worksheet_model(&mut sheet, pivot_index, "Monthly Totals");
    let error = produce_xlsx(&sheet)
        .err()
        .ok_or("stale chart reference must abort the save")?;
    assert!(error.contains("xl/charts/chart1.xml"), "{error}");
    assert!(error.contains("Gone"), "{error}");
    assert!(error.contains("does not exist"), "{error}");
    assert_eq!(
        sheet.source_bytes.as_deref(),
        Some(poisoned.as_slice()),
        "the source package is left untouched when the save aborts"
    );
    Ok(())
}

