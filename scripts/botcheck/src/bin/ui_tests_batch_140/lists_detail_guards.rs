//! Static source guards for `issue_4185_lists_detail_offline.js`.

use super::support::{read, require_match, require_text, suite};

#[test]
fn lists_detail_static_guards_and_english_catalog_keys() {
    let html = suite("lists/lists.html");
    let detail = suite("lists/modules/10_lists_detail.js");
    let css = suite("lists/lists-membership.css");
    let js = suite("lists/lists.js");

    require_text(&html, "id=\"lists-detail\"", "lists.html ships detail region");
    require_text(&html, "id=\"list-form-status\"", "lists.html ships inline form status");
    require_text(&html, "aria-modal=\"true\"", "list modals declare dialog semantics");
    require_text(&html, "modules/10_lists_detail.js", "lists.html loads detail module");
    require_text(
        &html,
        "modules/06b_members_fallback.js",
        "lists.html loads members fallback before membership",
    );
    require_text(&detail, "describeRule", "detail module renders the rule");
    require_text(&detail, "data-detail-action", "detail module renders actions");
    require_text(&css, ".lists-detail", "detail panel styles");
    require_match(&css, r"@media \(max-width: 720px\)", "detail panel responsive styles");
    require_text(&css, ".list-card.is-selected", "selected card has visible state");
    require_text(&js, "list-form-status", "lists.js wires inline form feedback");
    require_text(&js, "lists-import-complete", "lists.js wires import feedback");

    let en = read("botlib/locales/en/suite-apps-extra.ftl");
    for key in [
        "lists-detail-title",
        "lists-create-title",
        "lists-edit-title",
        "lists-save-changes",
        "lists-rule-label",
        "lists-member-count",
    ] {
        require_text(&en, &format!("\n{key} = "), "English catalog defines key");
    }
}
