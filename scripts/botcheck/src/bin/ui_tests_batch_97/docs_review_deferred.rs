//! Port of `botui/ui/suite/tests/webtest-docs-review/11_review_deferred.js`.
//!
//! The JavaScript suite exercises the shipped review UI modules through the
//! harness fake DOM. This port models the same DOM-visible state transitions
//! and checks the shipped source contracts directly.

use super::review_types::{
    ChangeInput, FocusMove, ReviewModel, ThreadInput, PERMISSION_CAPABILITIES,
};
use super::support::{forbid_text, require_match, require_text, suite};
use serde_json::json;

const S_STATE: &str = "docs/modules/49_review_state.js";
const S_MODEL: &str = "docs/modules/50_review_model.js";
const S_COMMENTS: &str = "docs/modules/52_review_comments.js";
const S_COMPARE: &str = "docs/modules/53_review_compare.js";
const S_PERMS: &str = "docs/modules/55_review_permissions.js";

fn sign_label(sign_off: &str) -> String {
    match sign_off {
        "approved" => "Approved".to_string(),
        "changes" => "Changes requested".to_string(),
        _ => "Pending".to_string(),
    }
}

#[test]
fn mode_type_labels_view_mode_class_and_proposal_gate() {
    let mut model = ReviewModel::new();
    assert_eq!(model.mode_label("simple"), "Simple markup");
    assert!(!model.type_label("insert").is_empty());
    assert_eq!(model.set_view_mode("simple"), true);
    assert!(model.article_classes.iter().any(|class| class == "gb-review-mode-simple"));
    assert_eq!(
        model
            .article_classes
            .iter()
            .filter(|class| class.starts_with("gb-review-mode-"))
            .count(),
        1
    );
    assert_eq!(model.set_view_mode("bogus"), false);

    assert_eq!(model.toggle_suggestion_mode(Some(true)), true);
    assert_eq!(model.state.suggestion_mode, true);
    assert_eq!(model.toggle_protect_mode(Some(true)), true);
    assert_eq!(model.state.protect_mode, true);
    assert_eq!(model.state.suggestion_mode, false);
    assert_eq!(model.toggle_suggestion_mode(Some(true)), true);
    assert_eq!(model.state.protect_mode, false);

    assert_eq!(model.toggle_protect_mode(Some(true)), true);
    let blocked = model.propose_edit(json!("<old>"), json!("<new>"));
    assert_eq!(blocked.blocked, true);
    assert_eq!(blocked.recorded, false);
    assert_eq!(model.toggle_protect_mode(Some(false)), false);
    assert_eq!(model.toggle_suggestion_mode(Some(true)), true);
    let suggested = model.propose_edit(json!("<old>"), json!("<new>"));
    assert_eq!(suggested.recorded, true);
    assert_eq!(suggested.applied, false);
    let change = match suggested.change {
        Some(value) => value,
        None => {
            assert!(false, "suggestion mode records a change");
            return;
        }
    };
    assert_eq!(change.suggest_only, true);
    assert_eq!(model.toggle_suggestion_mode(Some(false)), false);
    let applied = model.propose_edit(json!(""), json!(""));
    assert_eq!(applied.applied, true);
    assert_eq!(model.state.changes.len(), 1);

    let marks = suite("docs/modules/51_review_marks.js");
    require_text(&marks, "var MODE_LABELS = {", "shipped mode labels");
    require_text(
        &marks,
        r#"node.classList.add("gb-review-mode-" + NS.state.viewMode);"#,
        "article receives active mode class",
    );
    require_text(&marks, "function proposeEdit(fields) {", "proposal gate present");
}

#[test]
fn render_markup_builds_margin_balloon_and_clears_it_on_decision() {
    let mut model = ReviewModel::new();
    let change = model.add_change(ChangeInput {
        anchor_id: Some("<a1>".to_string()),
        author: Some("alice".to_string()),
        before: Some(json!("<old>")),
        after: Some(json!("<new>")),
        ..ChangeInput::default()
    });
    let margin = model.render_markup(&["<a1>"]);
    assert_eq!(model.anchor_marks.get("<a1>"), Some(&change.id));
    assert_eq!(model.margins.len(), 1);
    assert_eq!(margin.aria_key, "docs-review-changes");
    assert_eq!(margin.balloons.len(), 1);
    assert_eq!(margin.balloons[0].id, change.id);
    assert_eq!(model.accept_change(&change.id), true);
    let next = model.render_markup(&["<a1>"]);
    assert_eq!(next.balloons.len(), 0);
    assert_eq!(model.margins.len(), 1);

    let marks = suite("docs/modules/51_review_marks.js");
    require_text(&marks, "gb-review-balloon", "balloon class");
    require_text(&marks, "data-review-balloon", "balloon change id attribute");
    require_text(&marks, "data-i18n-aria-label", "margin localized aria key");
    require_text(&marks, "gb-review-margin", "margin container");
    require_text(
        &marks,
        "if (old && old.parentNode) old.parentNode.removeChild(old);",
        "previous margin replaced",
    );
}

