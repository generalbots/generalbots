//! Column-mapping tests (#3144): the typed 422 surface, per-value conversion,
//! choice validation and the fingerprint that makes an import idempotent.

use super::columns::*;
use super::types::{ColumnInfo, ColumnKind, ColumnMapping, MappingReason};
use serde_json::{json, Value};

fn column(name: &str, kind: ColumnKind) -> ColumnInfo {
    ColumnInfo {
        internal_name: name.to_string(),
        display_name: name.to_string(),
        kind,
        required: false,
        read_only: false,
        hidden: false,
        choices: Vec::new(),
    }
}

fn mapping(source: &str, target: &str) -> ColumnMapping {
    ColumnMapping {
        source: source.to_string(),
        target: target.to_string(),
        key: false,
    }
}

#[test]
fn mapping_rejects_unknown_read_only_and_missing_required() {
    let mut required = column("Title", ColumnKind::Text);
    required.required = true;
    let mut calculated = column("Total", ColumnKind::Calculated);
    calculated.read_only = true;
    let columns = vec![required, calculated, column("Amount", ColumnKind::Number)];

    let errors = validate_mapping(
        &columns,
        &[mapping("title", "Nope"), mapping("total", "Total")],
    )
    .expect_err("invalid mapping");
    let reasons: Vec<MappingReason> = errors.iter().map(|error| error.reason).collect();
    assert!(reasons.contains(&MappingReason::UnknownColumn));
    assert!(reasons.contains(&MappingReason::ReadOnlyColumn));
    assert!(
        reasons.contains(&MappingReason::RequiredMissing),
        "a required column that is not mapped must be reported: {reasons:?}"
    );
    assert_eq!(
        errors
            .iter()
            .find(|error| error.reason == MappingReason::UnknownColumn)
            .map(|error| error.field.as_str()),
        Some("Nope")
    );
}

#[test]
fn mapping_rewrites_the_target_to_the_canonical_internal_name() {
    let columns = vec![
        column("Title", ColumnKind::Text),
        column("Amount", ColumnKind::Number),
    ];
    let resolved = validate_mapping(&columns, &[mapping("Name", "title")]).expect("valid");
    assert_eq!(resolved[0].target, "Title");
}

#[test]
fn duplicate_source_and_duplicate_target_are_both_refused() {
    let columns = vec![
        column("Title", ColumnKind::Text),
        column("Amount", ColumnKind::Number),
    ];
    let errors = validate_mapping(&columns, &[mapping("A", "Title"), mapping("A", "Amount")])
        .expect_err("duplicate source");
    assert_eq!(errors[0].reason, MappingReason::DuplicateSource);

    let errors = validate_mapping(&columns, &[mapping("A", "Title"), mapping("B", "title")])
        .expect_err("duplicate target");
    assert_eq!(errors[0].reason, MappingReason::DuplicateTarget);
}

#[test]
fn values_convert_to_the_type_graph_expects() {
    let text = column("Title", ColumnKind::Text);
    assert_eq!(
        convert_value(&text, " Asset ").expect("text"),
        Some(Value::String("Asset".to_string()))
    );
    let number = column("Amount", ColumnKind::Number);
    assert_eq!(
        convert_value(&number, "1,234.5").expect("number"),
        Some(json!(1234.5))
    );
    assert_eq!(convert_value(&number, "1,5").ok().flatten(), None);
    let date = column("Due", ColumnKind::Date);
    assert_eq!(
        convert_value(&date, "2026-03-04").expect("date"),
        Some(Value::String("2026-03-04T00:00:00+00:00".to_string()))
    );
    let boolean = column("Done", ColumnKind::Boolean);
    assert_eq!(
        convert_value(&boolean, "yes").expect("bool"),
        Some(Value::Bool(true))
    );
    assert_eq!(convert_value(&boolean, "maybe").ok().flatten(), None);
}

#[test]
fn choice_values_must_name_a_configured_choice() {
    let mut status = column("Status", ColumnKind::Choice);
    status.choices = vec!["Open".to_string(), "Closed".to_string()];
    assert_eq!(
        convert_value(&status, "closed").expect("choice"),
        Some(Value::String("Closed".to_string()))
    );
    let error = convert_value(&status, "Pending").expect_err("invalid choice");
    assert_eq!(error.reason, MappingReason::InvalidChoice);
    assert_eq!(error.reason.code(), "invalid_choice");
    assert_eq!(error.field, "Status");
}

