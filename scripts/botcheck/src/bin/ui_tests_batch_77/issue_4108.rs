use crate::common;
use crate::hr_timeline_model as timeline;
use crate::hr_timeline_view::TimelineView;
use serde_json::json;

fn employees() -> Vec<serde_json::Value> {
    vec![
        json!({"id": "e1", "name": "Nina New", "department": "engineering", "hired_at": "2026-07-01"}),
        json!({"id": "e2", "name": "Otto Old", "department": "sales", "hired_at": "2026-06-01"}),
    ]
}

fn milestones() -> Vec<serde_json::Value> {
    vec![
        json!({"id": "m-week", "employee_id": "e1", "kind": "checkin", "offset_days": 7,
            "label": "First week check-in", "owner_name": "Ana Manager", "completed": true,
            "completed_at": "2026-07-07T15:00:00Z", "completed_owner_name": "Ana Manager",
            "evidence_label": "Onboarding 101", "evidence_tab": "training"}),
        json!({"id": "m-30", "employee_id": "e1", "kind": "checkin", "offset_days": 30,
            "label": "30-day check-in"}),
        json!({"id": "m-90", "employee_id": "e1", "kind": "checkin", "offset_days": 90,
            "label": "90-day review", "owner_name": "Ana Manager", "dependency_id": "m-30"}),
        json!({"id": "m-review", "employee_id": "e1", "kind": "appointment",
            "fixed_date": "2026-08-20", "label": "First review", "owner_name": "Ana Manager"}),
        json!({"id": "m-private", "employee_id": "e1", "kind": "checkin", "offset_days": 10,
            "visibility": "private", "label": "Private remark"}),
        json!({"id": "m-recruit", "employee_id": "e1", "kind": "recruiting", "offset_days": 5,
            "label": "Recruiting history"}),
        json!({"id": "m-src", "employee_id": "e2", "kind": "training", "offset_days": 30,
            "label": "Policy course", "owner_name": "Ana Manager", "completed": true,
            "completed_at": "2026-07-01", "source_unavailable": true,
            "evidence_label": "Policy course", "evidence_tab": "training"}),
    ]
}

fn find(entries: &[timeline::Entry], id: &str) -> timeline::Entry {
    match entries.iter().find(|entry| entry.id == id) {
        Some(entry) => entry.clone(),
        None => {
            assert!(false, "missing entry {id}");
            timeline::Entry::default()
        }
    }
}

#[test]
fn hr_timeline_4108() {
    const TODAY: &str = "2026-07-20";
    let holiday_day = match common::date_to_days("2026-07-31") {
        Some(day) => day as i64,
        None => {
            assert!(false, "holiday date");
            0
        }
    };
    let holidays = vec![holiday_day];
    let entries = timeline::build_timeline(&employees(), &milestones(), TODAY, &holidays);

    let ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(
        ids,
        vec!["m-src", "m-week", "m-30", "m-review", "m-90"],
        "one chronological list from the start date through the first review"
    );

    let week = find(&entries, "m-week");
    assert_eq!(week.status, "completed");
    assert_eq!(week.due_iso, "2026-07-08");
    assert_eq!(week.evidence_label, "Onboarding 101");
    assert_eq!(week.evidence_tab, "training");
    assert_eq!(week.completed_owner_name, "Ana Manager");

    let thirty = find(&entries, "m-30");
    assert_eq!(thirty.due_iso, "2026-08-03", "holiday shifts the 30-day due date");
    assert_eq!(thirty.status, "unassigned");

    let review = find(&entries, "m-review");
    assert_eq!(review.due_iso, "2026-08-20");
    assert!(review.fixed);
    assert_eq!(review.status, "upcoming");

    let ninety = find(&entries, "m-90");
    assert_eq!(ninety.status, "waiting");
    assert_eq!(ninety.dependency_label, "30-day check-in");

    let labels: String = entries.iter().map(|entry| entry.label.clone()).collect::<Vec<_>>().join(" ");
    assert!(!labels.contains("Private remark"));
    assert!(!labels.contains("Recruiting history"));

    let source = find(&entries, "m-src");
    assert!(!source.completed);
    assert_eq!(source.status, "source_unavailable");

    let next = timeline::next_checkin(&entries, TODAY);
    match next {
        Some(item) => {
            assert_eq!(item.id, "m-review");
            assert_eq!(item.owner_name, "Ana Manager");
        }
        None => assert!(false, "expected next check-in"),
    }

    let moved = timeline::propose_reschedule(
        &entries,
        "2026-08-01",
        TODAY,
        &holidays,
    );
    assert!(find(&moved, "m-week").proposed_due_iso.is_none());
    assert!(find(&moved, "m-review").proposed_due_iso.is_none());
    assert!(find(&moved, "m-src").proposed_due_iso.is_none());
    assert_eq!(find(&moved, "m-30").proposed_due_iso.as_deref(), Some("2026-08-31"));
    assert_eq!(find(&moved, "m-90").proposed_due_iso.as_deref(), Some("2026-10-30"));
    assert_eq!(find(&moved, "m-30").due_iso, "2026-08-03");

    let past = timeline::propose_reschedule(&entries, "2026-05-01", TODAY, &[]);
    for entry in &past {
        if let Some(proposed) = &entry.proposed_due_iso {
            assert!(proposed.as_str() >= TODAY);
        }
    }

    let handed = timeline::apply_handover(&entries, "Bia Next");
    assert_eq!(find(&handed, "m-week").owner_name, "Ana Manager");
    assert_eq!(find(&handed, "m-week").completed_owner_name, "Ana Manager");
    assert_eq!(find(&handed, "m-90").owner_name, "Bia Next");
    assert_eq!(find(&handed, "m-90").previous_owner_name, "Ana Manager");
    assert_eq!(find(&handed, "m-30").owner_name, "Bia Next");

    let mut view = TimelineView::from_entries(entries.clone(), timeline::normalize_employees(&employees()), TODAY);
    assert!(view.loaded);
    assert_eq!(view.filtered().len(), 5);
    assert!(view.status_text().contains("5 commitments"));
    assert!(view.next_text().contains("First review"));
    assert_eq!(week.evidence_tab, "training");
    assert!(view.open_evidence("training", "m-week"));
    assert_eq!(view.focus_id.as_deref(), Some("m-week"));
    assert!(view.item_text("m-week").map(|text| text.contains("Completed by Ana Manager")) == Some(true));
    assert!(view.item_text("m-src").map(|text| text.contains("not confirmed")) == Some(true));

    view.filters.employee_id = "e1".to_string();
    assert_eq!(view.filtered().len(), 4);
    assert_eq!(view.filters.employee_id, "e1");
    let evidence_tab = match view.entries.iter().find(|entry| entry.id == "m-week") {
        Some(entry) => entry.evidence_tab.clone(),
        None => String::new(),
    };
    assert!(view.open_evidence(&evidence_tab, "m-week"));
    assert_eq!(view.filters.employee_id, "e1");
    assert_eq!(view.focus_id.as_deref(), Some("m-week"));

    view.filters.employee_id.clear();
    view.view_mode = "manager".to_string();
    assert_eq!(view.group_counts(), [0, 0, 1, 3]);
    assert_eq!(view.group_counts().len(), 4);

    view.filters.employee_id = "e1".to_string();
    view.filters.department = "sales".to_string();
    assert_eq!(view.filtered().len(), 0);
    assert!(view.status_text().contains("No commitments match"));
    view.filters.employee_id.clear();
    view.filters.department.clear();

    for (method, url) in &view.requests {
        assert_eq!(method, "GET");
        assert!(url == "/api/hr/employees" || url == "/api/hr/timeline");
    }

    let denied = TimelineView::denied();
    assert!(denied.status_text().contains("unavailable"));
    assert_eq!(denied.completed_count(), 0);

    let missing = TimelineView::from_source(&employees(), None, TODAY, &[]);
    assert!(missing.derived);
    assert_eq!(missing.entries.len(), 6);
    assert_eq!(missing.completed_count(), 0);
    assert!(missing.status_text().contains("proposed from each start date"));
    assert!(missing.entries.iter().any(|entry| entry.label.contains("30-day check-in")));

    static_contracts();
}