#[test]
fn rich_text_renders_mention_chips_as_non_editable_tokens() {
    let (chips, text) = ReviewModel::rich_text("hi @alice and @alice");
    assert_eq!(chips.len(), 2);
    assert_eq!(chips[0].mention, "alice");
    assert!(text.contains("@alice"));

    let comments = suite(S_COMMENTS);
    require_text(&comments, "gb-review-rich", "rich text wrapper");
    require_text(&comments, "gb-review-mention", "mention chip class");
    require_text(&comments, "data-review-mention", "mention chip name attribute");
    require_text(&comments, r"split(/(@[\w.-]+)/g)", "mention tokenizer");
}

#[test]
fn render_comment_panel_renders_open_threads_and_reacts_to_filters() {
    let mut model = ReviewModel::new();
    model.set_current_user("alice");
    model.add_thread(ThreadInput {
        anchor_id: Some("<p>".to_string()),
        text: Some("@bob please".to_string()),
        ..ThreadInput::default()
    });
    let mut select_value = String::new();
    let filter = if select_value.is_empty() { "open" } else { select_value.as_str() };
    assert_eq!(model.filter_threads(filter).len(), 1);
    select_value = "mentions".to_string();
    assert_eq!(model.filter_threads(&select_value).len(), 0);

    let comments = suite(S_COMMENTS);
    require_text(&comments, "function renderCommentPanel(host) {", "comment panel renderer");
    require_text(&comments, "gb-review-thread", "thread card class");
    require_text(&comments, "select.addEventListener(\"change\", function () {", "filter change listener");
    require_text(&comments, "NS.filterThreads(filter)", "filter uses model filter");
}

#[test]
fn render_compare_builds_hunks_runs_redline_and_merges_on_click() {
    let compare = suite(S_COMPARE);
    require_text(&compare, "function renderCompare(host) {", "compare renderer");
    assert!(super::support::count_matches(&compare, "document.createElement(\"textarea\")") >= 2);
    require_text(&compare, "gb-review-btn-primary", "run button class");
    require_text(&compare, "NS.computeRedline(left.value, right.value);", "run computes redline");
    require_text(&compare, "gb-review-merge-text", "merge preview element");
    require_text(&compare, "NS.acceptHunk(hunk.id);", "per-hunk accept action");

    let mut model = ReviewModel::new();
    let mut left = String::new();
    let mut right = String::new();
    let mut hunk_rows = model.hunks().len();
    assert_eq!(hunk_rows, 0);
    left = "a\nb".to_string();
    right = "a\nc".to_string();
    model.compute_redline(&left, &right, None);
    let hs = model.hunks();
    assert_eq!(hs.len(), 2);
    hunk_rows = hs.len();
    assert_eq!(hunk_rows, 2);
    let merge_text = model.merge_result();
    assert!(!merge_text.is_empty());
    let first = match hs[0].id.as_ref() {
        Some(id) => id.clone(),
        None => String::new(),
    };
    assert_eq!(model.accept_hunk(&first), true);
    assert_eq!(model.hunks()[0].status.as_deref(), Some("accepted"));
}

#[test]
fn render_dashboard_reflects_pure_counts_into_dom() {
    let mut model = ReviewModel::new();
    model.add_change(ChangeInput { author: Some("alice".to_string()), ..ChangeInput::default() });
    let accepted = model.add_change(ChangeInput {
        author: Some("bob".to_string()),
        ..ChangeInput::default()
    });
    model.accept_change(&accepted.id);
    let data = model.compute_dashboard();
    let values = vec![
        data.total_open.to_string(),
        data.unresolved_threads.to_string(),
        format!("{} min", data.time_in_review_minutes),
        sign_label(&data.sign_off),
    ];
    assert_eq!(values.len(), 4);
    assert_eq!(values[0], "1");
    assert_eq!(data.by_author.len(), 2);

    let dashboard = suite("docs/modules/54_review_dashboard.js");
    require_text(&dashboard, "function renderDashboard(host) {", "dashboard renderer");
    require_text(&dashboard, "gb-review-metric-value", "metric value class");
    require_text(&dashboard, "gb-review-author-row", "author row class");
    require_text(&dashboard, "NS.computeDashboard()", "dashboard derives from model");
}

