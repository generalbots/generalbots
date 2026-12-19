use super::collab_share_model::ShareState;
use super::support::{suite, Checks};

fn assert_empty(checks: &mut Checks, app: &ShareState, label: &str) {
    checks.same(
        app.input_value("email"),
        "",
        format!("{label} starts with an empty recipient"),
    );
    checks.same(
        app.input_value("role"),
        "editor",
        format!("{label} starts with the default role"),
    );
    checks.ok(
        app.input_value("link_role") == "viewer"
            && app.input_value("email_link_to").is_empty()
            && app.input_value("new_owner").is_empty(),
        format!("{label} starts with empty link and transfer fields"),
    );
}

#[test]
fn collab_share_cancel_resets_draft_fields() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("docs", "alpha", "Share Alpha");
    app.set_input("email", "alpha@example.invalid");
    app.set_input("role", "commenter");
    app.set_input("link_role", "editor");
    app.set_input("email_link_to", "mail@example.invalid");
    app.set_input("new_owner", "owner@example.invalid");
    checks.ok(
        !app.input_value("email").is_empty(),
        "Alpha staged a recipient before cancel",
    );
    app.close();
    checks.same(app.input_value("email"), "", "cancel clears recipient immediately");
    checks.same(app.input_value("role"), "editor", "cancel restores default role");
    checks.ok(
        app.input_value("link_role") == "viewer"
            && app.input_value("email_link_to").is_empty()
            && app.input_value("new_owner").is_empty(),
        "cancel clears independent transfer and link drafts",
    );
    app.open("docs", "beta", "Share Beta");
    assert_empty(&mut checks, &app, "Beta");
    checks.same(app.posts.len(), 0, "canceled Alpha draft never submits an invitation");
    checks.finish("4123_cancel_reset")
}

#[test]
fn collab_share_switching_items_resets_draft() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("slides", "deck-a", "Share Deck A");
    app.set_input("email", "alpha@example.invalid");
    app.set_input("role", "commenter");
    app.open("slides", "deck-b", "Share Deck B");
    assert_empty(&mut checks, &app, "Deck B");
    checks.same(app.posts.len(), 0, "switching decks never submits previous draft");
    checks.finish("4123_switch_reset")
}

#[test]
fn collab_share_cancel_while_invite_pending_keeps_new_draft() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("task", "task-a", "Share Task A");
    app.set_input("email", "alpha@example.invalid");
    app.set_input("role", "commenter");
    app.click_add();
    checks.same(app.posts.len(), 1, "Task A invitation is in flight");
    app.open("task", "task-b", "Share Task B");
    app.set_input("email", "beta@example.invalid");
    app.resolve_post(0, true, "");
    checks.same(app.posts.len(), 1, "no second invitation is submitted for Task B");
    checks.same(
        app.posts[0].body.resource_id.as_str(),
        "task-a",
        "only request belongs to Task A",
    );
    checks.same(
        app.input_value("email"),
        "beta@example.invalid",
        "Task A late result never clears Task B draft",
    );
    checks.finish("4123_pending_cancel")
}

#[test]
fn collab_share_failed_invite_retries_on_same_item() -> Result<(), String> {
    let mut checks = Checks::new();
    let mut app = ShareState::new();
    app.open("note", "note-1", "Share Note");
    app.set_input("email", "gamma@example.invalid");
    app.set_input("role", "viewer");
    app.click_add();
    checks.same(app.posts.len(), 1, "invitation to Gamma is in flight");
    app.resolve_post(0, false, "Invitation failed");
    checks.same(
        app.input_value("email"),
        "gamma@example.invalid",
        "failed invitation keeps recipient for retry",
    );
    checks.same(app.input_value("role"), "viewer", "failed invitation keeps role");
    checks.ok(
        app.error_text.contains("Invitation failed"),
        "failure is reported on its original item",
    );
    checks.same(app.error_display.as_str(), "block", "failure status is visible");
    app.click_add();
    checks.same(app.posts.len(), 2, "retrying sends a second invitation");
    checks.ok(
        app.posts[1].body.resource_id == "note-1"
            && app.posts[1].body.grantee_id == "gamma@example.invalid"
            && app.posts[1].body.role == "viewer",
        "retry uses preserved draft on the same item",
    );
    app.resolve_post(1, true, "");
    checks.same(app.input_value("email"), "", "successful retry clears recipient");
    checks.finish("4123_failed_retry")
}

#[test]
fn collab_share_reset_source_contracts() -> Result<(), String> {
    let mut checks = Checks::new();
    let source = suite("js/collab-share.js")?;
    for needle in [
        "function resetShareInputs()",
        "draftRevision += 1; err(\"\");",
        "if (key !== state.key) { state.key = key; resetShareInputs(); }",
        "if (overlay) { resetShareInputs(); overlay.classList.remove(\"gbs-open\"); }",
        "if (draftRevision === submitted.revision && input.value.trim() === submitted.email)",
        "if (!isCurrent(submitted)) return;",
    ] {
        checks.contains(&source, needle, "collab-share reset contract");
    }
    checks.finish("4123_source")
}
