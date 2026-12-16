use crate::common;
use crate::people_history_model as engine;
use crate::people_history_view as view;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn contact() -> Value {
    json!({
        "id": "c-alex", "firstName": "Alex", "lastName": "Rivera",
        "email": "alex@example.com", "company": "South",
        "duplicateIds": ["c-alex-old"],
        "customFields": {
            "memberships": [
                {"id": "m-north", "person_id": "c-alex", "organization_name": "North", "role": "Analyst", "valid_from": "2020-01-01", "valid_to": "2022-06-30"},
                {"id": "m-south", "person_id": "c-alex", "organization_name": "South", "role": "Manager", "valid_from": "2022-06-01"},
                {"id": "m-east", "person_id": "c-alex", "organization_name": "East", "role": "Advisor", "valid_from": "2024-01-01", "valid_to": "2024-12-31"},
                {"id": "m-namesake", "person_id": "c-namesake", "organization_name": "Rival", "role": "Spy", "valid_from": "2020-01-01"},
                {"id": "m-hr", "person_id": "c-alex", "organization_name": "North", "role": "HR private", "restricted": true}
            ]
        }
    })
}

fn records() -> Value {
    json!({
        "xrm": [
            {"id": "a1", "contact_id": "c-alex", "created_at": "2021-03-01T10:00:00Z", "activity_type": "meeting", "subject": "Kickoff", "organization_name": "North", "role": "Analyst", "status": "completed", "source_url": "/#xrm/contacts/c-alex"},
            {"id": "a1", "contact_id": "c-alex", "created_at": "2021-03-01T10:00:00Z", "activity_type": "meeting", "subject": "Kickoff", "organization_name": "North", "role": "Analyst", "status": "completed"},
            {"id": "a2", "contact_id": "c-alex", "created_at": "2026-12-10T10:00:00Z", "activity_type": "follow_up", "subject": "Renewal follow-up", "due_date": "2027-01-15T10:00:00Z", "organization_name": "North", "role": "Analyst", "status": "pending"},
            {"id": "m1", "contact_id": "c-alex", "created_at": "2023-05-01T10:00:00Z", "mirror_key": "mirror-1", "activity_type": "meeting", "subject": "Planning", "organization_name": "North", "status": "completed", "source_url": "/#xrm/contacts/c-alex"},
            {"id": "a5", "contact_id": "c-alex", "created_at": "2022-06-15T10:00:00Z", "subject": "Handover", "status": "completed"},
            {"id": "a4", "contact_id": "c-alex", "created_at": "2021-05-01T10:00:00Z", "subject": "Annual review", "status": "completed", "custom_fields": {"salary": 99999}},
            {"id": "a3", "contact_id": "c-alex", "subject": "Undated note", "status": "completed"},
            {"id": "n1", "contact_id": "c-namesake", "created_at": "2023-06-01T10:00:00Z", "subject": "Namesake secret", "email": "alex@example.com"},
            {"id": "u1", "contact_email": "alex@example.com", "created_at": "2023-07-01T10:00:00Z", "subject": "Mailbox only"}
        ],
        "tickets": [
            {"id": "t1", "requester_id": "c-alex", "ticket_number": "T-1", "subject": "Login fails", "created_at": "2022-09-01T10:00:00Z", "status": "resolved"},
            {"id": "t2", "requester_id": "c-alex", "ticket_number": "T-2", "subject": "Data export", "created_at": "2025-02-01T10:00:00Z", "due_date": "2027-02-15T10:00:00Z", "status": "open"},
            {"id": "t9", "requester_email": "alex@example.com", "requester_name": "Alex Rivera", "subject": "Namesake case", "created_at": "2024-01-01T10:00:00Z", "status": "open"}
        ],
        "calendar": [
            {"event_contact": {"contact_id": "c-alex", "role": "attendee", "response_status": "accepted"},
             "event": {"id": "e1", "title": "Quarterly review", "start_time": "2024-02-10T10:00:00Z", "end_time": "2024-02-10T11:00:00Z"}},
            {"event_contact": {"contact_id": "c-namesake", "role": "attendee", "response_status": "accepted"},
             "event": {"id": "e9", "title": "Namesake meeting", "start_time": "2024-02-11T10:00:00Z"}}
        ],
        "marketing": [
            {"id": "touch-1", "sequence": 1, "contact_id": "c-alex", "occurred_at": "2023-05-01T10:00:00Z", "kind": "open", "mirror_key": "mirror-1", "organization_name": "South", "status": "opened"}
        ]
    })
}