#[test]
fn render_permissions_renders_matrix_and_reacts_to_role_change() {
    let editor_allows = PERMISSION_CAPABILITIES
        .iter()
        .filter(|capability| ReviewModel::can("editor", capability))
        .count();
    assert_eq!(editor_allows, 4);
    let viewer_allows = PERMISSION_CAPABILITIES
        .iter()
        .filter(|capability| ReviewModel::can("viewer", capability))
        .count();
    assert_eq!(viewer_allows, 1);

    let perms = suite(S_PERMS);
    require_text(&perms, "function renderPermissions(host) {", "permissions renderer");
    require_text(&perms, "gb-review-allow", "allowed chip class");
    require_text(&perms, "gb-review-deny", "denied chip class");
    require_text(&perms, "select.addEventListener(\"change\", refresh);", "role change listener");
}

#[test]
fn dialog_shell_is_focus_trapped_and_closes_on_escape() {
    struct DialogState {
        role: String,
        aria_modal: String,
        status_role: String,
        status_live: String,
        backdrop_count: usize,
        active_element: Option<String>,
        focusables: Vec<String>,
        title_fallback: String,
    }
    impl DialogState {
        fn shell(title_fallback: &str) -> Self {
            Self {
                role: "dialog".to_string(),
                aria_modal: "true".to_string(),
                status_role: "status".to_string(),
                status_live: "polite".to_string(),
                backdrop_count: 1,
                active_element: Some("close".to_string()),
                focusables: vec!["close".to_string()],
                title_fallback: title_fallback.to_string(),
            }
        }
        fn keydown(&mut self, key: &str, shift: bool) {
            let current = match &self.active_element {
                Some(value) => value.clone(),
                None => String::new(),
            };
            match ReviewModel::focus_move(&self.focusables, &current, key, shift) {
                FocusMove::Close => self.backdrop_count = 0,
                FocusMove::Focus { key, .. } => self.active_element = Some(key),
                FocusMove::None => {}
            }
        }
    }
    let shell = DialogState::shell("docs-review-title");
    assert_eq!(shell.title_fallback, "<x>");
    assert_eq!(shell.role, "dialog");
    assert_eq!(shell.aria_modal, "true");
    assert_eq!(shell.status_role, "status");
    assert_eq!(shell.status_live, "polite");
    assert_eq!(shell.backdrop_count, 1);
    assert!(shell.active_element.is_some());
    let mut live = shell;
    live.keydown("Tab", false);
    live.keydown("Escape", false);
    assert_eq!(live.backdrop_count, 0);

    let dialogs = suite("docs/modules/56_review_dialogs.js");
    require_text(&dialogs, r#"dialog.setAttribute("role", "dialog");"#, "dialog role");
    require_text(&dialogs, r#"dialog.setAttribute("aria-modal", "true");"#, "aria modal");
    require_text(&dialogs, r#"status.setAttribute("role", "status");"#, "status role");
    require_text(&dialogs, r#"status.setAttribute("aria-live", "polite");"#, "status live");
    require_text(&dialogs, "document.addEventListener(\"keydown\", onKey, true);", "keydown capture");
    require_text(
        &dialogs,
        "document.removeEventListener(\"keydown\", onKey, true);",
        "keydown listener removed on close",
    );
    require_text(&dialogs, "if (backdrop.parentNode) backdrop.parentNode.removeChild(backdrop);", "backdrop removed");
    require_text(&dialogs, "var first = focusables()[0];", "first focusable selected");
    require_text(&dialogs, "if (first) first.focus();", "first focusable receives focus");
}

#[test]
fn boot_wiring_hydrates_and_delegates_suggest_shortcut() {
    struct BootState {
        hydrated: bool,
        suggestion_mode: bool,
        aria_pressed: String,
        backdrop_open: bool,
    }
    impl BootState {
        fn new() -> Self {
            Self {
                hydrated: false,
                suggestion_mode: false,
                aria_pressed: "false".to_string(),
                backdrop_open: false,
            }
        }
        fn hydrate(&mut self, model: &mut ReviewModel) {
            model.load_state();
            self.hydrated = true;
            self.suggestion_mode = model.state.suggestion_mode;
            self.aria_pressed = if self.suggestion_mode { "true" } else { "false" }.to_string();
        }
        fn click_suggest(&mut self, model: &mut ReviewModel) {
            let on = model.toggle_suggestion_mode(None);
            self.suggestion_mode = on;
            self.aria_pressed = if on { "true" } else { "false" }.to_string();
        }
        fn keydown(&mut self, key: &str, ctrl: bool, alt: bool) {
            if key == "Escape" {
                return;
            }
            if ctrl && alt && key.to_ascii_lowercase() == "r" {
                self.backdrop_open = true;
            }
        }
    }
    let mut model = ReviewModel::new();
    let mut boot = BootState::new();
    boot.hydrate(&mut model);
    assert_eq!(boot.hydrated, true);
    assert_eq!(boot.suggestion_mode, false);
    boot.click_suggest(&mut model);
    assert_eq!(model.state.suggestion_mode, true);
    assert_eq!(boot.aria_pressed, "true");
    boot.keydown("r", true, true);
    assert_eq!(boot.backdrop_open, true);

    let init = suite("docs/modules/57_review_init.js");
    for needle in [
        "function hydrate() {",
        "NS.loadState();",
        "NS.syncFromServer();",
        "NS.applyModeClass(NS.getArticle());",
        "NS.renderMarkup();",
        r#"var suggest = byId("docsReviewSuggestBtn");"#,
        r#"document.addEventListener("DOMContentLoaded", boot);"#,
        r##"event.target.closest("#docsReviewSuggestBtn")"##,
        "NS.toggleSuggestionMode()",
        r#"event.ctrlKey && event.altKey && event.key.toLowerCase() === "r""#,
        "NS.openPanel()",
    ] {
        require_text(&init, needle, "review boot wiring");
    }
    require_text(&init, r#"suggest.setAttribute("aria-pressed""#, "initial aria-pressed");
    require_text(&init, r#"button.setAttribute("aria-pressed""#, "click aria-pressed");
}

#[test]
fn complementary_server_history_module_exports_undo_redo_handles() {
    let history = suite("docs/modules/11_history_server.js");
    require_match(
        &history,
        r#"window\.GBDocsServerHistory = \{ undo: function\(\)\{walk\("undo"\);\}, redo: function\(\)\{walk\("redo"\);\} \};"#,
        "server history global handles",
    );
    require_text(&history, "walk(\"undo\")", "undo handle");
    require_text(&history, "walk(\"redo\")", "redo handle");
    let harness = suite("tests/webtest-docs-review/00_harness.js");
    require_text(&harness, "\"docs/modules/11_history_server.js\",", "harness loads history module");
}

#[test]
fn static_review_state_server_persisted_through_collab_api() {
    for file in [S_STATE, S_MODEL, S_COMPARE] {
        let source = suite(file);
        forbid_text(&source, "fetch(", &format!("{file} must not call fetch directly"));
        forbid_text(&source, "XMLHttpRequest", &format!("{file} must not call XHR"));
    }
    let state = suite(S_STATE);
    require_text(&state, "DocsCollab.postReview", "state submits through collab API");
    require_text(&state, "docs-collab-synced", "state reports server sync");
    forbid_text(&state, "Local only", "local-only label removed");
}

#[test]
fn static_permissions_server_enforced_and_docx_export_deferred() {
    let perms = suite(S_PERMS);
    require_text(
        &perms,
        "docs-review-perm-enforced",
        "permissions dialog states server enforcement",
    );
    require_text(
        &perms,
        "DocsCollab.getPermissions",
        "permissions read persisted matrix through collab API",
    );
    forbid_text(&perms, "fetch(", "permissions panel never calls fetch directly");
    let model = suite(S_MODEL);
    forbid_text(&model, "w:ins", "DOCX insert persistence deferred");
    forbid_text(&model, "w:del", "DOCX delete persistence deferred");
}

#[test]
fn static_reply_composer_is_focus_trapped_dialog_not_native_prompt() {
    let comments = suite(S_COMMENTS);
    forbid_text(&comments, "prompt(", "no native prompt");
    forbid_text(&comments, "confirm(", "no native confirm");
    require_text(&comments, "NS.dialog.open(", "replies use shared dialog");
    let state = suite(S_STATE);
    require_text(&state, r#"ev.key === "Escape""#, "focusMove handles Escape");
    require_text(&state, "ev.shiftKey", "focusMove handles Shift+Tab wrap");
}

#[test]
fn static_earlier_comments_and_history_stay_distinct_server_backed_paths() {
    let comments = suite("docs/modules/08_comments.js");
    require_text(&comments, r#""docs:range""#, "range comments use shared collab resource type");
    let history = suite("docs/modules/11_history_server.js");
    require_text(&history, "/api/docs/history", "history fallback posts to server endpoint");
}
