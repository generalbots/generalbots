//! Tests for [`super::parse_upload`] and [`super::enforce`].

use super::*;

fn term(source: &str, target: &str) -> GlossaryTerm {
    GlossaryTerm {
        source: source.to_string(),
        target: target.to_string(),
        note: String::new(),
        case_sensitive: false,
    }
}

#[test]
fn csv_upload_parses_and_drops_its_header() {
    let parsed = parse_upload("source,target\ninvoice,fatura\nledger,razão", Format::Auto);
    assert_eq!(parsed.terms.len(), 2);
    assert_eq!(parsed.skipped, 0);
    assert_eq!(parsed.terms[0].source, "invoice");
    assert_eq!(parsed.terms[0].target, "fatura");
}

#[test]
fn tsv_and_lines_uploads_parse() {
    let tsv = parse_upload("invoice\tfatura\nledger\trazão", Format::Auto);
    assert_eq!(tsv.terms.len(), 2);
    let lines = parse_upload("invoice = fatura\nledger -> razão", Format::Lines);
    assert_eq!(lines.terms.len(), 2);
    assert_eq!(lines.skipped, 0);
}

#[test]
fn json_uploads_parse_objects_pairs_and_maps() {
    let objects = parse_upload(r#"[{"source":"invoice","target":"fatura"}]"#, Format::Json);
    assert_eq!(objects.terms.len(), 1);
    let pairs = parse_upload(r#"[["invoice","fatura"]]"#, Format::Json);
    assert_eq!(pairs.terms.len(), 1);
    let map = parse_upload(r#"{"invoice":"fatura"}"#, Format::Json);
    assert_eq!(map.terms.len(), 1);
    let broken = parse_upload("not json at all", Format::Json);
    assert!(broken.terms.is_empty());
    assert_eq!(broken.skipped, 1);
}

#[test]
fn malformed_rows_are_skipped_not_fatal() {
    let parsed = parse_upload("invoice\n, fatura\nledger,razão\n# a comment", Format::Csv);
    assert_eq!(parsed.terms.len(), 1);
    assert_eq!(parsed.skipped, 2);
}

#[test]
fn quoted_csv_fields_keep_their_commas() {
    let parsed = parse_upload(r#""field, one","valor, um""#, Format::Csv);
    assert_eq!(parsed.terms.len(), 1);
    assert_eq!(parsed.terms[0].source, "field, one");
}

#[test]
fn enforcement_writes_the_term_verbatim_everywhere() {
    let terms = vec![term("invoice", "Fatura")];
    let (text, report) = enforce("The invoice is late.", "A fatura está atrasada.", &terms);
    assert_eq!(text, "A Fatura está atrasada.");
    assert_eq!(report.applied, vec!["invoice".to_string()]);
    assert!(report.misses.is_empty());
}

#[test]
fn enforcement_repeats_the_term_on_every_occurrence() {
    let terms = vec![term("ledger", "Livro Razão")];
    let (text, report) = enforce(
        "ledger and ledger",
        "o livro razão and the livro razão",
        &terms,
    );
    assert_eq!(text, "o Livro Razão and the Livro Razão");
    assert_eq!(report.applied.len(), 1);
}

#[test]
fn a_term_already_verbatim_is_reported_as_applied() {
    let terms = vec![term("invoice", "Fatura")];
    let (text, report) = enforce("The invoice is late.", "A Fatura está atrasada.", &terms);
    assert_eq!(text, "A Fatura está atrasada.");
    assert_eq!(report.applied, vec!["invoice".to_string()]);
    assert!(report.misses.is_empty());
}

#[test]
fn a_term_the_model_skipped_is_reported_as_a_miss() {
    let terms = vec![term("invoice", "Fatura")];
    let (text, report) = enforce("The invoice is late.", "A conta está atrasada.", &terms);
    assert_eq!(text, "A conta está atrasada.");
    assert!(report.applied.is_empty());
    assert_eq!(report.misses, vec!["invoice".to_string()]);
}

#[test]
fn a_term_absent_from_the_source_is_not_applied() {
    let terms = vec![term("invoice", "Fatura")];
    let (text, report) = enforce("The bill is late.", "A conta está atrasada.", &terms);
    assert_eq!(text, "A conta está atrasada.");
    assert!(report.applied.is_empty());
    assert!(report.misses.is_empty());
}

#[test]
fn case_sensitive_terms_need_their_exact_casing() {
    let mut sensitive = term("Invoice", "Fatura");
    sensitive.case_sensitive = true;
    let (_, report) = enforce("the invoice is late", "a fatura", &[sensitive.clone()]);
    assert!(report.applied.is_empty());
    assert!(report.misses.is_empty());
    let (_, matched) = enforce("The Invoice is late", "a fatura", &[sensitive]);
    assert_eq!(matched.applied, vec!["Invoice".to_string()]);
}

#[test]
fn empty_terms_never_crash_the_pass() {
    let (text, report) = enforce("source", "target", &[]);
    assert_eq!(text, "target");
    assert!(report.applied.is_empty());
    assert!(report.misses.is_empty());
}

#[test]
fn a_skipped_term_is_a_difference_with_its_required_target() {
    let terms = vec![term("invoice", "Fatura")];
    let found = differences("The invoice is late.", "A conta está atrasada.", &terms);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source, "invoice");
    assert_eq!(found[0].target, "Fatura");
}

#[test]
fn a_verbatim_term_has_no_difference() {
    let terms = vec![term("invoice", "Fatura")];
    assert!(differences("The invoice is late.", "A Fatura está atrasada.", &terms).is_empty());
}

#[test]
fn a_wrong_casing_is_still_a_difference() {
    let terms = vec![term("invoice", "Fatura")];
    let found = differences("The invoice is late.", "A fatura está atrasada.", &terms);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].target, "Fatura");
}

#[test]
fn a_term_absent_from_the_source_is_not_a_difference() {
    let terms = vec![term("invoice", "Fatura")];
    assert!(differences("The bill is late.", "A conta está atrasada.", &terms).is_empty());
}

#[test]
fn a_segment_without_a_target_reports_no_difference_yet() {
    let terms = vec![term("invoice", "Fatura")];
    assert!(differences("The invoice is late.", "", &terms).is_empty());
}

#[test]
fn differences_repeat_each_term_once() {
    let terms = vec![term("invoice", "Fatura"), term("invoice", "Fatura")];
    assert_eq!(differences("The invoice.", "A conta.", &terms).len(), 1);
}
