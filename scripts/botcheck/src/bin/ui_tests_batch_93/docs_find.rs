use super::find_model::{FindOptions, FlatFindModel, Validation};
use super::support::{index_of, require_text, suite};

fn plain() -> FindOptions {
    FindOptions::default()
}

fn options(regex: bool, whole_word: bool, match_case: bool, scope: &str) -> FindOptions {
    FindOptions::new(regex, whole_word, match_case, scope)
}

#[test]
fn helper_module_exports_find_replace_api() {
    let src = suite("docs/modules/21_find_replace.js");
    for needle in [
        "NS.findMatches = function (query, options)",
        "NS.replaceAll = replaceAll;",
        "NS.undoReplace = function ()",
        "NS.openFindReplace = function ()",
        "NS.closeFindReplace = close;",
        "function replaceAll(dialog, articleArg)",
        "function matchesIn(article, query, options)",
    ] {
        require_text(&src, needle, "find/replace export");
    }
}

#[test]
fn plain_mode_matches_case_insensitively_by_default() {
    let model = FlatFindModel::new(&["alpha ALPHA Alpha"], Validation::ok());
    assert_eq!(model.find_matches("alpha", &plain()).len(), 3);
}

#[test]
fn match_case_narrows_plain_search() {
    let model = FlatFindModel::new(&["alpha ALPHA Alpha"], Validation::ok());
    assert_eq!(model.find_matches("alpha", &options(false, false, true, "all")).len(), 1);
}

#[test]
fn plain_mode_escapes_regex_metacharacters() {
    let model = FlatFindModel::new(&["a.b axb"], Validation::ok());
    assert_eq!(model.find_matches("a.b", &plain()).len(), 1);
}

#[test]
fn whole_word_restricts_plain_matches() {
    let model = FlatFindModel::new(&["cat catalog cat"], Validation::ok());
    assert_eq!(model.find_matches("cat", &options(false, true, false, "all")).len(), 2);
}

#[test]
fn regex_mode_is_global_and_case_insensitive() {
    let model = FlatFindModel::new(&["a1 a2", "A3"], Validation::ok());
    assert_eq!(model.find_matches(r"a\d", &options(true, false, false, "all")).len(), 3);
}

#[test]
fn regex_mode_honours_match_case() {
    let model = FlatFindModel::new(&["a1 a2", "A3"], Validation::ok());
    assert_eq!(model.find_matches(r"a\d", &options(true, false, true, "all")).len(), 2);
}

#[test]
fn invalid_regex_yields_no_matches() {
    let model = FlatFindModel::new(&["Alpha ("], Validation::ok());
    assert_eq!(model.find_matches("(", &options(true, false, false, "all")).len(), 0);
}

#[test]
fn invalid_regex_never_validates_mutates_or_undoes() {
    let mut model = FlatFindModel::new(&["Alpha ("], Validation::ok());
    let before = model.html();
    model.replace_all("(", "X", &options(true, false, false, "all"));
    assert!(!model.events.iter().any(|event| *event == "validate"));
    assert!(!model.events.iter().any(|event| *event == "write"));
    assert_eq!(model.html(), before);
    assert!(!model.undo_replace());
    assert!(model.statuses.join(" ").contains("Invalid"));
}

#[test]
fn scope_selector_restricts_matches_to_selected_scope() {
    let mut model = FlatFindModel::new(&[], Validation::ok());
    model.set_scopes(&[
        ("body", "BODY_TOKEN"),
        ("headers", "HEAD_TOKEN"),
        ("footnotes", "FOOT_TOKEN"),
        ("comments", "COMM_TOKEN"),
    ]);
    assert_eq!(model.find_matches("TOKEN", &options(false, false, false, "all")).len(), 4);
    for (scope, text) in [
        ("body", "BODY_TOKEN"),
        ("headers", "HEAD_TOKEN"),
        ("footnotes", "FOOT_TOKEN"),
        ("comments", "COMM_TOKEN"),
    ] {
        let found = model.find_matches("TOKEN", &options(false, false, false, scope));
        assert_eq!(found.len(), 1);
        assert_eq!(model.node_text(found[0].node), text);
    }
}

#[test]
fn replace_all_pushes_one_undo_step_and_restores() {
    let mut model = FlatFindModel::new(&["Alpha beta"], Validation::ok());
    let before = model.html();
    model.replace_all("Alpha", "Z", &plain());
    assert_ne!(model.html(), before);
    assert!(model.undo_replace());
    assert_eq!(model.html(), before);
    assert!(!model.undo_replace());
}

#[test]
fn two_replace_all_actions_produce_two_undo_steps() {
    let mut model = FlatFindModel::new(&["Alpha beta"], Validation::ok());
    let before = model.html();
    model.replace_all("Alpha", "Z", &plain());
    model.replace_all("Z", "Y", &plain());
    assert!(model.undo_replace());
    assert!(model.html().contains("Z beta"));
    assert!(model.undo_replace());
    assert_eq!(model.html(), before);
    assert!(!model.undo_replace());
}

#[test]
fn schema_validation_runs_once_before_inner_html_write() {
    let mut model = FlatFindModel::new(&["Alpha"], Validation::ok());
    model.replace_all("Alpha", "X", &plain());
    let validate_at = model.events.iter().position(|event| *event == "validate");
    let write_at = model.events.iter().position(|event| *event == "write");
    match (validate_at, write_at) {
        (Some(validate), Some(write)) => assert!(validate < write),
        _ => assert!(false, "validation must be invoked before any innerHTML mutation"),
    }
    assert_eq!(model.validations, 1);
}

#[test]
fn failed_validation_blocks_mutation_and_undo() {
    let mut model = FlatFindModel::new(&["Alpha"], Validation::failed("blocked"));
    let before = model.html();
    model.replace_all("Alpha", "X", &plain());
    assert!(!model.events.iter().any(|event| *event == "write"));
    assert_eq!(model.html(), before);
    assert!(!model.undo_replace());
    assert!(model.statuses.iter().any(|status| status.contains("blocked")));
}

#[test]
fn static_regex_validation_and_undo_guard_precede_mutation() {
    let src = suite("docs/modules/21_find_replace.js");
    let guard = index_of(
        &src,
        "options.regex && !matcher(query, options)",
        "regex guard",
    );
    let validation = index_of(
        &src,
        "NS.validateHtml(clone.innerHTML, article.innerHTML)",
        "schema validation",
    );
    let push = index_of(&src, "undoStack.push(transaction)", "undo snapshot");
    let write = index_of(&src, "article.innerHTML = clone.innerHTML", "innerHTML write");
    assert!(guard < validation, "regex guard must precede schema validation");
    assert!(validation < push, "schema validation must precede undo snapshot");
    assert!(push < write, "undo snapshot must precede innerHTML mutation");
}
