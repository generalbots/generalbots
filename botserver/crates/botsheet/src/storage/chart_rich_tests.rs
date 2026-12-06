//! Chart and rich-text model round-trip tests (#3193).
//!
//! The fixtures are built with rust_xlsxwriter so the package carries the same
//! parts a spreadsheet tool writes: a chart part plus its drawing anchor and a
//! run-formatted shared string.

use botsheet_core::types::{ChartFeature, ContentFidelity, Worksheet};
use std::io::{Cursor, Read};

/// A workbook with a bar chart (categories B1:E1, values B2:E2, title) and a
/// run-formatted cell at A1: bold "Receita" followed by plain " total".
fn chart_and_rich_text_package() -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Planilha1").expect("set sheet name");

    let bold = rust_xlsxwriter::Format::new().set_bold();
    let plain = rust_xlsxwriter::Format::new();
    worksheet
        .write_rich_string(0, 0, &[(&bold, "Receita"), (&plain, " total")])
        .expect("rich string");

    for (column, label) in ["Jan", "Fev", "Mar", "Abr"].iter().enumerate() {
        worksheet
            .write(0, column as u16 + 1, *label)
            .expect("write category");
    }
    worksheet.write(1, 0, "Vendas").expect("write series name");
    for (column, value) in [110.0, 150.0, 130.0, 170.0].iter().enumerate() {
        worksheet
            .write(1, column as u16 + 1, *value)
            .expect("write value");
    }

    let mut chart = rust_xlsxwriter::Chart::new(rust_xlsxwriter::ChartType::Bar);
    chart.title().set_name("Vendas por Mês");
    chart
        .add_series()
        .set_name("Vendas")
        .set_categories("=Planilha1!$B$1:$E$1")
        .set_values("=Planilha1!$B$2:$E$2");
    worksheet.insert_chart(6, 1, &chart).expect("insert chart");

    workbook.save_to_buffer().expect("save workbook")
}

fn import(
    bytes: &[u8],
) -> (
    crate::types::Spreadsheet,
    botsheet_core::types::ImportReport,
) {
    let (sheet, report) =
        crate::storage::import_spreadsheet_bytes_with_report(bytes, "fixture.xlsx", "owner")
            .expect("import");
    (sheet, report.expect("fidelity report"))
}

#[test]
fn chart_fixture_round_trips_into_the_model() {
    let bytes = chart_and_rich_text_package();
    let (sheet, _) = import(&bytes);
    let charts = sheet.worksheets[0]
        .charts
        .as_ref()
        .expect("charts modelled");
    let definition = charts[0].definition.as_ref().expect("chart definition");

    assert_eq!(definition.title, "Vendas por Mês");
    assert_eq!(definition.chart_type, "bar");
    assert_eq!(definition.raw_type, "barChart");
    assert!(
        definition.part.starts_with("xl/charts/"),
        "the part location is modelled: {}",
        definition.part
    );
    assert_eq!(
        definition.anchor.map(|anchor| anchor.from_row),
        Some(6),
        "the drawing anchor is modelled"
    );
    assert_eq!(definition.series.len(), 1);
    let series = &definition.series[0];
    assert_eq!(series.values, vec![110.0, 150.0, 130.0, 170.0]);
    assert_eq!(series.categories, vec!["Jan", "Fev", "Mar", "Abr"]);
    assert!(
        series
            .values_ref
            .as_deref()
            .is_some_and(|reference| reference.contains("$B$2:$E$2")),
        "the reference is kept beside the resolved values: {:?}",
        series.values_ref
    );
    assert_eq!(series.name.as_deref(), Some("Vendas"));
    assert!(!series.is_dangling());

    // The UI projection is derived from the definition, not re-parsed.
    assert_eq!(charts[0].labels, vec!["Jan", "Fev", "Mar", "Abr"]);
    assert_eq!(charts[0].datasets[0].data, vec![110.0, 150.0, 130.0, 170.0]);
}

