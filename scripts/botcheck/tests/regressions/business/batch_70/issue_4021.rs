use super::social_model::SocialApp;
use super::support::{suite, Checks};
use serde_json::Value;
use std::collections::BTreeMap;

fn field(value: &Option<Value>, key: &str) -> String {
    match value {
        Some(Value::Object(map)) => match map.get(key).and_then(Value::as_str) {
            Some(text) => text.to_string(),
            None => String::new(),
        },
        _ => String::new(),
    }
}

fn submit_alpha(app: &mut SocialApp, checks: &mut Checks) {
    app.text("Alpha");
    app.publish();
    app.publish();
    let expected = BTreeMap::from([
        ("content".to_string(), "Alpha".to_string()),
        ("visibility".to_string(), "community".to_string()),
        ("community_id".to_string(), "A".to_string()),
    ]);
    checks.check(
        app.requests.len() == 1 && app.requests.first() == Some(&expected),
        "submit A posts one Alpha community body",
    );
}

fn switching_destinations(ok: bool) {
    let mut checks = Checks::new();
    let mut app = SocialApp::boot(BTreeMap::new());
    submit_alpha(&mut app, &mut checks);
    app.destination("B");
    app.audience("organization");
    app.text("Beta");
    app.focus("Audience");
    app.finish(0, ok);
    checks.check(app.current == "B", "destination stays on B");
    checks.check(app.content == "Beta", "typed Beta draft stays in the editor");
    checks.check(app.audience == "organization", "audience stays organization");
    checks.check(app.active_element == "Audience", "focus is untouched");
    checks.check(app.status.is_empty(), "status stays empty");
    checks.check(app.feed_refresh_count() == 0, "no feed refresh");
    let draft_a = app.draft_value("A");
    checks.check(
        field(&draft_a, "text") == if ok { "" } else { "Alpha" },
        format!("A draft after publish ok={ok}"),
    );
    let draft_b = app.draft_value("B");
    checks.check(field(&draft_b, "text") == "Beta", "B draft text persisted");
    checks.check(
        field(&draft_b, "audience") == "organization",
        "B draft audience persisted",
    );

    let mut reopened = SocialApp::boot(app.storage.clone());
    checks.check(
        reopened.content == if ok { "" } else { "Alpha" },
        format!("reopened A starts with the expected draft ok={ok}"),
    );
    reopened.destination("B");
    checks.check(reopened.content == "Beta", "reopened B draft restores");
    checks.check(reopened.audience == "organization", "reopened B audience restores");
    checks.finish("4021_social_switching_destinations");
}

#[test]
fn social_newer_draft_in_same_community() {
    for ok in [true, false] {
        let mut checks = Checks::new();
        let mut app = SocialApp::boot(BTreeMap::new());
        submit_alpha(&mut app, &mut checks);
        let submitted = field(&app.draft_value("A"), "revision");
        app.text("Second draft");
        app.text("Alpha");
        let newer = field(&app.draft_value("A"), "revision");
        checks.check(
            submitted != newer,
            "returning to the same text still creates a newer revision",
        );
        app.focus("other");
        app.finish(0, ok);
        checks.check(app.content == "Alpha", "newer Alpha content stays");
        checks.check(
            field(&app.draft_value("A"), "revision") == newer,
            "newer draft revision stays stored",
        );
        checks.check(app.status.is_empty(), "stale acknowledgement is silent");
        checks.check(app.active_element == "other", "focus stays on other control");
        checks.check(app.feed_refresh_count() == 0, "stale acknowledgement does not refresh feed");
        checks.finish("4021_social_newer_draft");
    }
}

#[test]
fn social_current_acknowledgement_and_feed_guard() {
    let mut checks = Checks::new();
    let mut app = SocialApp::boot(BTreeMap::new());
    submit_alpha(&mut app, &mut checks);
    app.finish(0, true);
    checks.check(app.content.is_empty(), "current success clears editor");
    checks.check(app.status == "Published.", "current success announces Published.");
    checks.check(app.draft_value("A").is_none(), "current success removes stored draft");
    checks.check(
        app.feed_refresh_count() == 1,
        "current success refreshes feed once",
    );
    checks.check(
        app.feed_guard_value(0),
        "feed guard allows the refresh while still on the cleared draft",
    );
    app.destination("B");
    checks.check(
        !app.feed_guard_value(0),
        "switching destination disables the stale feed guard",
    );
    app.run_timers();
    checks.check(app.scrolls.is_empty(), "stale scroll timer does not scroll");
    checks.finish("4021_social_current_ack");
}

#[test]
fn social_switching_destinations_success_and_failure() {
    switching_destinations(true);
    switching_destinations(false);
}

#[test]
fn social_publish_race_source_contracts() {
    let mut checks = Checks::new();
    let source = suite("social/social-inline.js");
    for needle in [
        "var DRAFT_PREFIX = \"gb-social-draft:\";",
        "var ownsDraft = function () {",
        "if (readDraft(destination).revision !== sent.revision) {\n          recordReceipt(destination, destinationName, true);\n          return;\n        }",
        "if (!ownsDraft()) {",
        "var stillOnFeed = function () {",
        "window.showFeed(stillOnFeed);",
    ] {
        checks.contains(&source, needle, "social publish race guard");
    }
    checks.matches(
        &source,
        r#"communitySelect\.addEventListener\(\"change\", function \(\) \{"#,
        "destination switch keeps drafts per community",
    );
    checks.finish("4021_social_source");
}
