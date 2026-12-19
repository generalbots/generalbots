#[path = "history_model.rs"]
mod history_model;
#[path = "history_util.rs"]
mod history_util;
use history_model::{build_history, Event};
use history_util::{encode_id, safe_source_url, source_urls};
use serde_json::json;
use super::support::{
    locale_catalog, require_no_match, require_text, strip_css_comments, suite, LOCALES,
};

const HISTORY_KEYS: &[&str] = &[
    "people-history-title", "people-history-subtitle", "people-history-latest", "people-history-next",
    "people-history-latest-none", "people-history-next-none", "people-history-filter-organization",
    "people-history-filter-source", "people-history-filter-outstanding", "people-history-all-organizations",
    "people-history-all-sources", "people-history-role-line", "people-history-role-only",
    "people-history-org-only", "people-history-no-role", "people-history-no-org",
    "people-history-undated", "people-history-concurrent", "people-history-role-unknown-undated",
    "people-history-kind-appointment", "people-history-kind-support", "people-history-kind-activity",
    "people-history-kind-email", "people-history-status-outstanding", "people-history-status-done",
    "people-history-mirror-note", "people-history-conflict-note", "people-history-source-link",
    "people-history-inspect-aria", "people-history-return", "people-history-load-more",
    "people-history-empty", "people-history-loading", "people-history-coverage-partial",
    "people-history-coverage-retry", "people-history-coverage-unlinked", "people-history-due",
    "people-history-count", "people-history-source-xrm", "people-history-source-tickets",
    "people-history-source-calendar", "people-history-source-marketing",
];

fn role_line(relation_code: &str, at: Option<i64>, role: &str, org: &str) -> String {
    if relation_code == "concurrent" {
        let suffix = if org.is_empty() {
            String::new()
        } else {
            format!(" ({org})")
        };
        return format!("Concurrent roles: {role}{suffix}");
    }
    if at.is_none() {
        return "Role not applied to an undated event".to_string();
    }
    if !role.is_empty() && !org.is_empty() {
        return format!("{role} at {org}");
    }
    if !role.is_empty() {
        return format!("{role} (organization not recorded)");
    }
    if !org.is_empty() {
        return format!("{org} (role not recorded)");
    }
    "No role recorded · Organization not recorded".to_string()
}

fn filter_entries<'a>(
    entries: &'a [Event],
    organization: Option<&str>,
    source: Option<&str>,
    outstanding: bool,
) -> Vec<&'a Event> {
    entries
        .iter()
        .filter(|entry| {
            let org = entry.organization_name.as_str();
            if let Some(org_filter) = organization {
                if org_filter != "all" {
                    if org_filter == "__none__" {
                        if !org.is_empty() {
                            return false;
                        }
                    } else if org != org_filter {
                        return false;
                    }
                }
            }
            if let Some(source_filter) = source {
                if source_filter != "all" && entry.origin.as_str() != source_filter {
                    return false;
                }
            }
            if outstanding && !entry.outstanding {
                return false;
            }
            true
        })
        .collect()
}

