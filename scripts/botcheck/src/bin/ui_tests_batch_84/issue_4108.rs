#[path = "timeline_model.rs"]
mod timeline_model;
use timeline_model::{apply_handover, build_timeline, entry_by_id, next_checkin, propose_reschedule, Entry};
use super::support::{
    locale_catalog, require_match, require_no_match, require_text, strip_css_comments, suite,
    LOCALES,
};


#[test]
fn edge_4108_hr_timeline_is_shared_and_date_aware() {
    let html = suite("hr/hr.html");
    let css = strip_css_comments(&suite("hr/hr-timeline.css"));
    let model = suite("hr/modules/08_timeline.js");
    let view = suite("hr/modules/08_timeline_view.js");

    require_text(&html, "id=\"panel-timeline\"", "timeline panel exists");
    require_match(
        &html,
        r#"id="panel-timeline"[^>]*aria-labelledby="hr-timeline-heading""#,
        "timeline panel is labelled",
    );
    require_match(
        &html,
        r#"data-tab="timeline"[^>]*data-i18n="hr-timeline-tab""#,
        "timeline tab is localized",
    );
    require_match(
        &html,
        r#"id="timelineStatus"[^>]*role="status" aria-live="polite""#,
        "timeline status announces changes",
    );
    require_match(
        &html,
        r#"data-timeline-view="manager"[^>]*aria-pressed="false""#,
        "manager view toggle exists",
    );
    require_text(&html, "/suite/hr/modules/08_timeline.js", "timeline module is loaded");
    require_text(&html, "/suite/hr/hr-timeline.css", "timeline stylesheet is loaded");

    require_text(&css, "min-height: 44px", "timeline keeps 44px targets");
    require_text(&css, "@media (max-width: 700px)", "tablet breakpoint exists");
    require_text(&css, "@media (max-width: 430px)", "phone breakpoint exists");
    require_text(&css, "min-width: 0", "timeline columns may shrink");
    require_text(&css, "overflow-wrap", "long labels wrap");
    require_match(
        &css,
        r"(?s)#panel-timeline \.section-header \{[^}]*flex-wrap: wrap",
        "timeline header wraps",
    );
    require_no_match(&css, r"#[0-9a-fA-F]{3,6}\b", "no ad-hoc colours");
    require_no_match(&css, r"rgba?\(", "no ad-hoc rgb colours");
    require_no_match(&css, r"!important", "no important overrides");

    require_text(&model, "function buildTimeline", "timeline model exported");
    require_text(&model, "function proposeReschedule", "reschedule model exported");
    require_text(&model, "function applyHandover", "handover model exported");
    require_text(&model, "function nextCheckin", "next check-in model exported");
    require_text(&model, "function filterEntries", "timeline filters exist");
    require_text(&view, "function openEvidence", "timeline view opens linked evidence tabs");
    require_text(&view, "timelineState", "timeline view exposes state");
    require_text(&view, "data-milestone", "timeline rows carry milestone ids");
    require_text(&view, "data-evidence-tab", "evidence exposes linked tab");
    require_text(&view, "hr-timeline-group", "manager groups are rendered");

    let holidays = vec!["2026-07-31".to_string()];
    let entries = build_timeline("2026-07-20", &holidays);
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id).collect();
    assert_eq!(
        ids,
        vec!["m-src", "m-week", "m-30", "m-review", "m-90"],
        "one chronological list from start date through first review"
    );
    let labels: Vec<&str> = entries.iter().map(|entry| entry.label).collect();
    assert!(!labels.contains(&"Private remark"), "private remarks stay out");
    assert!(!labels.contains(&"Recruiting history"), "recruiting history stays out");

    let week = entry_by_id(&entries, "m-week").unwrap_or(&entries[0]);
    assert_eq!(week.status, "completed");
    assert_eq!(week.due_iso, "2026-07-08");
    assert_eq!(week.evidence_label, "Onboarding 101");
    assert_eq!(week.evidence_tab, "training");
    assert_eq!(week.completed_owner_name, "Ana Manager");

    let thirty = entry_by_id(&entries, "m-30").unwrap_or(&entries[0]);
    assert_eq!(thirty.due_iso, "2026-08-03");
    assert_eq!(thirty.status, "unassigned");

    let review = entry_by_id(&entries, "m-review").unwrap_or(&entries[0]);
    assert_eq!(review.due_iso, "2026-08-20");
    assert!(review.fixed);
    assert_eq!(review.status, "upcoming");

    let ninety = entry_by_id(&entries, "m-90").unwrap_or(&entries[0]);
    assert_eq!(ninety.status, "waiting");
    assert_eq!(ninety.dependency_label, "30-day check-in");

    let source = entry_by_id(&entries, "m-src").unwrap_or(&entries[0]);
    assert!(!source.completed);
    assert!(source.source_unavailable);
    assert_eq!(source.status, "source_unavailable");

    let next = match next_checkin(&entries, "2026-07-20") {
        Some(entry) => entry,
        None => {
            assert!(false, "a future assigned check-in exists");
            &entries[0]
        }
    };
    assert_eq!(next.id, "m-review");
    assert_eq!(next.owner_name, "Ana Manager");

    let moved = propose_reschedule(&entries, "2026-08-01", "2026-07-20", &holidays);
    let moved_week = entry_by_id(&moved, "m-week").unwrap_or(&moved[0]);
    assert!(moved_week.proposed_due_iso.is_none(), "completed milestone is not moved");
    let moved_review = entry_by_id(&moved, "m-review").unwrap_or(&moved[0]);
    assert!(moved_review.proposed_due_iso.is_none(), "fixed appointment is not moved");
    let moved_source = entry_by_id(&moved, "m-src").unwrap_or(&moved[0]);
    assert!(moved_source.proposed_due_iso.is_none(), "past milestone is not moved");
    let moved_thirty = entry_by_id(&moved, "m-30").unwrap_or(&moved[0]);
    assert_eq!(moved_thirty.proposed_due_iso.as_deref(), Some("2026-08-31"));
    assert_eq!(moved_thirty.due_iso, "2026-08-03", "committed due date is unchanged");
    let moved_ninety = entry_by_id(&moved, "m-90").unwrap_or(&moved[0]);
    assert_eq!(moved_ninety.proposed_due_iso.as_deref(), Some("2026-10-30"));

    let past = propose_reschedule(&entries, "2026-05-01", "2026-07-20", &[]);
    for entry in &past {
        if let Some(proposed) = &entry.proposed_due_iso {
            assert!(proposed.as_str() >= "2026-07-20", "no proposal may land in the past");
        }
    }

    let handed = apply_handover(&entries, "Bia Next");
    let handed_week = entry_by_id(&handed, "m-week").unwrap_or(&handed[0]);
    assert_eq!(handed_week.owner_name, "Ana Manager");
    assert_eq!(handed_week.completed_owner_name, "Ana Manager");
    let handed_ninety = entry_by_id(&handed, "m-90").unwrap_or(&handed[0]);
    assert_eq!(handed_ninety.owner_name, "Bia Next");
    assert_eq!(handed_ninety.previous_owner_name, "Ana Manager");
    let handed_thirty = entry_by_id(&handed, "m-30").unwrap_or(&handed[0]);
    assert_eq!(handed_thirty.owner_name, "Bia Next");

    let employee_entries: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.employee_id == "e1")
        .collect();
    assert_eq!(employee_entries.len(), 4, "employee filter keeps four rows");
    let none: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.employee_id == "e1" && entry.department == "sales")
        .collect();
    assert!(none.is_empty(), "department filter can yield no rows");

    let keys = [
        "hr-timeline-tab", "hr-timeline-title", "hr-timeline-view", "hr-timeline-view-employee",
        "hr-timeline-view-manager", "hr-timeline-employee-label", "hr-timeline-dept-label",
        "hr-timeline-owner-filter", "hr-timeline-all", "hr-timeline-private-note",
        "hr-timeline-empty", "hr-timeline-unavailable", "hr-timeline-derived",
        "hr-timeline-announce", "hr-timeline-overdue", "hr-timeline-due-soon",
        "hr-timeline-unassigned", "hr-timeline-upcoming", "hr-timeline-completed",
        "hr-timeline-waiting", "hr-timeline-source-unavailable", "hr-timeline-due",
        "hr-timeline-dependency", "hr-timeline-completed-by", "hr-timeline-previous-owner",
        "hr-timeline-evidence", "hr-timeline-evidence-missing", "hr-timeline-next-checkin",
        "hr-timeline-next-none", "hr-timeline-proposed", "hr-timeline-milestone-first-week",
        "hr-timeline-milestone-thirty-day", "hr-timeline-milestone-ninety-day",
        "hr-timeline-milestone-review",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "hr-timeline.ftl");
        for key in keys {
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*=\s*.+"),
                &format!("{locale} carries {key}"),
            );
        }
        require_no_match(&catalog, r"auto-[a-z]", &format!("{locale} has no auto-* keys"));
    }
    let en = locale_catalog("en", "hr-timeline.ftl");
    let pt = locale_catalog("pt-BR", "hr-timeline.ftl");
    let en_line = en
        .lines()
        .find(|line| line.starts_with("hr-timeline-derived ="))
        .unwrap_or("");
    let pt_line = pt
        .lines()
        .find(|line| line.starts_with("hr-timeline-derived ="))
        .unwrap_or("");
    assert_ne!(pt_line, en_line, "pt-BR translates the derived label");
    let pt_private = pt
        .lines()
        .find(|line| line.starts_with("hr-timeline-private-note ="))
        .map(|line| line.split_once('=').map(|(_, value)| value.trim().len()).unwrap_or(0))
        .unwrap_or(0);
    assert!(pt_private >= 60, "pt-BR private note is a long label");

    for file in [
        "hr/modules/08_timeline.js",
        "hr/modules/08_timeline_view.js",
        "hr/hr-timeline.css",
    ] {
        let source = suite(file);
        assert!(
            source.lines().count() < 450,
            "{file} must stay within the 450-line budget"
        );
    }
}
