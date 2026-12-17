//! Port of `botui/ui/suite/tests/webtest-docs-review/10_review.js` (#2425).

use super::review_types::{
    Anchor, ChangeInput, Edit, FocusMove, ReplyInput, ReviewModel, ThreadInput, ROLES, VIEW_MODES,
};
use super::support::{require_match, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn status_of(model: &ReviewModel, id: &str) -> String {
    model
        .get_change(id)
        .map(|change| change.status.clone())
        .unwrap_or_default()
}

fn open_changes(model: &ReviewModel) -> usize {
    model
        .state
        .changes
        .iter()
        .filter(|change| change.status == "open")
        .count()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn review_modules_load_and_export_pure_api() {
    let exports: &[(&str, &[&str])] = &[
        (
            "docs/modules/49_review_state.js",
            &[
                "substitute", "tr", "esc", "uid", "docId", "docKey", "readStore",
                "writeStore", "defaultState", "loadState", "persist", "setCurrentUser",
                "me", "focusMove",
            ],
        ),
        (
            "docs/modules/50_review_model.js",
            &[
                "undo", "addChange", "getChange", "acceptChange", "rejectChange",
                "acceptByAuthor", "rejectByAuthor", "changeAuthors", "adjustAnchor",
                "mentions", "addThread", "getThread", "reply", "resolveThread",
                "reopenThread", "filterThreads", "computeRedline", "hunks", "acceptHunk",
                "rejectHunk", "mergeResult", "computeDashboard", "setSignOff",
            ],
        ),
        (
            "docs/modules/51_review_marks.js",
            &[
                "modeLabel", "applyModeClass", "setViewMode", "toggleSuggestionMode",
                "toggleProtectMode", "proposeEdit", "typeLabel", "renderMarkup",
            ],
        ),
        ("docs/modules/52_review_comments.js", &["richText", "renderCommentPanel"]),
        ("docs/modules/53_review_compare.js", &["renderCompare"]),
        ("docs/modules/54_review_dashboard.js", &["renderDashboard"]),
        ("docs/modules/55_review_permissions.js", &["can", "renderPermissions"]),
        ("docs/modules/56_review_dialogs.js", &["renderWorkspace", "openPanel"]),
    ];
    for (file, names) in exports {
        let source = suite(file);
        require_text(&source, "\"use strict\";", file);
        for name in *names {
            let pattern = format!(r"NS\.{}\s*=", regex::escape(name));
            require_match(&source, &pattern, &format!("{file} exports {name}"));
        }
    }
    let state_source = suite("docs/modules/49_review_state.js");
    require_text(
        &state_source,
        r#"NS.VIEW_MODES = ["all", "simple", "none", "original", "final"];"#,
        "shipped view modes",
    );
    require_text(
        &state_source,
        r#"NS.ROLES = ["owner", "editor", "commenter", "viewer"];"#,
        "shipped roles",
    );
    assert_eq!(VIEW_MODES.join("|"), "all|simple|none|original|final");
    assert_eq!(ROLES.join("|"), "owner|editor|commenter|viewer");
}

#[test]
fn substitute_esc_tr_are_deterministic() {
    let model = ReviewModel::new();
    let mut params = BTreeMap::new();
    params.insert("n".to_string(), "7".to_string());
    assert_eq!(ReviewModel::substitute("{$n}/{$n}", &params), "7/7");
    let mut spaced = BTreeMap::new();
    spaced.insert("a".to_string(), "<x>".to_string());
    spaced.insert("b".to_string(), "<y>".to_string());
    assert_eq!(
        ReviewModel::substitute("{ $a } - { $b }", &spaced),
        "<x> - <y>"
    );
    assert_eq!(
        ReviewModel::esc("<a href='x'>&\""),
        "&lt;a href=&#39;x&#39;&gt;&amp;&quot;"
    );
    assert_eq!(model.tr("k", "<fallback>", None), "<fallback>");
    let mut tr_params = BTreeMap::new();
    tr_params.insert("m".to_string(), "<v>".to_string());
    assert_eq!(
        model.tr("k", "M: { $m }", Some(&tr_params)),
        "M: <v>"
    );
}

#[test]
fn document_scoped_storage_keys_and_load_state_validation() {
    let mut model = ReviewModel::new();
    assert_eq!(model.doc_id(), "current");
    assert_eq!(model.doc_key("state"), "docs2425:current:state");
    assert_eq!(model.write_store("probe", &json!({"a": 1})), true);
    assert_eq!(model.read_store("probe", None), Some(json!({"a": 1})));
    assert_eq!(
        model.read_store("absent", Some(json!("<d>"))),
        Some(json!("<d>"))
    );
    let stored = json!({
        "viewMode": "bad-mode",
        "role": "admin-bogus",
        "changes": "not-array",
        "suggestionMode": true,
        "signOff": 7,
        "currentUser": ""
    });
    let raw = match serde_json::to_string(&stored) {
        Ok(text) => text,
        Err(_) => {
            assert!(false, "stored fixture must serialize");
            String::new()
        }
    };
    let key = model.doc_key("state");
    model.storage.insert(key, raw);
    model.load_state();
    let state = model.state.clone();
    assert_eq!(state.view_mode, "all", "invalid viewMode falls back");
    assert_eq!(state.role, "editor", "invalid role falls back");
    assert!(state.changes.is_empty(), "non-array changes fall back");
    assert_eq!(state.suggestion_mode, true, "valid boolean preserved");
    assert_eq!(state.sign_off, "pending", "non-string signOff falls back");
    assert_eq!(state.current_user, "You", "empty currentUser falls back");
    require_text(
        &suite("docs/modules/49_review_state.js"),
        "var PREFIX = \"docs2425:\";",
        "state store prefix",
    );
}

#[test]
fn focus_move_is_pure_focus_trap_contract() {
    let keys = strings(&["a", "b", "c"]);
    assert_eq!(
        ReviewModel::focus_move(&keys, "b", "Tab", false),
        FocusMove::Focus { index: 2, key: "c".to_string() }
    );
    assert_eq!(
        ReviewModel::focus_move(&keys, "a", "Tab", true),
        FocusMove::Focus { index: 2, key: "c".to_string() }
    );
    assert_eq!(
        ReviewModel::focus_move(&keys, "c", "Tab", false),
        FocusMove::Focus { index: 0, key: "a".to_string() }
    );
    assert_eq!(ReviewModel::focus_move(&keys, "a", "Escape", false), FocusMove::Close);
    assert_eq!(ReviewModel::focus_move(&keys, "a", "Enter", false), FocusMove::None);
    assert_eq!(ReviewModel::focus_move(&[], "a", "Tab", false), FocusMove::None);
}

#[test]
fn add_change_normalizes_fields_and_defaults() {
    let mut model = ReviewModel::new();
    let change = model.add_change(ChangeInput {
        kind: Some("bogus".to_string()),
        before: Some(json!(12)),
        after: Some(Value::Null),
        suggest_only: true,
        ..ChangeInput::default()
    });
    assert_eq!(change.status, "open");
    assert_eq!(change.kind, "insert", "unknown type normalized to insert");
    assert_eq!(change.before, "12");
    assert_eq!(change.after, "");
    assert_eq!(change.suggest_only, true);
    assert_eq!(change.offset, 0);
    assert_eq!(model.get_change(&change.id), Some(&change));
}

#[test]
fn accepting_one_change_leaves_neighbours_untouched_and_undo_restores() {
    let mut model = ReviewModel::new();
    model.add_change(ChangeInput {
        id: Some("<a>".to_string()),
        author: Some("alice".to_string()),
        ..ChangeInput::default()
    });
    model.add_change(ChangeInput {
        id: Some("<b>".to_string()),
        author: Some("alice".to_string()),
        ..ChangeInput::default()
    });
    model.add_change(ChangeInput {
        id: Some("<c>".to_string()),
        author: Some("bob".to_string()),
        ..ChangeInput::default()
    });
    assert_eq!(model.accept_change("<a>"), true);
    assert_eq!(status_of(&model, "<a>"), "accepted");
    assert_eq!(status_of(&model, "<b>"), "open");
    assert_eq!(status_of(&model, "<c>"), "open");
    assert_eq!(model.accept_change("<a>"), false);
    assert_eq!(model.reject_change("<b>"), true);
    assert_eq!(status_of(&model, "<b>"), "rejected");
    assert_eq!(model.undo(), true);
    assert_eq!(status_of(&model, "<b>"), "open");
    assert_eq!(model.undo(), true);
    assert_eq!(status_of(&model, "<a>"), "open");
    assert_eq!(model.undo(), false);
}

#[test]
fn bulk_accept_200_changes_and_three_undos_restore_all() {
    let mut model = ReviewModel::new();
    let authors = ["alice", "bob", "carol"];
    for index in 0..200usize {
        model.add_change(ChangeInput {
            author: Some(authors[index % 3].to_string()),
            ..ChangeInput::default()
        });
    }
    assert_eq!(model.state.changes.len(), 200);
    assert_eq!(model.change_authors(), strings(&["alice", "bob", "carol"]));
    for author in authors {
        assert!(model.accept_by_author(author) > 0, "bulk accept {author}");
    }
    assert_eq!(open_changes(&model), 0);
    for _ in 0..3 {
        assert_eq!(model.undo(), true);
    }
    assert_eq!(open_changes(&model), 200);
    assert_eq!(model.reject_by_author("nobody"), 0);
}

#[test]
fn stable_anchor_survives_many_edits_above_it() {
    let anchor = Anchor { anchor_id: "<p1>".to_string(), offset: 50 };
    let mut edits = Vec::new();
    for _ in 0..20 {
        edits.push(Edit { anchor_id: "<p0>".to_string(), at: 0, delta: 3 });
    }
    let after_above = ReviewModel::adjust_anchor(&anchor, &edits);
    assert_eq!(after_above.offset, 50);
    let shifted = ReviewModel::adjust_anchor(
        &after_above,
        &[Edit { anchor_id: "<p1>".to_string(), at: 10, delta: -5 }],
    );
    assert_eq!(shifted.offset, 45);
    let after_offset = ReviewModel::adjust_anchor(
        &shifted,
        &[Edit { anchor_id: "<p1>".to_string(), at: 90, delta: 9 }],
    );
    assert_eq!(after_offset.offset, 45);
    let clamped = ReviewModel::adjust_anchor(
        &shifted,
        &[Edit { anchor_id: "<p1>".to_string(), at: 45, delta: -100 }],
    );
    assert_eq!(clamped.offset, 0);
}

#[test]
fn mentions_are_extracted_and_deduplicated() {
    assert_eq!(
        ReviewModel::mentions("@alice @bob @alice hello"),
        strings(&["alice", "bob"])
    );
    assert_eq!(ReviewModel::mentions("no mentions here"), Vec::<String>::new());
    assert_eq!(
        ReviewModel::mentions("@a.b @a-b @a.b"),
        strings(&["a.b", "a-b"])
    );
}

#[test]
fn threaded_comments_replies_resolve_reopen_and_filters() {
    let mut model = ReviewModel::new();
    model.set_current_user("alice");
    let t1 = model.add_thread(ThreadInput {
        anchor_id: Some("<p1>".to_string()),
        offset: Some(12),
        text: Some("@bob look".to_string()),
        quote: Some("<q>".to_string()),
        ..ThreadInput::default()
    });
    let t2 = model.add_thread(ThreadInput {
        anchor_id: Some("<p2>".to_string()),
        text: Some("@alice ping".to_string()),
        ..ThreadInput::default()
    });
    assert_eq!(t1.mentions, strings(&["bob"]));
    let reply = model.reply(
        &t1.id,
        ReplyInput {
            author: Some("carol".to_string()),
            text: Some("@alice agreed".to_string()),
        },
    );
    let reply = match reply {
        Some(value) => value,
        None => {
            assert!(false, "reply must be stored");
            return;
        }
    };
    assert_eq!(reply.mentions.get(0).map(String::as_str), Some("alice"));
    assert_eq!(model.get_thread(&t1.id).map(|t| t.replies.len()), Some(1));
    assert_eq!(model.filter_threads("open").len(), 2);
    assert!(model.filter_threads("mentions").iter().any(|t| t.id == t2.id));
    assert!(model.filter_threads("mentions").iter().any(|t| t.id == t1.id));
    assert!(model.filter_threads("mine").iter().any(|t| t.id == t2.id));
    assert_eq!(model.resolve_thread(&t1.id), true);
    assert_eq!(model.resolve_thread(&t1.id), false);
    assert_eq!(model.filter_threads("open").len(), 1);
    assert_eq!(model.reopen_thread(&t1.id), true);
    assert_eq!(model.filter_threads("open").len(), 2);
    assert_eq!(
        model.reply("<missing>", ReplyInput { text: Some("x".to_string()), ..ReplyInput::default() }),
        None
    );
}

#[test]
fn compute_redline_produces_ordered_hunks_and_merge_honors_decisions() {
    let mut model = ReviewModel::new();
    let ops = model.compute_redline("a\nb\nc", "a\nx\nc", None);
    assert_eq!(ops[0].kind, "equal");
    let hs = model.hunks();
    assert_eq!(hs.len(), 2);
    assert_eq!(hs[0].kind, "delete");
    assert_eq!(hs[1].kind, "insert");
    assert_eq!(hs[0].status.as_deref(), Some("open"));
    assert_eq!(hs[1].status.as_deref(), Some("open"));
    let first = match hs[0].id.as_ref() {
        Some(id) => id.clone(),
        None => String::new(),
    };
    let second = match hs[1].id.as_ref() {
        Some(id) => id.clone(),
        None => String::new(),
    };
    assert!(!first.is_empty() && !second.is_empty());
    model.set_hunk_status(&first, "rejected");
    model.set_hunk_status(&second, "accepted");
    assert_eq!(model.merge_result(), "a\nb\nx\nc");
    model.set_hunk_status(&first, "accepted");
    model.set_hunk_status(&second, "rejected");
    assert_eq!(model.merge_result(), "a\nc");
    assert_eq!(model.accept_hunk(&first), false);
}

#[test]
fn oversized_compare_collapses_to_bounded_two_hunk_redline() {
    let mut model = ReviewModel::new();
    let mut left = Vec::new();
    let mut right = Vec::new();
    for index in 0..401usize {
        left.push(format!("L{index}"));
        right.push(format!("R{index}"));
    }
    let ops = model.compute_redline(&left.join("\n"), &right.join("\n"), None);
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0].kind, "delete");
    assert_eq!(ops[1].kind, "insert");
    assert_eq!(model.hunks().len(), 2);
}