fn static_contracts() {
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
    let mut catalogs = std::collections::BTreeMap::new();
    for locale in common::LOCALES {
        let source = common::read(&format!("botlib/locales/{locale}/hr-timeline.ftl"));
        let defined = common::catalog_map(&source);
        for key in keys {
            match defined.get(key) {
                Some(value) if !value.is_empty() && !value.contains("auto-") => {}
                _ => assert!(false, "{locale} is missing valid {key}"),
            }
        }
        catalogs.insert(locale, defined);
    }
    let pt = catalogs.get("pt-BR");
    let en = catalogs.get("en");
    let translated = match (pt, en) {
        (Some(p), Some(e)) => {
            p.get("hr-timeline-derived") != e.get("hr-timeline-derived")
        }
        _ => false,
    };
    assert!(translated);
    let pt_note = pt.and_then(|map| map.get("hr-timeline-private-note")).map(String::as_str).unwrap_or("");
    assert!(pt_note.chars().count() >= 60, "pt-BR label too short");

    let html = common::read("botui/ui/suite/hr/hr.html");
    assert!(html.contains("id=\"panel-timeline\""));
    common::require_match(&html, r#"id="panel-timeline"[^>]*aria-labelledby="hr-timeline-heading""#, "panel labelled");
    common::require_match(&html, r#"data-tab="timeline"[^>]*data-i18n="hr-timeline-tab""#, "tab localized");
    common::require_match(&html, r#"id="timelineStatus"[^>]*role="status" aria-live="polite""#, "status region");
    common::require_match(&html, r#"data-timeline-view="manager"[^>]*aria-pressed="false""#, "view toggle");
    assert!(html.contains("/suite/hr/modules/08_timeline.js"));
    assert!(html.contains("/suite/hr/hr-timeline.css"));

    let css = common::strip_css_comments(&common::read("botui/ui/suite/hr/hr-timeline.css"));
    assert!(!common::matches(&css, r"#[0-9a-fA-F]{3,6}\b"));
    assert!(!common::matches(&css, r"rgba?\("));
    assert!(css.contains("min-height: 44px"));
    assert!(css.contains("@media (max-width: 700px)"));
    assert!(css.contains("@media (max-width: 430px)"));
    assert!(css.contains("min-width: 0"));
    assert!(css.contains("overflow-wrap"));
    common::require_match(&css, r"#panel-timeline \.section-header \{[^}]*flex-wrap: wrap", "header wraps");
    assert!(!css.contains("!important"));

    for file in [
        "botui/ui/suite/hr/modules/08_timeline.js",
        "botui/ui/suite/hr/modules/08_timeline_view.js",
        "botui/ui/suite/hr/hr-timeline.css",
    ] {
        let lines = common::line_count(&common::read(file));
        assert!(lines <= 450, "{file} has {lines} lines");
    }
}