#[test]
fn rich_text_runs_keep_formatting_and_offsets() {
    let bytes = chart_and_rich_text_package();
    let (sheet, report) = import(&bytes);
    let runs = sheet.worksheets[0]
        .rich_text
        .as_ref()
        .and_then(|rich| rich.get("0,0"))
        .expect("rich-text runs modelled");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "Receita");
    assert_eq!(runs[0].bold, Some(true));
    assert_eq!(runs[1].bold, None);
    assert_eq!(
        runs[0].span.map(|span| (span.start, span.end)),
        Some((0, 7))
    );
    assert_eq!(
        runs[1].span.map(|span| (span.start, span.end)),
        Some((7, 13)),
        "spans are contiguous and in UTF-16 units"
    );

    let report = report.rich_text.expect("rich-text fidelity report");
    assert_eq!(report.cells, 1);
    assert_eq!(
        report.fidelity(botsheet_core::types::RichTextFeature::Spans),
        Some(ContentFidelity::Modelled)
    );
    assert!(!report.is_degraded());
}

#[test]
fn report_names_modelled_and_passthrough_features() {
    let bytes = chart_and_rich_text_package();
    let (_, report) = import(&bytes);
    let charts = report.charts.as_ref().expect("chart fidelity report");
    assert_eq!(charts.charts, 1);
    assert_eq!(
        charts.fidelity(ChartFeature::Title),
        Some(ContentFidelity::Modelled)
    );
    assert_eq!(
        charts.fidelity(ChartFeature::Series),
        Some(ContentFidelity::Modelled)
    );
    let summary = report.summary();
    assert!(summary.contains("charts=1"), "{summary}");
    assert!(summary.contains("title=1"), "{summary}");
    assert!(
        summary.contains("passthrough=["),
        "the report names passthrough features: {summary}"
    );
}

#[test]
fn unmodified_save_keeps_raw_chart_and_rich_text_parts_identical() {
    let bytes = chart_and_rich_text_package();
    let (sheet, _) = import(&bytes);
    let merged = crate::storage::xlsx_passthrough::merge_into_original(&bytes, &sheet)
        .expect("merge an unmodified save");
    let before_entries = zip_entries(&bytes);
    let after_entries = zip_entries(&merged);

    for (name, before) in before_entries {
        let is_raw = name.starts_with("xl/charts/")
            || name.starts_with("xl/drawings/")
            || name == "xl/sharedStrings.xml";
        if !is_raw {
            continue;
        }
        let after = after_entries
            .iter()
            .find(|(entry, _)| entry == &name)
            .map(|(_, data)| data);
        assert_eq!(
            after.map(Vec::as_slice),
            Some(before.as_slice()),
            "raw part {name} must stay byte-identical"
        );
    }
}

#[test]
fn a_chart_pointing_at_deleted_data_is_reported_not_panicked() {
    let bytes = chart_and_rich_text_package();
    // The workbook still has the sheet, but its cells are gone — the same state
    // a user leaves after deleting the charted range.
    let mut worksheet = Worksheet::default();
    worksheet.name = "Planilha1".to_string();
    let worksheets = vec![worksheet];

    let charts = crate::storage::chart_read::extract_charts(&bytes, &worksheets)
        .expect("extraction must not fail on a dangling reference");
    let definition = charts[0][0].definition.as_ref().expect("definition");
    assert!(
        definition.is_degraded(),
        "the unresolved series is flagged: {:?}",
        definition.series
    );

    let mut model = Worksheet::default();
    model.name = "Planilha1".to_string();
    model.charts = Some(charts[0].clone());
    let report = botsheet_core::types::ChartReport::from_worksheets(&[model])
        .expect("chart fidelity report");
    assert!(report.is_degraded());
    assert_eq!(report.badge(), "charts:degraded");
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("chart1.xml")),
        "{:?}",
        report.warnings
    );
}

fn zip_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let Ok(mut file) = archive.by_index(index) else {
            continue;
        };
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut data = Vec::new();
        if file.read_to_end(&mut data).is_err() {
            continue;
        }
        entries.push((name, data));
    }
    entries
}
