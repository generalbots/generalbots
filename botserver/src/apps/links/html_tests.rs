//! Rendering contract tests — every app's relation must produce a clickable,
//! in-suite chip with the right app badge.

use super::*;
use crate::apps::links::grammar::{EntityRef, LinkKind};
use crate::apps::links::model::{LinkRow, RelatedPanel};

fn panel_for(kind: LinkKind, id: &str) -> RelatedPanel {
    let subject = EntityRef::new(LinkKind::Contact, "subject-1").expect("valid");
    let mut panel = RelatedPanel::new(&subject, "Subject");
    panel.push(LinkRow::new(kind, id, "Record title", "natural"));
    panel.finish()
}

#[test]
fn each_app_renders_a_typed_chip() {
    let cases = [
        (LinkKind::Goal, "g-1", "goals", "gb://goal/g-1"),
        (LinkKind::Task, "t-1", "tasks", "gb://task/t-1"),
        (LinkKind::Ticket, "T-9", "tickets", "gb://ticket/T-9"),
        (LinkKind::Deal, "d-1", "crm", "gb://deal/d-1"),
        (LinkKind::Document, "doc-1", "docs", "gb://document/doc-1"),
        (LinkKind::Event, "e-1", "calendar", "gb://event/e-1"),
        (LinkKind::Message, "m-1", "mail", "gb://message/m-1"),
        (LinkKind::Sheet, "s-1", "sheet", "gb://sheet/s-1"),
    ];
    for (kind, id, app, link) in cases {
        let html = render_panel(&panel_for(kind, id));
        assert!(
            html.contains(&format!("data-gb-link=\"{link}\"")),
            "{kind:?} must render {link}: {html}"
        );
        assert!(
            html.contains(&format!("data-gb-app=\"{app}\"")),
            "{kind:?} must open the {app} app: {html}"
        );
    }
}

#[test]
fn chip_carries_link_and_app_badge() {
    let html = render_panel(&panel_for(LinkKind::Goal, "g-1"));
    assert!(html.contains("data-gb-link=\"gb://goal/g-1\""));
    assert!(html.contains("data-gb-app=\"goals\""));
    assert!(html.contains("data-i18n=\"app-goals-name\""), "{html}");
    assert!(html.contains("data-gb-related-panel"));
    assert!(html.contains("data-i18n=\"links-related-title\""));
    assert!(html.contains("Record title"));
}

#[test]
fn unreadable_or_unknown_subject_renders_an_empty_state() {
    let reference = EntityRef::new(LinkKind::Ticket, "T-404").expect("valid");
    let panel = RelatedPanel::unavailable(&reference);
    let html = render_panel(&panel);
    assert!(html.contains("data-i18n=\"links-related-empty\""));
    assert!(!html.contains("data-gb-link"));
}

#[test]
fn subject_title_is_never_interpolated() {
    let subject = EntityRef::new(LinkKind::Contact, "c-1").expect("valid");
    let mut panel = RelatedPanel::new(&subject, "<img src=x onerror=alert(1)>");
    panel.push(LinkRow::new(
        LinkKind::Ticket,
        "T-1",
        "\" onmouseover=\"alert(1)",
        "contact",
    ));
    let html = render_panel(&panel.finish());
    assert!(!html.contains("<img"));
    assert!(!html.contains("onmouseover=\"alert"));
    assert!(html.contains("&lt;img"));
}

#[test]
fn total_and_rows_are_stable() {
    let subject = EntityRef::new(LinkKind::Contact, "c-1").expect("valid");
    let mut panel = RelatedPanel::new(&subject, "Subject");
    panel.push(LinkRow::new(LinkKind::Goal, "g-2", "B", "owner"));
    panel.push(LinkRow::new(LinkKind::Goal, "g-1", "A", "owner"));
    let html = render_panel(&panel.finish());
    let first = html.find("gb://goal/g-1").expect("g-1 present");
    let second = html.find("gb://goal/g-2").expect("g-2 present");
    assert!(first < second);
    assert!(html.contains("data-gb-total=\"2\""));
    assert!(html.contains("gb-related-counts"));
    assert!(html.contains("data-gb-kind=\"goal\""));
    assert!(html.contains("data-i18n=\"app-goals-name\""));
}