#[test]
fn edge_4114_relationship_history_engine_view_and_catalogs() {
    let contact = json!({
        "id": "c-alex",
        "firstName": "Alex",
        "lastName": "Rivera",
        "email": "alex@example.com",
        "company": "South",
        "duplicateIds": ["c-alex-old"],
        "customFields": {
            "memberships": [
                { "id": "m-north", "person_id": "c-alex", "organization_name": "North", "role": "Analyst", "valid_from": "2020-01-01", "valid_to": "2022-06-30" },
                { "id": "m-south", "person_id": "c-alex", "organization_name": "South", "role": "Manager", "valid_from": "2022-06-01" },
                { "id": "m-east", "person_id": "c-alex", "organization_name": "East", "role": "Advisor", "valid_from": "2024-01-01", "valid_to": "2024-12-31" },
                { "id": "m-namesake", "person_id": "c-namesake", "organization_name": "Rival", "role": "Spy", "valid_from": "2020-01-01" },
                { "id": "m-hr", "person_id": "c-alex", "organization_name": "North", "role": "HR private", "restricted": true }
            ]
        }
    });
    let records = json!({
        "xrm": [
            { "id": "a1", "contact_id": "c-alex", "created_at": "2021-03-01T10:00:00Z", "activity_type": "meeting", "subject": "Kickoff", "organization_name": "North", "role": "Analyst", "status": "completed", "source_url": "/#xrm/contacts/c-alex" },
            { "id": "a1", "contact_id": "c-alex", "created_at": "2021-03-01T10:00:00Z", "activity_type": "meeting", "subject": "Kickoff", "organization_name": "North", "role": "Analyst", "status": "completed" },
            { "id": "a2", "contact_id": "c-alex", "created_at": "2026-12-10T10:00:00Z", "activity_type": "follow_up", "subject": "Renewal follow-up", "due_date": "2027-01-15T10:00:00Z", "organization_name": "North", "role": "Analyst", "status": "pending" },
            { "id": "m1", "contact_id": "c-alex", "created_at": "2023-05-01T10:00:00Z", "mirror_key": "mirror-1", "activity_type": "meeting", "subject": "Planning", "organization_name": "North", "status": "completed", "source_url": "/#xrm/contacts/c-alex" },
            { "id": "a5", "contact_id": "c-alex", "created_at": "2022-06-15T10:00:00Z", "subject": "Handover", "status": "completed" },
            { "id": "a4", "contact_id": "c-alex", "created_at": "2021-05-01T10:00:00Z", "subject": "Annual review", "status": "completed", "custom_fields": { "salary": 99999 } },
            { "id": "a3", "contact_id": "c-alex", "subject": "Undated note", "status": "completed" },
            { "id": "n1", "contact_id": "c-namesake", "created_at": "2023-06-01T10:00:00Z", "subject": "Namesake secret", "email": "alex@example.com" },
            { "id": "u1", "contact_email": "alex@example.com", "created_at": "2023-07-01T10:00:00Z", "subject": "Mailbox only" }
        ],
        "tickets": [
            { "id": "t1", "requester_id": "c-alex", "ticket_number": "T-1", "subject": "Login fails", "created_at": "2022-09-01T10:00:00Z", "status": "resolved" },
            { "id": "t2", "requester_id": "c-alex", "ticket_number": "T-2", "subject": "Data export", "created_at": "2025-02-01T10:00:00Z", "due_date": "2027-02-15T10:00:00Z", "status": "open" },
            { "id": "t9", "requester_email": "alex@example.com", "requester_name": "Alex Rivera", "subject": "Namesake case", "created_at": "2024-01-01T10:00:00Z", "status": "open" }
        ],
        "calendar": [
            {
                "event_contact": { "contact_id": "c-alex", "role": "attendee", "response_status": "accepted" },
                "event": { "id": "e1", "title": "Quarterly review", "start_time": "2024-02-10T10:00:00Z", "end_time": "2024-02-10T11:00:00Z" }
            },
            {
                "event_contact": { "contact_id": "c-namesake", "role": "attendee", "response_status": "accepted" },
                "event": { "id": "e9", "title": "Namesake meeting", "start_time": "2024-02-11T10:00:00Z" }
            }
        ],
        "marketing": [
            { "id": "touch-1", "sequence": 1, "contact_id": "c-alex", "occurred_at": "2023-05-01T10:00:00Z", "kind": "open", "mirror_key": "mirror-1", "organization_name": "South", "status": "opened" }
        ]
    });
    let history = build_history(&contact, &records, &json!({}));
    assert_eq!(history.entries.len(), 9, "nine authoritative events");
    let dated: Vec<i64> = history.entries.iter().filter_map(|entry| entry.at).collect();
    let mut sorted = dated.clone();
    sorted.sort_unstable();
    assert_eq!(dated, sorted, "dated entries ascend");
    assert_eq!(
        history.entries.last().map(|entry| entry.key.as_str()),
        Some("xrm/a3"),
        "undated entry is last"
    );
    let entry = |key: &str| history.entries.iter().find(|item| item.key.as_str() == key);
    let kickoff = entry("xrm/a1");
    assert!(kickoff.is_some());
    let kickoff = match kickoff {
        Some(item) => item,
        None => return,
    };
    assert_eq!(kickoff.organization_name, "North");
    assert_eq!(kickoff.origin_id, "a1");
    assert_eq!(kickoff.kind, "meeting");
    assert_eq!(kickoff.status, "completed");
    assert_eq!(kickoff.role_name, "Analyst");
    let login = entry("tickets/t1");
    assert!(login.is_some());
    let login = match login {
        Some(item) => item,
        None => return,
    };
    assert_eq!(login.organization_name, "South");
    assert_eq!(login.role_name, "Manager");

    let handover = entry("xrm/a5");
    assert!(handover.is_some());
    let handover = match handover {
        Some(item) => item,
        None => return,
    };
    assert_eq!(handover.relation_code, "concurrent");
    assert!(handover.role_name.contains("Analyst"));
    assert!(handover.role_name.contains("Manager"));
    let undated = entry("xrm/a3");
    assert!(undated.is_some());
    let undated = match undated {
        Some(item) => item,
        None => return,
    };
    assert!(undated.at.is_none());
    let undated_line = role_line(&undated.relation_code, undated.at, &undated.role_name, &undated.organization_name);
    assert!(undated_line.contains("undated"));
    assert!(undated_line.contains("Role not applied"));
    let no_role_line = role_line("none", Some(1), "", "");
    assert!(no_role_line.contains("No role recorded"));
    assert!(no_role_line.contains("Organization not recorded"));

    assert!(!history
        .entries
        .iter()
        .any(|item| item.subject.contains("Namesake")));
    assert_eq!(history.unlinked, 4, "two namesakes and two mailbox rows stay out");
    assert_eq!(history.collapsed, 2, "duplicate row and mirror collapse");
    let planning = entry("xrm/m1");
    assert!(planning.is_some());
    let planning = match planning {
        Some(item) => item,
        None => return,
    };
    assert_eq!(
        history
            .entries
            .iter()
            .filter(|item| item.subject == "Planning")
            .count(),
        1
    );
    assert!(planning.conflict, "mirror disagreement marks conflict");
    assert_eq!(planning.mirrors.len(), 1);
    assert!(planning.cross_source);
    assert_eq!(planning.mirror_count, 2);
    assert_eq!(history.conflicts, 1);
    assert_eq!(
        history
            .entries
            .iter()
            .filter(|item| item.subject == "Kickoff")
            .count(),
        1
    );
    assert!(!history
        .entries
        .iter()
        .any(|item| item.subject.contains("Namesake") || item.subject.contains("salary")));

    let latest = match &history.latest {
        Some(item) => item,
        None => {
            assert!(false, "a confirmed interaction exists");
            return;
        }
    };
    assert_eq!(latest.subject, "Quarterly review");
    let next = match &history.next {
        Some(item) => item,
        None => {
            assert!(false, "an open commitment exists");
            return;
        }
    };
    assert_eq!(next.subject, "Renewal follow-up");
    assert_eq!(next.organization_name, "North");
    assert_eq!(next.source_url, "/#xrm/contacts/c-alex?activity=a2");

    let mut north: Vec<&str> = filter_entries(&history.entries, Some("North"), Some("all"), false)
        .into_iter()
        .map(|item| item.subject.as_str())
        .collect();
    north.sort_unstable();
    let mut expected_north = vec!["Annual review", "Kickoff", "Planning", "Renewal follow-up"];
    expected_north.sort_unstable();
    assert_eq!(north, expected_north);
    let mut tickets: Vec<&str> = filter_entries(&history.entries, Some("all"), Some("tickets"), false)
        .into_iter()
        .map(|item| item.subject.as_str())
        .collect();
    tickets.sort_unstable();
    let mut expected_tickets = vec!["Data export", "Login fails"];
    expected_tickets.sort_unstable();
    assert_eq!(tickets, expected_tickets);
    let mut open: Vec<&str> = filter_entries(&history.entries, Some("all"), Some("all"), true)
        .into_iter()
        .map(|item| item.subject.as_str())
        .collect();
    open.sort_unstable();
    let mut expected_open = vec!["Data export", "Renewal follow-up"];
    expected_open.sort_unstable();
    assert_eq!(open, expected_open);
    let both = filter_entries(&history.entries, Some("North"), Some("all"), true);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].subject, "Renewal follow-up");

    let partial = build_history(&contact, &records, &json!({ "tickets": "HTTP 503" }));
    assert!(partial.partial);
    assert_eq!(partial.failed, vec!["tickets".to_string()]);
    assert!(partial.entries.iter().any(|item| item.subject == "Login fails"));
    assert_eq!(safe_source_url("javascript:alert(1)"), "");
    assert_eq!(safe_source_url("//evil.test/record"), "");
    assert_eq!(
        safe_source_url("https://example.test/record"),
        "https://example.test/record"
    );
    let urls = source_urls(&contact);
    assert!(urls.get("calendar").map(|url| url.contains(&encode_id("c-alex"))).unwrap_or(false));

    for locale in LOCALES {
        let catalog = locale_catalog(locale, "contacts.ftl");
        for key in HISTORY_KEYS {
            let rx = regex::Regex::new(&format!(r"(?m)^{key}\s*=\s*.+"))
                .map(|rx| rx.is_match(&catalog))
                .unwrap_or(false);
            assert!(rx, "{locale} is missing {key}");
        }
    }
    let en = locale_catalog("en", "contacts.ftl");
    require_text(&en, "people-history-title", "English catalog carries history title");
    let pt = locale_catalog("pt-BR", "contacts.ftl");
    require_text(&pt, "Histórico de relacionamento", "pt-BR title translated");
    require_text(&pt, "Compromisso aberto", "pt-BR open commitment translated");

    let view = suite("people/modules/people-state/06b_relationship_history_view.js");
    for token in [
        "function roleLine", "function summaryFor", "function readView", "function writeView",
        "function defaultView", "function sourceUrls", "HISTORY_KEYS", "sessionStorage",
        "Relationship history", "<ol class=\"people-history-list\">", "data-history-more",
        "data-history-latest=\"", "aria-live=\"polite\"", "data-history-filter=\"organization\"",
        "selected", "data-history-filter=\"outstanding\"", "data-history-retry",
        "data-history-return", "data-history-item", "Partial history", "Retry",
        "people-history-mirror", "Open source record", "data-history-entry", "data-history-return",
    ] {
        require_text(&view, token, "relationship history view contract");
    }
    let css = strip_css_comments(&suite("people/people-history.css"));
    for token in [
        "min-height: 44px", ":focus-visible", "@media (max-width: 550px)",
        "@media (max-width: 390px)", "overflow-wrap: anywhere", "overflow-x: hidden",
    ] {
        require_text(&css, token, "history CSS contract");
    }
    require_no_match(&css, r"#[0-9a-fA-F]{3,8}\b", "colors come from identity tokens only");
    let engine_source = suite("people/modules/people-state/06_relationship_history.js");
    for token in [
        "SOURCE_ORDER", "normalizeRecord", "dedupeEvents", "resolveRelation",
        "buildHistory", "filterEntries", "safeUrl", "OUTSTANDING", "CONFIRMED",
    ] {
        require_text(&engine_source, token, "history engine contract");
    }
}
