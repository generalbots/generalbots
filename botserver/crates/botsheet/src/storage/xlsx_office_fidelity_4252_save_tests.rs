//! Runtime save, cold-reopen and revert regression for #4252.

use super::xlsx_office_fidelity_4252_support::*;
use crate::storage::xlsx_zip_preserve::read_entries;

#[test]
fn save_reconciles_stale_caches_preserves_parts_and_survives_reopen_and_revert() {
    let original = fixture_bytes();
    let original_parts = read_entries(&original).expect("original package");
    let stale = stale_control_package();

    let mut sheet = import(&stale);
    apply_k2_correction(&mut sheet, 34145.0);
    assert_no_errors(&sheet);
    let saved = save(&sheet);
    let saved_parts = read_entries(&saved).expect("saved package");

    // Every formula stays live and byte-identical; only cached values refresh.
    assert_eq!(total_formulas(&saved_parts), 1436);
    for index in 1..=7 {
        let part = format!("xl/worksheets/sheet{index}.xml");
        assert_eq!(
            formula_bodies(&saved_parts, &part),
            formula_bodies(&original_parts, &part),
            "{part} formula expressions must stay live and unchanged"
        );
    }
    let sheet2 = part_text(&saved_parts, "xl/worksheets/sheet2.xml");
    let sheet3 = part_text(&saved_parts, "xl/worksheets/sheet3.xml");
    assert!(cell_xml(&sheet2, "K2").contains("<v>34145</v>"));
    assert!(cell_xml(&sheet2, "L2").contains("<v>-3075</v>"));
    assert!(!cell_xml(&sheet2, "L2").contains("999"));
    let e5 = cell_xml(&sheet3, "E5");
    let cached_e5: f64 = e5
        .split("<v>")
        .nth(1)
        .and_then(|rest| rest.split("</v>").next())
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("Pivot Mensal!E5 cache missing: {e5}"));
    close(cached_e5, 7803.0 / 193312.0, "saved E5 cache");
    let b5 = cell_xml(&sheet3, "B5");
    assert!(b5.contains(
        "<f>SUMIFS(Dados!$K$2:$K$457,Dados!$D$2:$D$457,$A5,Dados!$H$2:$H$457,\"Receita\")</f>"
    ));
    assert!(b5.contains("<v>193312</v>"), "stale B5 cache replaced: {b5}");
    assert!(!b5.contains("193311"), "stale B5 cache must not survive");

    // Calculation settings, date system, named refs, styles, themes, drawings
    // and relationship parts are untouched.
    for (name, data) in &original_parts {
        if name.starts_with("xl/worksheets/") || name.starts_with("xl/charts/") {
            continue;
        }
        assert_eq!(
            &part_bytes(&saved_parts, name),
            data,
            "{name} must stay byte-identical"
        );
    }

    // Charts keep styling and references while stale value caches are rebuilt.
    let chart1 = part_text(&saved_parts, "xl/charts/chart1.xml");
    let chart2 = part_text(&saved_parts, "xl/charts/chart2.xml");
    assert!(chart1.contains("Receita vs Despesa — mensal"));
    assert!(chart1.contains(r#"val="2E7D5B""#) && chart1.contains(r#"val="C1443C""#));
    assert!(chart1.contains("'Pivot Mensal'!$A$5:$A$28"));
    assert!(chart1.contains("'Pivot Mensal'!$B$5:$B$28"));
    assert!(chart1.contains("'Pivot Mensal'!$C$5:$C$28"));
    assert!(chart1.contains("<numCache>"));
    assert!(chart1.contains("<v>193312</v>"), "chart1 revenue cache updated");
    assert!(chart1.contains("<v>185509</v>"), "chart1 expense cache kept");
    assert!(!chart1.contains("<v>193311</v>"), "stale chart cache rejected");
    assert!(chart2.contains("<numCache>"));
    let expected_margin = (7803.0_f64 / 193312.0_f64).to_string();
    assert!(
        chart2.contains(&format!("<v>{expected_margin}</v>")),
        "chart2 margin cache updated: {chart2}"
    );

    // Formatting, merges, panes, conditional formats and graphics survive.
    let sheet1 = part_text(&saved_parts, "xl/worksheets/sheet1.xml");
    assert!(
        sheet1.contains(r#"width="13.5""#),
        "fractional column widths stay byte-faithful"
    );
    assert_eq!(
        section(&sheet1, "<mergeCells", "</mergeCells>"),
        section(
            &part_text(&original_parts, "xl/worksheets/sheet1.xml"),
            "<mergeCells",
            "</mergeCells>"
        ),
        "all 38 merges survive"
    );
    for index in 1..=7 {
        let part = format!("xl/worksheets/sheet{index}.xml");
        assert_eq!(
            part_text(&saved_parts, &part)
                .matches("<conditionalFormatting")
                .count(),
            part_text(&original_parts, &part)
                .matches("<conditionalFormatting")
                .count(),
            "{part} conditional formatting survives"
        );
        let before = part_text(&original_parts, &part);
        let after = part_text(&saved_parts, &part);
        if before.contains("<pane ") {
            assert_eq!(
                section(&before, "<pane ", "/>"),
                section(&after, "<pane ", "/>"),
                "{part} frozen pane survives"
            );
        }
    }

    // Cold reopen sees the saved values, then reverting K2 returns to baseline.
    let mut reopened = import(&saved);
    assert_no_errors(&reopened);
    assert_eq!(total_formulas(&saved_parts), 1436);
    close(number(&reopened, "Dados", "L2"), -3075.0, "cold reopen L2");
    close(
        number(&reopened, "Dados", "M2"),
        34145.0 / 37220.0,
        "cold reopen M2",
    );
    close(
        number(&reopened, "Pivot Mensal", "B5"),
        193312.0,
        "cold reopen B5",
    );
    close(
        number(&reopened, "Pivot Mensal", "C5"),
        185509.0,
        "cold reopen C5",
    );
    close(
        number(&reopened, "Pivot Mensal", "D5"),
        7803.0,
        "cold reopen D5",
    );
    close(
        number(&reopened, "Pivot Mensal", "E5"),
        7803.0 / 193312.0,
        "cold reopen E5",
    );
    close(
        number(&reopened, "DRE Comparativo", "B6"),
        526751.0,
        "cold reopen DRE B6",
    );
    close(
        number(&reopened, "Pivot Categoria", "C5"),
        108769.0,
        "cold reopen category C5",
    );
    let reopened_charts = reopened.worksheets[sheet_index(&reopened, "Dashboard")]
        .charts
        .as_deref()
        .expect("reopened charts");
    close(
        reopened_charts[0].datasets[0].data[0],
        193312.0,
        "reopened chart1 point",
    );
    close(
        reopened_charts[1].datasets[0].data[0],
        7803.0 / 193312.0,
        "reopened chart2 point",
    );

    apply_k2_correction(&mut reopened, 34144.0);
    assert_no_errors(&reopened);
    close(number(&reopened, "Dados", "L2"), -3076.0, "revert L2");
    close(
        number(&reopened, "Dados", "M2"),
        34144.0 / 37220.0,
        "revert M2",
    );
    close(
        number(&reopened, "Pivot Mensal", "B5"),
        193311.0,
        "revert B5",
    );
    close(
        number(&reopened, "Pivot Mensal", "C5"),
        185509.0,
        "revert C5",
    );
    close(
        number(&reopened, "Pivot Mensal", "D5"),
        7802.0,
        "revert D5",
    );
    close(
        number(&reopened, "Pivot Mensal", "E5"),
        7802.0 / 193311.0,
        "revert E5",
    );
    let reverted = save(&reopened);
    let reverted_parts = read_entries(&reverted).expect("reverted package");
    assert_eq!(total_formulas(&reverted_parts), 1436);
    let reverted_sheet3 = part_text(&reverted_parts, "xl/worksheets/sheet3.xml");
    assert!(cell_xml(&reverted_sheet3, "B5").contains("<v>193311</v>"));
    let reverted_chart1 = part_text(&reverted_parts, "xl/charts/chart1.xml");
    assert!(reverted_chart1.contains("<v>193311</v>"));
    assert!(!reverted_chart1.contains("<v>193312</v>"));
    // Second save on the cold-reopened baseline package is stable.
    let baseline_reopen = import(&reverted);
    assert_no_errors(&baseline_reopen);
    close(
        number(&baseline_reopen, "Pivot Mensal", "B5"),
        193311.0,
        "baseline reopen B5",
    );
    let second = save(&baseline_reopen);
    let second_parts = read_entries(&second).expect("second package");
    assert_eq!(total_formulas(&second_parts), 1436);
    assert_eq!(
        part_text(&second_parts, "xl/workbook.xml"),
        part_text(&reverted_parts, "xl/workbook.xml")
    );
    let second_reopen = import(&second);
    assert_no_errors(&second_reopen);
    close(
        number(&second_reopen, "Dados", "L2"),
        -3076.0,
        "second save L2",
    );
    close(
        number(&second_reopen, "Pivot Mensal", "B5"),
        193311.0,
        "second save B5",
    );
}
