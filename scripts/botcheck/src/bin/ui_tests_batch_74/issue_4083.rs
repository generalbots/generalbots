use super::common::{require_match, require_text, suite, LOCALES};
use super::people_merge::MergePreviewApp;

fn count(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

#[test]
fn people_merge_preview_reviewed_comparison() {
    let model = suite("people/modules/people-state/07_merge_preview.js");
    for needle in [
        "function conflicts(keep, duplicate)",
        "function joinNotes(left, right)",
        "function unionTags(left, right)",
        "function choicesComplete(keep, duplicate, choices)",
        "function buildMerged(keep, duplicate, choices)",
    ] {
        require_text(&model, needle, "merge preview model contract");
    }
    let dialog = suite("people/modules/people-state/07b_merge_preview_dialog.js");
    for needle in [
        "async function commitMerge()",
        "async function reconcile()",
        "people-merge-partial",
        "Retry removal",
        "operation.stage === \"delete\"",
        "data-merge-choice",
    ] {
        require_text(&dialog, needle, "merge preview dialog contract");
    }

    let mut app = MergePreviewApp::new();
    assert!(app.open_merge(), "Merge duplicate opens the comparison dialog");
    assert!(app.dialog_open, "Merge duplicate opens the comparison dialog");
    assert!(app.operation.is_some(), "Merge duplicate opens the comparison dialog");
    assert!(app.writes.is_empty(), "opening the comparison performs no write");
    assert!(
        app.submit_disabled(),
        "Merge stays disabled before every conflict is chosen"
    );
    let scope = app.scope_line();
    assert!(
        scope.contains("(101)") && scope.contains("(102)") && !scope.contains("(103)"),
        "the sheet names exactly the pair in scope"
    );
    assert_eq!(
        app.select_candidates_len(),
        2,
        "three candidates expose the two duplicates to pick from"
    );
    let fields = app.conflict_fields();
    assert!(
        fields.contains(&"phone".to_string()) && fields.contains(&"notes".to_string()),
        "conflicting phone and notes are listed"
    );

    app.choose("phone", "deleted");
    assert!(
        app.submit_disabled(),
        "choosing only the phone leaves Merge disabled"
    );
    app.choose("notes", "joined");
    assert!(
        !app.submit_disabled(),
        "choosing every conflict enables Merge"
    );
    if let Some((hidden, text)) = app.joined_preview() {
        assert!(!hidden, "the joined-notes preview is visible");
        assert_eq!(count(&text, "First notes"), 1);
        assert_eq!(count(&text, "Other notes"), 1);
    } else {
        assert!(false, "conflicting notes expose a joined preview");
    }
    let result = app.result_preview();
    assert!(
        result.contains("11008")
            && result.contains("First notes")
            && result.contains("Other notes"),
        "the final result previews the chosen phone and notes"
    );

    app.submit();
    let put = app
        .writes
        .iter()
        .find(|write| write.method == "PUT" && write.id == "101");
    let del = app
        .writes
        .iter()
        .find(|write| write.method == "DELETE" && write.id == "102");
    if let Some(write) = put {
        if let Some(body) = &write.body {
            assert_eq!(body.phone, "11008", "the update keeps the chosen phone 11008");
            assert!(
                count(&body.notes, "First notes") == 1
                    && count(&body.notes, "Other notes") == 1,
                "the update preserves both note texts exactly once"
            );
            assert!(
                body.tags.len() == 2
                    && body.tags.contains(&"alpha".to_string())
                    && body.tags.contains(&"beta".to_string()),
                "the update unions the tags"
            );
        } else {
            assert!(false, "the PUT carries a body");
        }
    } else {
        assert!(false, "the survivor is updated once");
    }
    assert!(del.is_some(), "the reviewed duplicate 102 is removed");
    assert!(
        app.writes.iter().all(|write| write.id != "103"),
        "the unrelated candidate 103 is never written"
    );
    assert_eq!(
        app.store_phone("103"),
        Some("11012".to_string()),
        "the unrelated candidate keeps its own record"
    );
    assert!(app.operation.is_none() && !app.dialog_open, "a completed merge closes the comparison");

    let mut cancel_app = MergePreviewApp::new();
    cancel_app.open_merge();
    cancel_app.cancel_click();
    assert!(cancel_app.writes.is_empty(), "Cancel performs no write");
    assert!(
        cancel_app.operation.is_none() && !cancel_app.dialog_open,
        "Cancel closes the comparison without merging"
    );
    cancel_app.open_merge();
    cancel_app.cancel_click();
    assert!(cancel_app.writes.is_empty(), "Close performs no write");

    let mut stale_app = MergePreviewApp::new();
    stale_app.behavior.stale = true;
    stale_app.open_merge();
    stale_app.choose("phone", "deleted");
    stale_app.choose("notes", "joined");
    stale_app.submit();
    let stale_op = stale_app.operation.as_ref();
    let stale_status = stale_app.status();
    assert!(stale_app.writes.is_empty(), "a changed source blocks every write");
    assert!(
        stale_status.contains("changed"),
        "the stale record is disclosed"
    );
    assert_eq!(
        stale_op.map(|operation| operation.keep.phone.as_str()),
        Some("11099"),
        "the comparison reopens with the service's current values"
    );
    assert!(
        stale_app.submit_disabled(),
        "the reopened comparison asks for a fresh choice"
    );

    let mut partial_app = MergePreviewApp::new();
    partial_app.behavior.delete_fails = 1;
    partial_app.open_merge();
    partial_app.choose("phone", "deleted");
    partial_app.choose("notes", "joined");
    partial_app.submit();
    assert_eq!(
        partial_app
            .writes
            .iter()
            .filter(|write| write.method == "PUT")
            .count(),
        1,
        "the first attempt updates the survivor once"
    );
    assert_eq!(
        partial_app
            .writes
            .iter()
            .filter(|write| write.method == "DELETE")
            .count(),
        1,
        "the first attempt tries the removal once"
    );
    assert!(
        partial_app.status().contains("still exists")
            && partial_app.submit_text() == "Retry removal",
        "a failed removal is reported and offers a retry"
    );
    partial_app.submit();
    assert_eq!(
        partial_app
            .writes
            .iter()
            .filter(|write| write.method == "PUT")
            .count(),
        1,
        "the retry does not repeat the committed update"
    );
    assert_eq!(
        partial_app
            .writes
            .iter()
            .filter(|write| write.method == "DELETE")
            .count(),
        2,
        "the retry removes the duplicate"
    );
    assert!(
        partial_app.operation.is_none(),
        "the retry finishes the merge"
    );

    let mut unverified_app = MergePreviewApp::new();
    unverified_app.open_merge();
    unverified_app.choose("phone", "deleted");
    unverified_app.choose("notes", "joined");
    unverified_app.behavior.get_fails = true;
    unverified_app.submit();
    assert!(
        unverified_app.writes.is_empty(),
        "an unverifiable source blocks the write"
    );
    assert!(
        unverified_app.status().contains("Could not verify"),
        "the unverifiable source is disclosed"
    );

    let keys = [
        "people-merge-title",
        "people-merge-scope",
        "people-merge-pick-duplicate",
        "people-merge-kept-record",
        "people-merge-deleted-record",
        "people-merge-record-id",
        "people-merge-conflict-intro",
        "people-merge-no-conflict",
        "people-merge-choice-kept",
        "people-merge-choice-deleted",
        "people-merge-choice-joined",
        "people-merge-joined-preview",
        "people-merge-result",
        "people-merge-pending",
        "people-merge-tags",
        "people-merge-no-tags",
        "people-merge-delete-note",
        "people-merge-conflict-required",
        "people-merge-saving",
        "people-merge-removing",
        "people-merge-partial",
        "people-merge-retry",
        "people-merge-apply",
        "people-merge-stale",
        "people-merge-unverified",
    ];
    for locale in LOCALES {
        let catalog = super::common::read(&format!("botlib/locales/{locale}/contacts.ftl"));
        for key in keys {
            require_match(
                &catalog,
                &format!("(?m)^{key} = "),
                &format!("{locale} carries {key}"),
            );
        }
    }
}