#[test]
fn empty_required_value_is_reported_not_written() {
    let mut title = column("Title", ColumnKind::Text);
    title.required = true;
    let error = convert_value(&title, "   ").expect_err("required");
    assert_eq!(error.reason, MappingReason::RequiredValue);

    let optional = column("Notes", ColumnKind::Text);
    assert_eq!(convert_value(&optional, "").expect("optional"), None);
}

#[test]
fn build_fields_collects_every_problem_of_a_row() {
    let mut status = column("Status", ColumnKind::Choice);
    status.choices = vec!["Open".to_string()];
    let columns = vec![
        column("Title", ColumnKind::Text),
        column("Amount", ColumnKind::Number),
        status,
    ];
    let mappings = vec![
        mapping("title", "Title"),
        mapping("amount", "Amount"),
        mapping("status", "Status"),
    ];
    let headers = vec![
        "title".to_string(),
        "amount".to_string(),
        "status".to_string(),
    ];
    let errors = build_fields(
        &columns,
        &mappings,
        &headers,
        &[
            "Asset".to_string(),
            "abc".to_string(),
            "Pending".to_string(),
        ],
    )
    .expect_err("two bad cells");
    assert_eq!(errors.len(), 2, "{errors:?}");

    let fields = build_fields(
        &columns,
        &mappings,
        &headers,
        &["Asset".to_string(), "12.5".to_string(), "open".to_string()],
    )
    .expect("valid row");
    assert_eq!(
        fields.get("Title"),
        Some(&Value::String("Asset".to_string()))
    );
    assert_eq!(
        fields.get("Status"),
        Some(&Value::String("Open".to_string()))
    );
}

#[test]
fn fingerprint_uses_the_key_columns_when_one_is_marked() {
    let headers = vec!["id".to_string(), "note".to_string()];
    let mut keyed = mapping("id", "Title");
    keyed.key = true;
    let mappings = vec![keyed, mapping("note", "Notes")];

    let a = row_fingerprint(&mappings, &headers, &["A".to_string(), "one".to_string()]);
    let b = row_fingerprint(&mappings, &headers, &["A".to_string(), "two".to_string()]);
    let c = row_fingerprint(&mappings, &headers, &["B".to_string(), "one".to_string()]);
    assert_eq!(a, b, "a non-key edit must still identify the same row");
    assert_ne!(a, c);
    assert!(a.starts_with("sha256:"));
}

#[test]
fn fingerprint_without_a_key_hashes_every_mapped_value() {
    let headers = vec!["id".to_string(), "note".to_string()];
    let mappings = vec![mapping("id", "Title"), mapping("note", "Notes")];
    let a = row_fingerprint(&mappings, &headers, &["A".to_string(), "one".to_string()]);
    let b = row_fingerprint(&mappings, &headers, &["A".to_string(), "two".to_string()]);
    assert_ne!(a, b);
}

#[test]
fn auto_mapping_matches_headers_by_internal_or_display_name() {
    let mut status = column("Status", ColumnKind::Choice);
    status.display_name = "Project status".to_string();
    status.choices = vec!["Open".to_string()];
    let columns = vec![column("Title", ColumnKind::Text), status];
    let headers = vec![
        "Title".to_string(),
        "project status".to_string(),
        "Unrelated".to_string(),
    ];
    let mappings = auto_mapping(&headers, &columns);
    assert_eq!(mappings.len(), 2);
    assert_eq!(mappings[0].target, "Title");
    assert_eq!(mappings[1].target, "Status");
}

#[test]
fn selection_for_a_read_ignores_write_only_rules() {
    let mut required = column("Title", ColumnKind::Text);
    required.required = true;
    let mut calculated = column("Total", ColumnKind::Calculated);
    calculated.read_only = true;
    let columns = vec![required, calculated];
    // A read may select a calculated column; it is data.
    let selected = validate_selection(&columns, &[mapping("total", "Total")]).expect("selection");
    assert_eq!(selected[0].target, "Total");
    // A read may omit a required column.
    assert!(validate_selection(&columns, &[mapping("id", "Title")]).is_ok());
}

#[test]
fn errors_json_never_contains_a_value() {
    let error = super::types::MappingError::new("Status", MappingReason::InvalidChoice);
    let body = errors_json(&[error]);
    assert_eq!(
        body,
        json!([{ "field": "Status", "code": "invalid_choice" }])
    );
}
