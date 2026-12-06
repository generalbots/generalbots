//! Tests for the rich-text fidelity report (#3193).

use super::*;
use crate::types::core::{CellData, Worksheet};
use crate::types::rich_text::{assign_stable_spans, RichTextRun, RichTextSpan};

fn run(text: &str, bold: bool) -> RichTextRun {
    RichTextRun {
        text: text.to_string(),
        bold: if bold { Some(true) } else { None },
        italic: None,
        underline: None,
        strike: None,
        color: None,
        font: None,
        size: None,
        span: None,
    }
}

fn worksheet_with(runs: Vec<RichTextRun>, value: &str) -> Worksheet {
    let mut worksheet = Worksheet::default();
    worksheet.name = "Report".to_string();
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some(value.to_string()),
            ..CellData::default()
        },
    );
    worksheet
        .rich_text
        .get_or_insert_with(Default::default)
        .insert("0,0".to_string(), runs);
    worksheet
}

#[test]
fn runs_with_stable_spans_are_modelled() {
    let mut runs = vec![run("Hello ", false), run("world", true)];
    assign_stable_spans(&mut runs);
    assert_eq!(
        runs[1].span,
        Some(RichTextSpan { start: 6, end: 11 }),
        "the second run starts where the first ended"
    );

    let report = RichTextReport::from_worksheets(&[worksheet_with(runs, "Hello world")])
        .expect("a rich-text report");
    assert_eq!(report.cells, 1);
    assert_eq!(report.runs, 2);
    assert!(!report.is_degraded());
    assert_eq!(report.badge(), "rich_text:modelled");
    assert_eq!(
        report.fidelity(RichTextFeature::Spans),
        Some(ContentFidelity::Modelled)
    );
    assert!(
        report.summary().contains("formatting=1"),
        "{}",
        report.summary()
    );
}

#[test]
fn a_run_outside_the_cell_text_is_reported_not_panicked() {
    // The stored span says "world" starts at 12 while the cell only has 5
    // characters: a stale run after the cell text was edited shorter.
    let runs = vec![
        run("Hello", false),
        RichTextRun {
            span: Some(RichTextSpan { start: 12, end: 17 }),
            ..run("world", false)
        },
    ];
    let report = RichTextReport::from_worksheets(&[worksheet_with(runs, "Hello")])
        .expect("a rich-text report");
    assert!(report.is_degraded());
    assert_eq!(report.badge(), "rich_text:degraded");
    assert_eq!(
        report.fidelity(RichTextFeature::Spans),
        Some(ContentFidelity::Missing)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("rich-text runs cover")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn phonetic_runs_are_named_as_passthrough() {
    let mut runs = vec![run("漢字", false)];
    assign_stable_spans(&mut runs);
    let report = RichTextReport::from_worksheets(&[worksheet_with(runs, "漢字")])
        .expect("a rich-text report")
        .with_phonetic(true);
    assert_eq!(
        report.fidelity(RichTextFeature::Phonetic),
        Some(ContentFidelity::Passthrough)
    );
    assert_eq!(report.badge(), "rich_text:partial");
    assert!(
        report.summary().contains("phonetic=1"),
        "{}",
        report.summary()
    );
}

#[test]
fn no_rich_text_means_no_report() {
    assert!(RichTextReport::from_worksheets(&[Worksheet::default()]).is_none());
}