#[test]
fn dashboard_counts_and_signoff_are_derived_undoable_state() {
    let mut model = ReviewModel::new();
    model.add_change(ChangeInput { author: Some("alice".to_string()), ..ChangeInput::default() });
    model.add_change(ChangeInput { author: Some("alice".to_string()), ..ChangeInput::default() });
    let bob = model.add_change(ChangeInput {
        author: Some("bob".to_string()),
        ..ChangeInput::default()
    });
    model.accept_change(&bob.id);
    let thread = model.add_thread(ThreadInput {
        text: Some("<x>".to_string()),
        ..ThreadInput::default()
    });
    model.resolve_thread(&thread.id);
    model.state.review_started_at -= 5 * 60_000;
    let data = model.compute_dashboard();
    assert_eq!(data.by_author.get("alice").map(|row| row.open), Some(2));
    assert_eq!(data.by_author.get("bob").map(|row| row.accepted), Some(1));
    assert_eq!(data.total_open, 2);
    assert_eq!(data.unresolved_threads, 0);
    assert_eq!(data.time_in_review_minutes, 5);
    assert_eq!(data.sign_off, "pending");
    assert_eq!(model.set_sign_off("approved"), true);
    assert_eq!(model.set_sign_off("bogus"), false);
    assert_eq!(model.compute_dashboard().sign_off, "approved");
    assert_eq!(model.undo(), true);
    assert_eq!(model.compute_dashboard().sign_off, "pending");
}

#[test]
fn permission_matrix_can_matches_shipped_rows() {
    let cases = [
        ("owner", "manage", true),
        ("owner", "signoff", true),
        ("editor", "review", true),
        ("editor", "signoff", false),
        ("commenter", "suggest", true),
        ("commenter", "edit", false),
        ("commenter", "review", false),
        ("viewer", "comment", true),
        ("viewer", "edit", false),
        ("viewer", "suggest", false),
        ("nobody", "comment", false),
    ];
    for (role, capability, expected) in cases {
        assert_eq!(
            ReviewModel::can(role, capability),
            expected,
            "{role} {capability}"
        );
    }
}
