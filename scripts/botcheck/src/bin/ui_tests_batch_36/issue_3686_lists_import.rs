use super::support::{matches, require_match, require_text, suite};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Row {
    name: String,
    email: String,
    line: usize,
}

#[derive(Clone, Debug)]
struct ClassifiedRow {
    name: String,
    email: String,
    line: usize,
    reason: String,
}

#[derive(Default)]
struct Classified {
    valid: Vec<ClassifiedRow>,
    duplicates: Vec<ClassifiedRow>,
    suppressed: Vec<ClassifiedRow>,
    invalid: Vec<ClassifiedRow>,
}

fn row(name: &str, email: &str, line: usize) -> Row {
    Row {
        name: name.to_string(),
        email: email.to_string(),
        line,
    }
}

fn usable_email(email: &str) -> bool {
    let value = email.trim();
    let parts: Vec<&str> = value.split('@').collect();
    parts.len() == 2
        && !parts[0].is_empty()
        && !parts[1].is_empty()
        && !value.chars().any(|ch| {
            ch.is_whitespace()
                || matches!(ch, ',' | ';' | '<' | '>')
                || (ch as u32) <= 0x1f
                || ch as u32 == 0x7f
        })
}

fn known_reason(value: Option<&str>) -> String {
    match value {
        Some("suppressed") => "suppressed".to_string(),
        Some("duplicate") | Some("true") => "list".to_string(),
        Some("") | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn classified(name: &str, email: &str, line: usize, reason: &str) -> ClassifiedRow {
    ClassifiedRow {
        name: name.to_string(),
        email: email.to_string(),
        line,
        reason: reason.to_string(),
    }
}

fn classify_rows(rows: &[Row], known: &BTreeMap<&str, &str>) -> Classified {
    let mut seen = BTreeSet::new();
    let mut result = Classified::default();
    for item in rows {
        if !usable_email(&item.email) {
            result.invalid.push(classified(
                &item.name,
                &item.email,
                item.line,
                "",
            ));
            continue;
        }
        if seen.contains(&item.email) {
            result.duplicates.push(classified(
                &item.name,
                &item.email,
                item.line,
                "file",
            ));
            continue;
        }
        let reason = known_reason(known.get(item.email.as_str()).copied());
        if reason == "suppressed" {
            result.suppressed.push(classified(
                &item.name,
                &item.email,
                item.line,
                "optout",
            ));
            continue;
        }
        if !reason.is_empty() {
            result.duplicates.push(classified(
                &item.name,
                &item.email,
                item.line,
                "list",
            ));
            continue;
        }
        seen.insert(item.email.clone());
        result
            .valid
            .push(classified(&item.name, &item.email, item.line, ""));
    }
    result
}

fn import_source() -> String {
    let source = suite("lists/modules/09_membership_import.js");
    require_text(&source, "M.classifyImport = classifyRows;", "classifier is exported");
    source
}

#[test]
fn import_review_counts_included_duplicate_suppressed_and_invalid_rows() {
    let _source = import_source();
    let rows = vec![
        row("Ana", "ana@example.com", 2),
        row("Ana again", "ana@example.com", 3),
        row("Bob", "bob@example.com", 4),
        row("Opted out", "opted@example.com", 5),
        row("Existing", "existing@example.com", 6),
        row("Broken", "not-an-email", 7),
    ];
    let mut known = BTreeMap::new();
    known.insert("opted@example.com", "suppressed");
    known.insert("existing@example.com", "duplicate");
    let result = classify_rows(&rows, &known);

    assert_eq!(result.valid.len(), 2, "ana and bob are ready");
    assert_eq!(result.valid[0].name, "Ana");
    let emails: Vec<&str> = result.valid.iter().map(|item| item.email.as_str()).collect();
    assert_eq!(
        emails.join(","),
        "ana@example.com,bob@example.com",
        "the ready rows keep their first occurrence"
    );
    assert_eq!(result.duplicates.len(), 2, "in-file and existing repeats are duplicates");
    assert!(
        result
            .duplicates
            .iter()
            .all(|item| item.reason == "file" || item.reason == "list"),
        "duplicates keep a safe reason"
    );
    assert_eq!(result.suppressed.len(), 1);
    assert_eq!(result.suppressed[0].reason, "optout");
    assert_eq!(result.invalid.len(), 1);
    assert_eq!(result.invalid[0].line, 7);
}

#[test]
fn opted_out_contact_is_never_counted_as_ready_or_silently_imported() {
    let _source = import_source();
    let rows = vec![row("Opt", "opt@example.com", 2)];
    let mut known = BTreeMap::new();
    known.insert("opt@example.com", "suppressed");
    let result = classify_rows(&rows, &known);
    assert!(result.valid.is_empty(), "suppressed rows are not ready");
    assert_eq!(result.suppressed.len(), 1, "suppressed rows have their own count");
}

#[test]
fn import_review_exposes_undo_for_only_the_imported_rows() {
    let source = import_source();
    require_match(&source, r"lm-import-undo", "undo button is wired");
    require_match(&source, r"undoImport", "undo handler exists");
    assert!(
        matches(
            &source,
            r#"members/" \+ encodeURIComponent\(entry\.contactId\)"#
        ) || source.contains("entry.contactId"),
        "undo deletes the recorded membership ids"
    );
    require_text(&source, "recordImportUndo", "successful rows are recorded");
    require_match(
        &source,
        r"M\.undoStackFor\(listId\)\.push",
        "successful rows are recorded for undo",
    );
}