fn entry<'a>(history: &'a engine::History, origin: &str, id: &str) -> &'a engine::Entry {
    let key = format!("{origin}/{id}");
    match history.entries.iter().find(|item| item.key == key) {
        Some(item) => item,
        None => {
            assert!(false, "missing entry {key}");
            &history.entries[0]
        }
    }
}

fn subjects(mut entries: Vec<engine::Entry>) -> String {
    entries.sort_by(|a, b| a.subject.cmp(&b.subject));
    entries.iter().map(|item| item.subject.clone()).collect::<Vec<_>>().join("|")
}

fn static_history_contract() {
    let ttl = common::read("botlib/locales/en/contacts.ftl");
    assert!(ttl.contains("people-history-title"));
    for locale in common::LOCALES {
        let source = common::read(&format!("botlib/locales/{locale}/contacts.ftl"));
        let map = common::catalog_map(&source);
        for name in view::HISTORY_KEYS {
            match map.get(name) {
                Some(value) if !value.trim().is_empty() => {}
                _ => assert!(false, "{locale} missing {name}"),
            }
        }
    }
    let pt = common::read("botlib/locales/pt-BR/contacts.ftl");
    assert!(pt.contains("Histórico de relacionamento"));
    assert!(pt.contains("Compromisso aberto"));
    let css = common::strip_css_comments(&common::suite("people/people-history.css"));
    for needle in [
        "min-height: 44px",
        ":focus-visible",
        "@media (max-width: 550px)",
        "@media (max-width: 390px)",
        "overflow-wrap: anywhere",
        "overflow-x: hidden",
    ] {
        assert!(css.contains(needle), "people-history.css missing {needle}");
    }
    assert!(!common::matches(&css, r"#[0-9a-fA-F]{3,8}\b"));
}

