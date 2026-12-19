//! Impact-card fixtures and tests (child of `issue3614.rs`).

use super::*;
use crate::apps_ui::batch_33::batch_common::common::read_suite;

fn fixtures() -> (Vec<Row>, TemplateDef, Proposed, Vec<String>) {
    let rows = vec![
        Row {
            campaign_id: "c1".to_string(),
            name: "Launch A".to_string(),
            channel: "email".to_string(),
            status: "scheduled".to_string(),
            pinned_subject: Some("Hi {{contact.name}}".to_string()),
            pinned_body: Some("Pinned {{contact.name}} at {{company}}".to_string()),
            pinned_version: Some("v-aaaa".to_string()),
            approval: Some("approved".to_string()),
        },
        Row {
            campaign_id: "c2".to_string(),
            name: "Launch B".to_string(),
            channel: "email".to_string(),
            status: "scheduled".to_string(),
            pinned_subject: Some("Hi {{contact.name}}".to_string()),
            pinned_body: Some("Pinned {{contact.name}} at {{company}}".to_string()),
            pinned_version: Some("v-aaaa".to_string()),
            approval: None,
        },
        Row {
            campaign_id: "c3".to_string(),
            name: "Follow up".to_string(),
            channel: "email".to_string(),
            status: "running".to_string(),
            pinned_subject: Some("Older subject".to_string()),
            pinned_body: Some("Older {{contact.name}}".to_string()),
            pinned_version: Some("v-bbbb".to_string()),
            approval: None,
        },
        Row {
            campaign_id: "c4".to_string(),
            name: "Untracked draft".to_string(),
            channel: "whatsapp".to_string(),
            status: "draft".to_string(),
            pinned_subject: None,
            pinned_body: None,
            pinned_version: None,
            approval: None,
        },
    ];
    let template = TemplateDef {
        subject: "Live {{contact.name}}".to_string(),
        body: "Live body for {{contact.name}}".to_string(),
        approved: true,
    };
    let proposed = Proposed {
        channel: "email".to_string(),
        subject: "Hi {{contact.email}}".to_string(),
        body: "New body {{contact.email}} {{promo.code}}".to_string(),
    };
    let variables = vec![
        "contact.name".to_string(),
        "contact.email".to_string(),
        "company".to_string(),
        "bot.name".to_string(),
        "user.name".to_string(),
    ];
    (rows, template, proposed, variables)
}

#[test]
fn preview_groups_by_state_and_pinned_version_with_diff_and_flags() {
    let (rows, template, proposed, variables) = fixtures();
    let mut card = open_preview(rows, &template, &proposed, &variables);
    assert_eq!(card.display, "flex", "the impact card opens");
    assert_eq!(card.groups.len(), 3, "groups are by delivery state");
    assert_eq!(card.versions(), 3, "scheduled share a version; running and draft get their own");
    assert_eq!(card.columns.len(), 6, "each version renders old and proposed columns");

    let text = card.text();
    assert!(text.contains("Pinned content v-aaaa") && text.contains("Pinned content v-bbbb"));
    assert!(text.contains("No pinned content"));
    assert!(text.contains("Launch A") && text.contains("Launch B") && text.contains("Follow up"));
    let old_column = &card.columns[0].html;
    let proposed_column = &card.columns[1].html;
    assert!(old_column.contains("John Doe") && old_column.contains("Acme Corp"));
    assert!(proposed_column.contains("john@example.com"));
    assert!(
        card.columns
            .iter()
            .any(|column| column.html.contains("data-token=\"promo.code\"")),
        "an unmapped token is highlighted in the proposed rendering"
    );
    assert!(text.contains("Changed variables:") && text.contains("contact.email"));
    assert!(text.contains("Unmapped variables: promo.code"));
    assert!(text.contains("Approval is not renewed"));
    assert!(text.contains("Approved"));
    assert!(text.contains("Currently sends") && text.contains("Proposed"));
    assert!(text.contains("Preview only — nothing is sent or enqueued."));
    assert!(text.contains("They keep their pinned content unless you re-pin them."));
    assert_eq!(card.confirm_text, "Save and re-pin 4 message(s)");

    card.confirm();
    assert_eq!(card.resolution, Some(true), "confirm resolves true");
    assert_eq!(card.display, "none", "the card closes after confirming");
    let (rows, template, proposed, variables) = fixtures();
    let mut again = open_preview(rows, &template, &proposed, &variables);
    again.cancel();
    assert_eq!(again.resolution, Some(false), "cancel keeps editing");
}

#[test]
fn campaign_return_link_keeps_editor_open_and_hands_back_campaign() {
    let (rows, template, proposed, variables) = fixtures();
    let mut card = open_preview(rows, &template, &proposed, &variables);
    assert_eq!(card.back_buttons.len(), 4, "every affected campaign offers a return link");
    assert_eq!(card.back_buttons[0].text, "Back to campaign");
    assert_eq!(card.back_buttons[0].campaign_id, "c1", "the link names its campaign");
    assert_eq!(
        card.back_buttons[0].pinned_version.as_deref(),
        Some("v-aaaa"),
        "the link carries the pinned template revision"
    );
    card.click_back(0);
    assert_eq!(
        card.resolution,
        Some(false),
        "return keeps the editor open instead of re-pinning"
    );
    assert_eq!(card.returned_campaign.as_deref(), Some("c1"));
    assert_eq!(card.display, "none", "the impact card closes after returning");
}

#[test]
fn preview_source_never_enqueues_and_preview_renderer_matches_fixture() {
    let source = read_suite("templates/templates-impact.js");
    for needle in [
        "fetch(",
        "XMLHttpRequest",
        "sendBeacon",
        "navigator.send",
        "apiFetch",
        "/send",
        "/publish",
        "WebSocket",
    ] {
        assert!(!source.contains(needle), "the preview source has no {needle} call");
    }
    let preview = read_suite("templates/templates-editor-preview.js");
    for needle in ["John Doe", "john@example.com", "Acme Corp", "data-token=", "tpl-missing"] {
        assert!(preview.contains(needle), "preview renderer lost {needle}");
    }
}
