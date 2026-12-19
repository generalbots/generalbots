use super::common::{read_rel, Checks};
use super::invite_model::Harness;
use serde_json::json;

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let source = read_rel("botui/ui/suite/js/collab-share.js")?;
    for needle in [
        "var draftRevision = 0, refreshSeq = 0, pendingGrants = Object.create(null);",
        "function isCurrent(submitted)",
        "if (!isCurrent(submitted)) return;",
        "if (draftRevision === submitted.revision && input.value.trim() === submitted.email) {",
        "input.value = \"\";",
        "function resetShareInputs()",
        "window.GBCollabShare = { open: open, close: close, links: links };",
    ] {
        checks.check(
            source.contains(needle),
            format!("collab-share.js lost #4132 draft guard: {needle}"),
        );
    }
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    // A late success for A leaves the recipient B being typed untouched.
    {
        let mut harness = Harness::new();
        harness.open("docs", "doc-1");
        checks.check(
            harness.posts_len() == 0,
            "open starts without a pending post",
        );
        harness.invite("a@example.com", Some("editor"));
        checks.check_eq(harness.posts_len(), 1, "submitting A sends one request");
        harness.type_email("b@example.com");
        harness.push_grant("docs", "doc-1", "a@example.com", "editor");
        checks.check_eq(
            harness.post_grantee_id(0),
            Some("a@example.com"),
            "POST body carries recipient A",
        );
        harness.resolve_post(
            0,
            Ok(json!({"notification": {"in_app": "created", "email": "sent"}})),
        );
        checks.check_eq(
            harness.email_value(),
            "b@example.com".to_string(),
            "a late response for A keeps B in the field",
        );
        let list = harness.text_gbs_list();
        checks.check(
            list.contains("a@example.com"),
            format!("A's row is rendered after the response: {list}"),
        );
        checks.check_eq(
            list.matches(">a@example.com<").count(),
            1,
            "A appears exactly once",
        );
        checks.check_eq(
            harness.error_display(),
            "none".to_string(),
            "no error is shown",
        );
    }

    // An unchanged draft is still cleared when its own response arrives.
    {
        let mut harness = Harness::new();
        harness.open("docs", "doc-2");
        harness.invite("c@example.com", Some("viewer"));
        harness.push_grant("docs", "doc-2", "c@example.com", "viewer");
        harness.resolve_post(0, Ok(json!({})));
        checks.check_eq(
            harness.email_value(),
            String::new(),
            "an untouched draft is cleared by its own response",
        );
        checks.check(
            harness.text_gbs_list().contains("c@example.com"),
            "C's row is rendered",
        );
    }

    // A role change after submitting A still keeps B.
    {
        let mut harness = Harness::new();
        harness.open("docs", "doc-3");
        harness.invite("d@example.com", Some("editor"));
        harness.type_email("e@example.com");
        harness.touch_role("commenter");
        harness.resolve_post(0, Ok(json!({})));
        checks.check_eq(
            harness.email_value(),
            "e@example.com".to_string(),
            "a role change keeps the next recipient",
        );
    }

    // A failure for A must not erase B.
    {
        let mut harness = Harness::new();
        harness.open("docs", "doc-4");
        harness.invite("f@example.com", Some("editor"));
        harness.type_email("g@example.com");
        harness.resolve_post(0, Err("Invitation failed".to_string()));
        checks.check_eq(
            harness.email_value(),
            "g@example.com".to_string(),
            "an error for A keeps B in the field",
        );
        checks.check(
            harness.text_gbs_error().contains("Invitation failed"),
            format!("A's error is still reported: {}", harness.text_gbs_error()),
        );
    }

    // Reopening the dialog on another item makes A's response stale.
    {
        let mut harness = Harness::new();
        harness.open("docs", "doc-5");
        harness.invite("h@example.com", Some("editor"));
        harness.open("docs", "doc-6");
        harness.type_email("i@example.com");
        let before = harness.text_gbs_list();
        harness.push_grant("docs", "doc-5", "h@example.com", "editor");
        harness.resolve_post(0, Ok(json!({})));
        checks.check_eq(
            harness.email_value(),
            "i@example.com".to_string(),
            "a response for the previous dialog keeps the new draft",
        );
        checks.check_eq(
            harness.text_gbs_list(),
            before,
            "the previous dialog's result does not replace the new list",
        );
    }

    checks.finish("issue_4132_invite_draft")
}

#[cfg(test)]
#[test]
fn issue_4132_invite_draft() -> Result<(), String> {
    check()
}