#[test]
fn relationship_history_4114() {
    let contact = contact();
    let records = records();
    let history = engine::build_history(&contact, &records, &json!({}));

    assert_eq!(history.entries.len(), 9, "nine authoritative events");
    let mut dates: Vec<i64> = history.entries.iter().filter_map(|item| item.at).collect();
    let mut sorted = dates.clone();
    sorted.sort();
    assert_eq!(dates, sorted);
    dates.clear();
    assert_eq!(
        history.entries.last().map(|item| item.key.as_str()),
        Some("xrm/a3")
    );
    assert_eq!(entry(&history, "xrm", "a1").organization_name, "North");
    assert_eq!(entry(&history, "xrm", "a1").role_name, "Analyst");
    assert_eq!(entry(&history, "tickets", "t1").organization_name, "South");
    assert_eq!(entry(&history, "tickets", "t1").role_name, "Manager");
    assert!(!entry(&history, "xrm", "a1").organization_name.contains("South"));

    let handover = entry(&history, "xrm", "a5");
    assert_eq!(handover.relation_code, "concurrent");
    assert!(handover.role_name.contains("Analyst") && handover.role_name.contains("Manager"));
    let undated = entry(&history, "xrm", "a3");
    assert!(undated.at.is_none());
    assert!(view::role_line(undated).contains("undated"));
    assert!(view::role_line(undated).contains("Role not applied"));
    let no_role = engine::Entry {
        at: common::parse_iso_ms("2021-01-01"),
        role_name: String::new(),
        organization_name: String::new(),
        relation_code: "none".to_string(),
        ..engine::Entry::default()
    };
    assert!(view::role_line(&no_role).contains("No role recorded"));
    assert!(view::role_line(&no_role).contains("Organization not recorded"));

    assert!(!history.entries.iter().any(|item| item.subject.contains("Namesake")));
    assert_eq!(history.unlinked, 4);
    assert_eq!(history.collapsed, 2);
    let planning = entry(&history, "xrm", "m1");
    assert_eq!(history.entries.iter().filter(|item| item.subject == "Planning").count(), 1);
    assert!(planning.conflict);
    assert_eq!(planning.mirrors.len(), 1);
    assert_eq!(history.entries.iter().filter(|item| item.subject == "Kickoff").count(), 1);

    let latest = match &history.latest {
        Some(item) => item,
        None => {
            assert!(false, "latest exists");
            return;
        }
    };
    assert_eq!(latest.subject, "Quarterly review");
    let next = match &history.next {
        Some(item) => item,
        None => {
            assert!(false, "next exists");
            return;
        }
    };
    assert_eq!(next.subject, "Renewal follow-up");
    assert_eq!(next.organization_name, "North");
    assert_eq!(next.source_url, "/#xrm/contacts/c-alex?activity=a2");
    let (summary_latest, summary_next) = view::summary_for(&history);
    assert!(summary_latest.contains("Quarterly review"));
    assert!(summary_next.contains("Renewal follow-up"));

    assert_eq!(
        subjects(engine::filter_entries(&history.entries, "North", "all", false)),
        subjects(vec![
            json_entry("Annual review"), json_entry("Kickoff"),
            json_entry("Planning"), json_entry("Renewal follow-up"),
        ])
    );
    assert_eq!(
        subjects(engine::filter_entries(&history.entries, "all", "tickets", false)),
        subjects(vec![json_entry("Data export"), json_entry("Login fails")])
    );
    assert_eq!(
        subjects(engine::filter_entries(&history.entries, "all", "all", true)),
        subjects(vec![json_entry("Data export"), json_entry("Renewal follow-up")])
    );
    let both = engine::filter_entries(&history.entries, "North", "all", true);
    assert_eq!(both.iter().map(|item| item.subject.as_str()).collect::<Vec<_>>().join("|"), "Renewal follow-up");

    let initial = view::render(&history, &view::default_view());
    for needle in [
        "Relationship history", "<ol class=\"people-history-list\">", "data-history-more",
        "Analyst at North", "data-history-latest=\"1\"", "aria-live=\"polite\"", "type=\"button\"",
    ] {
        assert!(initial.contains(needle), "initial missing {needle}");
    }
    let filtered = view::render(&history, &view::ViewState {
        organization: "North".to_string(),
        source: "all".to_string(),
        outstanding: true,
        shown: 6,
        expanded_id: None,
        scroll_top: 0,
    });
    assert!(filtered.contains("value=\"North\" selected"));
    assert!(filtered.contains("data-history-filter=\"outstanding\" checked"));
    assert!(!filtered.contains("data-history-more"));
    assert!(!common::matches(&initial, r"Namesake|salary|99999|custom_fields"));

    let expanded = view::render(&history, &view::ViewState {
        organization: "all".to_string(),
        source: "all".to_string(),
        outstanding: false,
        shown: 20,
        expanded_id: Some("xrm/m1".to_string()),
        scroll_top: 120,
    });
    for needle in [
        "aria-expanded=\"true\"", "Open source record", "href=\"/#xrm/contacts/c-alex\"",
        "people-history-mirror", "data-history-return",
    ] {
        assert!(expanded.contains(needle), "expanded missing {needle}");
    }
    let mut session = BTreeMap::new();
    let mut cache = BTreeMap::new();
    view::write_view(&mut session, &mut cache, "c-alex", &view::ViewState {
        organization: "North".to_string(),
        source: "tickets".to_string(),
        outstanding: true,
        shown: 12,
        expanded_id: Some("tickets/t2".to_string()),
        scroll_top: 240,
    });
    cache.clear();
    let restored = view::read_view(&session, &mut cache, "c-alex");
    assert_eq!(restored.organization, "North");
    assert_eq!(restored.source, "tickets");
    assert!(restored.outstanding);
    assert_eq!(restored.shown, 12);
    assert_eq!(restored.expanded_id.as_deref(), Some("tickets/t2"));
    assert_eq!(restored.scroll_top, 240);

    let partial = engine::build_history(&contact, &records, &json!({"tickets": "HTTP 503"}));
    assert!(partial.partial);
    assert_eq!(partial.failed, vec!["tickets".to_string()]);
    let partial_html = view::render(&partial, &view::default_view());
    for needle in ["Partial history", "Support cases", "data-history-retry", "Retry", "Login fails"] {
        assert!(partial_html.contains(needle), "partial missing {needle}");
    }
    let urls = view::source_urls("c-alex");
    assert!(urls.get("calendar").map(|url| url.contains("c-alex")) == Some(true));

    let unsafe_record = engine::normalize_record(&json!({
        "id": "x1", "contact_id": "c-alex", "subject": "Unsafe", "source_url": "javascript:alert(1)"
    }), "xrm");
    assert_eq!(unsafe_record.as_ref().map(|item| item.source_url.as_str()), Some("/#xrm/contacts/c-alex?activity=x1"));
    let relative = engine::normalize_record(&json!({
        "id": "x3", "contact_id": "c-alex", "source_url": "//evil.test/record"
    }), "xrm");
    assert_eq!(relative.as_ref().map(|item| item.source_url.as_str()), Some("/#xrm/contacts/c-alex?activity=x3"));
    let https = engine::normalize_record(&json!({
        "id": "x2", "contact_id": "c-alex", "source_url": "https://example.test/record"
    }), "xrm");
    assert_eq!(https.as_ref().map(|item| item.source_url.as_str()), Some("https://example.test/record"));

    static_history_contract();
}

fn json_entry(subject: &str) -> engine::Entry {
    engine::Entry {
        subject: subject.to_string(),
        ..engine::Entry::default()
    }
}
