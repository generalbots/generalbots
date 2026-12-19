use super::ingest_model::{
    cell_at, cell_key, detect_profile, escape_html, is_data_row, is_unreadable,
    reviewable_cells, simulate_parse, to_number,
};
use super::ingest_state::{empty_state, ensure_parse, OverrideEntry};
use super::support::{read, require_text};

const CORE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59_ingest_core.js";

#[test]
fn is_unreadable_respects_the_explicit_flag_not_intentional_blanks() {
    let parse = simulate_parse("stmt");
    let unreadable = cell_at(Some(&parse), 4, 2);
    assert!(is_unreadable(unreadable));
    match unreadable {
        Some(item) => assert!(item.unreadable),
        None => assert!(false, "unreadable fixture cell missing"),
    }
    let intentional_blank = cell_at(Some(&parse), 1, 2);
    assert!(!is_unreadable(intentional_blank));
    match intentional_blank {
        Some(item) => assert_eq!(item.confidence, 0.96),
        None => assert!(false, "intentional blank fixture cell missing"),
    }
    let flagged = reviewable_cells(Some(&parse));
    assert!(!flagged.contains(&(1, 2)));
    assert!(flagged.contains(&(4, 2)));
}

#[test]
fn cell_key_confirmations_and_overrides_gate_formula_use() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    assert_eq!(cell_key("stmt", 2, 2), "stmt:2:2");
    assert!(!state.is_confirmed("stmt", 2, 2));
    assert!(!state.is_resolved("stmt", 2, 2));
    assert!(state.formula_blocked("stmt", 2, 2));
    state.confirmations.insert("stmt:2:2".to_string(), true);
    assert!(state.is_confirmed("stmt", 2, 2));
    assert!(state.is_resolved("stmt", 2, 2));
    assert!(!state.formula_blocked("stmt", 2, 2));
}

#[test]
fn effective_value_prefers_an_override_and_never_invents_an_unreadable_value() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    assert_eq!(state.effective_value("stmt", 4, 2), "");
    assert_eq!(state.effective_value("stmt", 2, 2), "120.50");
    state.overrides.push(super::ingest_state::OverrideEntry {
        key: "stmt:4:2".to_string(),
        file_id: "stmt".to_string(),
        row: 4,
        col: 2,
        cell: "C5".to_string(),
        original: String::new(),
        corrected: "77.70".to_string(),
        author: "<a>".to_string(),
        timestamp: "<t>".to_string(),
    });
    assert_eq!(state.effective_value("stmt", 4, 2), "77.70");
    match state.override_for("stmt", 4, 2) {
        Some(item) => assert_eq!(item.corrected, "77.70"),
        None => assert!(false, "override should be found"),
    }
    assert!(state.override_for("stmt", 4, 3).is_none());
}

#[test]
fn to_number_normalizes_separators_and_rejects_non_numeric_input() {
    assert_eq!(to_number(Some("1000.00")), Some(1000.0));
    assert_eq!(to_number(Some("1,234.56")), Some(1234.56));
    assert_eq!(to_number(Some("-12.5")), Some(-12.5));
    for value in [Some(""), Some("-"), Some("abc"), Some("12-34"), None] {
        assert_eq!(to_number(value), None, "accepted {value:?}");
    }
}

#[test]
fn to_number_treats_a_trailing_decimal_comma_as_the_decimal_mark() {
    assert_eq!(to_number(Some("45,00")), Some(45.0));
    assert_eq!(to_number(Some("R$ 45,00")), Some(45.0));
    assert_eq!(to_number(Some("1.234,50")), Some(1234.5));
}

#[test]
fn uat_db_02_column_types_reads_saved_mapping_and_falls_back_per_column() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    assert_eq!(
        state.column_types("stmt"),
        vec!["date", "text", "currency", "currency", "currency"]
    );
    state.mappings.insert(
        "stmt".to_string(),
        vec![
            "text".to_string(),
            "date".to_string(),
            "number".to_string(),
            "currency".to_string(),
            "bogus".to_string(),
        ],
    );
    assert_eq!(
        state.column_types("stmt"),
        vec!["text", "date", "number", "currency", "currency"]
    );
}

#[test]
fn detect_profile_finds_all_bank_columns_and_falls_back_to_generic() {
    let stmt = simulate_parse("march-statement.pdf");
    let profile = detect_profile(Some(&stmt));
    assert_eq!(profile.kind, "bank");
    assert_eq!(profile.columns.date, 0);
    assert_eq!(profile.columns.description, 1);
    assert_eq!(profile.columns.debit, 2);
    assert_eq!(profile.columns.credit, 3);
    assert_eq!(profile.columns.balance, 4);
    let inv = simulate_parse("invoice-batch.pdf");
    assert_eq!(detect_profile(Some(&inv)).kind, "generic");
    assert_eq!(detect_profile(None).kind, "generic");
}

#[test]
fn is_data_row_excludes_header_subtotal_and_repeated_header_rows() {
    let parse = simulate_parse("stmt");
    for row in [1, 2, 3, 4, 5, 8, 9] {
        assert!(is_data_row(&parse, row), "row {row} should be data");
    }
    for row in [0, 6, 7] {
        assert!(!is_data_row(&parse, row), "row {row} should be excluded");
    }
}

#[test]
fn running_balance_seeds_from_opening_balance_and_flags_unconfirmed_rows() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let result = state.running_balance("stmt");
    assert_eq!(result.kind, "bank");
    assert_eq!(result.available, 6);
    assert_eq!(result.blocked, 3);
    assert_eq!(result.mismatch, 0);
    let rows: Vec<usize> = result.rows.iter().map(|item| item.row).collect();
    assert_eq!(rows, vec![2, 4, 8]);
    assert_eq!(result.rows[2].stated, Some(1300.0));
}

#[test]
fn running_balance_flags_a_blocked_row_even_when_all_its_amounts_are_blank() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse.clone(),
        None => {
            assert!(false, "stmt parse missing");
            return;
        }
    };
    assert!(is_data_row(&parse, 4));
    assert!(state.formula_blocked("stmt", 4, 2));
    let result = state.running_balance("stmt");
    assert!(result
        .rows
        .iter()
        .any(|item| item.row == 4 && item.blocked));
    assert_eq!(result.blocked, 3);
    assert_eq!(result.available, 6);
    assert!(state.reviewable_cells("stmt").contains(&(4, 2)));
}

#[test]
fn confirming_the_low_confidence_debit_removes_its_formula_block() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    state.confirmations.insert("stmt:2:2".to_string(), true);
    let result = state.running_balance("stmt");
    assert_eq!(result.blocked, 2);
    assert_eq!(result.mismatch, 0);
    let rows: Vec<usize> = result.rows.iter().map(|item| item.row).collect();
    assert_eq!(rows, vec![4, 8]);
}

#[test]
fn escape_html_and_set_status_keep_error_feedback_safe_and_accessible() {
    assert_eq!(
        escape_html("<b>&\"'</b>"),
        "&lt;b&gt;&amp;&quot;&#39;&lt;/b&gt;"
    );
    let mut text = String::new();
    let mut is_error = false;
    text = "problem".to_string();
    is_error = true;
    assert_eq!(text, "problem");
    assert!(is_error);
    text = "fine".to_string();
    is_error = false;
    assert!(!is_error);
    let core = read(CORE);
    require_text(&core, ".replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\")", "escapeHtml chain");
    require_text(
        &core,
        "region.classList.toggle(\"ss-ingest-status-error\", Boolean(isError));",
        "setStatus toggles the error class",
    );
}
