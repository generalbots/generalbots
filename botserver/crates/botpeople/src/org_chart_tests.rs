//! Offline org-chart tree/cycle regression tests.

use super::*;

fn person(id: Uuid, first: &str, last: &str, manager: Option<Uuid>) -> Person {
    Person {
        id,
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        branch_id: Uuid::nil(),
        user_id: None,
        first_name: first.to_string(),
        last_name: Some(last.to_string()),
        email: None,
        phone: None,
        mobile: None,
        job_title: Some("Lead".to_string()),
        department: None,
        manager_id: manager,
        office_location: None,
        hire_date: None,
        birthday: None,
        avatar_url: None,
        bio: None,
        skills: Vec::new(),
        social_links: serde_json::json!({}),
        custom_fields: serde_json::json!({}),
        timezone: None,
        locale: None,
        is_active: true,
        last_seen_at: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn cycle_detection_stops_at_self_and_existing_loop() {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut parents = HashMap::new();
    parents.insert(a, Some(b));
    parents.insert(b, Some(a));
    assert!(would_create_cycle(a, Some(b), &parents));
    assert!(would_create_cycle(b, Some(a), &parents));
    assert!(!would_create_cycle(a, None, &parents));
}

#[test]
fn tree_uses_chart_parent_and_fallback_manager() {
    let root = Uuid::new_v4();
    let lead = Uuid::new_v4();
    let ic = Uuid::new_v4();
    let people_rows = vec![
        person(root, "Root", "One", None),
        person(lead, "Lead", "Two", Some(root)),
        person(ic, "Ic", "Three", Some(lead)),
    ];
    let chart_rows = vec![ChartRow {
        id: Uuid::new_v4(),
        person_id: lead,
        reports_to_id: Some(root),
        position_title: Some("Team lead".to_string()),
        position_level: 2,
        position_order: 1,
    }];
    let nodes = build_org_chart(people_rows, chart_rows);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].person.id, root);
    assert_eq!(nodes[0].reports[0].person.id, lead);
    assert_eq!(nodes[0].reports[0].reports[0].person.id, ic);
}

#[test]
fn orphan_cycle_still_renders_once() {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut people_rows = vec![
        person(a, "A", "Cycle", Some(b)),
        person(b, "B", "Cycle", Some(a)),
    ];
    people_rows.sort_by_key(|p| p.id);
    let nodes = build_org_chart(people_rows, Vec::new());
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].reports.len(), 1);
}

#[test]
fn chart_title_prefers_chart_row_then_job_title() {
    let root = Uuid::new_v4();
    let mut people_map = HashMap::new();
    people_map.insert(root, person(root, "Ada", "Lovelace", None));
    let mut entries = HashMap::new();
    entries.insert(
        root,
        ChartRow {
            id: Uuid::new_v4(),
            person_id: root,
            reports_to_id: None,
            position_title: Some("Director".to_string()),
            position_level: 1,
            position_order: 0,
        },
    );
    assert_eq!(chart_title(&people_map, &entries, root).as_deref(), Some("Director"));
    entries.clear();
    assert_eq!(chart_title(&people_map, &entries, root).as_deref(), Some("Lead"));
}
