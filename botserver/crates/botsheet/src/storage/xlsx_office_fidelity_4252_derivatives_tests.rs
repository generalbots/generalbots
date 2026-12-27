//! Manual-calculation, zero-denominator and unknown-result derivatives for #4252.

use super::xlsx_office_fidelity_4252_support::*;
use crate::storage::xlsx_zip_preserve::{read_entries, write_package};

#[test]
fn manual_calculation_and_zero_denominator_derivatives_reconcile() {
    let original = fixture_bytes();
    let mut manual_parts = read_entries(&original).expect("manual package");
    replace_part(
        &mut manual_parts,
        "xl/workbook.xml",
        r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#,
        r#"<calcPr calcId="124519" calcMode="manual"/>"#,
    );
    let manual = write_package(&original, &manual_parts).expect("manual variant");
    let manual_workbook = part_text(&manual_parts, "xl/workbook.xml");
    let mut manual_sheet = import(&manual);
    apply_k2_correction(&mut manual_sheet, 34145.0);
    assert_no_errors(&manual_sheet);
    let manual_saved = save(&manual_sheet);
    let manual_parts = read_entries(&manual_saved).expect("manual saved package");
    assert_eq!(
        part_text(&manual_parts, "xl/workbook.xml"),
        manual_workbook,
        "manual calculation mode stays intact"
    );
    assert_eq!(total_formulas(&manual_parts), 1436);
    let manual_sheet2 = part_text(&manual_parts, "xl/worksheets/sheet2.xml");
    let manual_sheet3 = part_text(&manual_parts, "xl/worksheets/sheet3.xml");
    assert!(cell_xml(&manual_sheet2, "K2").contains("<v>34145</v>"));
    assert!(cell_xml(&manual_sheet2, "L2").contains("<v>-3075</v>"));
    let manual_b5 = cell_xml(&manual_sheet3, "B5");
    assert!(manual_b5.contains("<v>193312</v>"), "manual B5 refreshed: {manual_b5}");
    assert!(!manual_b5.contains("193311"), "manual stale cache must not survive");
    let manual_chart1 = part_text(&manual_parts, "xl/charts/chart1.xml");
    assert!(manual_chart1.contains("<v>193312</v>"));
    assert!(!manual_chart1.contains("<v>193311</v>"));
    let manual_chart2 = part_text(&manual_parts, "xl/charts/chart2.xml");
    let manual_margin = (7803.0_f64 / 193312.0_f64).to_string();
    assert!(
        manual_chart2.contains(&format!("<v>{manual_margin}</v>")),
        "manual chart2 cache refreshed: {manual_chart2}"
    );
    let manual_reopen = import(&manual_saved);
    assert_no_errors(&manual_reopen);
    close(number(&manual_reopen, "Dados", "L2"), -3075.0, "manual reopen L2");
    close(number(&manual_reopen, "Pivot Mensal", "B5"), 193312.0, "manual reopen B5");

    let mut zero_parts = read_entries(&original).expect("zero denominator package");
    replace_part(
        &mut zero_parts,
        "xl/worksheets/sheet2.xml",
        r#"<c r="J2" s="20" t="n"><v>37220</v></c>"#,
        r#"<c r="J2" s="20" t="n"><v>0</v></c>"#,
    );
    let zero = write_package(&original, &zero_parts).expect("zero denominator variant");
    let mut zero_sheet = import(&zero);
    assert_no_errors(&zero_sheet);
    close(number(&zero_sheet, "Dados", "M2"), 0.0, "zero denominator M2");
    close(
        number(&zero_sheet, "Pivot Mensal", "F5"),
        162722.0,
        "zero budget row drops from Jan/23 forecast",
    );
    close(
        number(&zero_sheet, "Pivot Mensal", "H5"),
        193311.0 / 162722.0,
        "forecast attainment updates without error",
    );
    apply_k2_correction(&mut zero_sheet, 34145.0);
    assert_no_errors(&zero_sheet);
    close(
        number(&zero_sheet, "Dados", "M2"),
        0.0,
        "IFERROR fallback stays zero",
    );
    close(
        number(&zero_sheet, "Pivot Mensal", "H5"),
        193312.0 / 162722.0,
        "attainment uses corrected revenue",
    );
    let zero_saved = save(&zero_sheet);
    let zero_saved_parts = read_entries(&zero_saved).expect("zero saved package");
    let m2 = cell_xml(
        &part_text(&zero_saved_parts, "xl/worksheets/sheet2.xml"),
        "M2",
    );
    assert!(m2.contains("<f>IFERROR(K2/J2,0)</f>"), "{m2}");
    assert!(
        m2.contains("<v>0</v>"),
        "IFERROR fallback cached as zero: {m2}"
    );
    assert!(!m2.contains("#DIV/0!"), "{m2}");
    let zero_reopen = import(&zero_saved);
    assert_no_errors(&zero_reopen);
    close(number(&zero_reopen, "Dados", "M2"), 0.0, "zero reopen M2");
}

#[test]
fn unknown_formula_result_invalidates_stale_cache_instead_of_zero() {
    let original = fixture_bytes();
    let mut parts = read_entries(&original).expect("package");
    replace_part(
        &mut parts,
        "xl/worksheets/sheet3.xml",
        r##"<c r="B5" s="24"><f>SUMIFS(Dados!$K$2:$K$457,Dados!$D$2:$D$457,$A5,Dados!$H$2:$H$457,"Receita")</f><v></v></c>"##,
        r##"<c r="B5" s="24"><f>SUMIFS(Dados!$K$2:$K$457,Dados!$D$2:$D$457,$A5,Dados!$H$2:$H$457,"Receita")</f><v>193311</v></c>"##,
    );
    let stale = write_package(&original, &parts).expect("stale package");
    let mut sheet = import(&stale);
    let index = sheet_index(&sheet, "Pivot Mensal");
    let b5 = sheet.worksheets[index]
        .data
        .get_mut("4,1")
        .expect("Pivot Mensal!B5");
    assert!(b5.formula.is_some());
    b5.value = None;
    b5.typed = None;

    let saved = save(&sheet);
    let saved_parts = read_entries(&saved).expect("saved package");
    let b5_xml = cell_xml(
        &part_text(&saved_parts, "xl/worksheets/sheet3.xml"),
        "B5",
    );
    assert!(b5_xml.contains("<f>SUMIFS("), "formula stays live: {b5_xml}");
    assert!(
        !b5_xml.contains("<v>"),
        "an unknown result must remove the stale cache, not write zero: {b5_xml}"
    );
}
