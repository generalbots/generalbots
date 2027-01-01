//! Offline assignment regressions for #4298.
use super::*;
use std::collections::BTreeMap;

fn rep(id: u128, hours: f64) -> PersonInput {
    PersonInput {
        user_id: Uuid::from_u128(id),
        working_hours: Some(hours),
        ..PersonInput::default()
    }
}

fn sales_request() -> AssignmentRequest {
    let item = WorkItemProposal {
        item_key: "sales".into(),
        stable_task_id: Uuid::from_u128(100),
        title: "Sales".into(),
        accountable_owner_id: None,
        contributor_ids: vec![],
        expected_output: "Report".into(),
        acceptance_criteria: vec![],
        required_skills: vec![],
        effort_hours: 12.0,
        due_date: None,
        predecessor_keys: vec![],
        predecessor_task_ids: vec![],
        unit_id: Some(Uuid::from_u128(10)),
        key_result_key: None,
        initiative_key: None,
        project_activity_key: None,
        standalone_allowed: true,
        assignment: None,
        unassigned_reason: None,
        linked_task_id: None,
        linked_project_task_id: None,
        linked_goal_id: None,
        completion_credits_revenue: false,
        owner_of_assignment: String::new(),
        owner_of_due_date: String::new(),
        owner_of_completion: String::new(),
        make_task_consent: false,
        autotask_consent: false,
        outreach_consent: false,
    };
    let booking = BookingInput {
        source: "Tasks".into(),
        user_id: Uuid::from_u128(1),
        hours: 4.0,
        task_id: Some(Uuid::from_u128(20)),
        ..BookingInput::default()
    };
    AssignmentRequest {
        department_id: item.unit_id,
        rerun_department_id: None,
        preserve_department_ids: vec![],
        work_items: vec![item],
        people: vec![
            PersonInput { leave_hours: Some(4.0), ..rep(1, 40.0) },
            rep(2, 6.0),
            PersonInput { active: Some(false), ..rep(3, 40.0) },
            PersonInput { in_scope: Some(false), ..rep(4, 40.0) },
            PersonInput { working_hours: None, ..rep(5, 40.0) },
        ],
        bookings: vec![
            BookingInput { hours: 28.0, task_id: None, ..booking.clone() },
            BookingInput { week_key: Some("next".into()), ..booking.clone() },
            booking,
        ],
        pinned: vec![],
        locked_task_ids: vec![Uuid::from_u128(21)],
        week_key: Some("current".into()),
        due_date: None,
    }
}

#[test]
fn weekly_split_survives_cross_app_duplicates_and_repeated_rows() {
    let mut request = sales_request();
    for mirrored in [false, true] {
        if mirrored {
            request.bookings.push(BookingInput {
                source: "Project".into(),
                project_task_id: Some(Uuid::from_u128(20)),
                task_id: Some(Uuid::from_u128(21)),
                ..request.bookings[2].clone()
            });
            request.people.push(request.people[0].clone());
            request.work_items.push(request.work_items[0].clone());
        }
        let preview = assign_work(&request);
        let split: Vec<_> = preview.assignments.iter().map(|a| (a.user_id, a.hours)).collect();
        assert_eq!(split, [(Uuid::from_u128(2), 6.0), (Uuid::from_u128(1), 4.0)]);
        assert_eq!(preview.unassigned.len(), 1);
        assert_eq!(preview.unassigned[0].queue, "manager_unassigned");
        assert_eq!(preview.uncovered_hours, 2.0);
        assert_eq!(preview.unknown_availability_user_ids, [Uuid::from_u128(5)]);
        let first = preview.people.iter().find(|p| p.user_id == Uuid::from_u128(1));
        assert!(first.is_some());
        let Some(first) = first else { return };
        assert_eq!(first.booked_hours, 32.0);
        assert_eq!(first.locked_hours, if mirrored { 4.0 } else { 0.0 });
        assert_eq!(first.bookings_deduplicated, usize::from(mirrored));
        apply_assignment_preview(&mut request.work_items, &preview);
        assert!(!request.work_items[0].completion_credits_revenue);
    }
}

#[test]
fn pins_respect_scope_capacity_and_remaining_effort() {
    let mut request = sales_request();
    request.pinned = [3, 4, 5, 99, 1, 2].map(|id| WorkAssignment {
        week_key: None,
        work_item_key: "sales".into(),
        user_id: Uuid::from_u128(id),
        hours: 20.0,
        pinned: true,
        reason: String::new(),
    }).to_vec();
    request.work_items[0].effort_hours = 7.0;
    let preview = assign_work(&request);
    assert_eq!(preview.assignments.len(), 2);
    assert_eq!(preview.assignments[0].user_id, Uuid::from_u128(1));
    assert_eq!(preview.assignments[0].hours, 4.0);
    assert_eq!(preview.assignments[1].user_id, Uuid::from_u128(2));
    assert_eq!(preview.assignments[1].hours, 3.0);
}

#[test]
fn equal_anonymous_bookings_are_independent() {
    let mut request = sales_request();
    request.bookings = vec![BookingInput { hours: 4.0, task_id: None, ..request.bookings[0].clone() }; 2];
    let (rows, duplicates) = resolve_availability(&request.people[..1], &request.bookings, "current", &[]);
    assert_eq!(duplicates, 0);
    assert_eq!(rows[0].available_hours, Some(28.0));
}

#[test]
fn departmental_retry_keeps_bookings_splits_and_shortfalls() {
    let mut request = sales_request();
    let mut previous = assign_work(&request);
    request.people.clear();
    request.bookings.clear();
    request.week_key = None;
    for department in [10, 11, 10] {
        request.rerun_department_id = Some(Uuid::from_u128(department));
        apply_assignment_preview(&mut request.work_items, &previous);
        previous = reassign_work(&request, &previous);
        let split: Vec<_> = previous.assignments.iter().map(|a| (a.user_id, a.hours)).collect();
        assert_eq!(split, [(Uuid::from_u128(2), 6.0), (Uuid::from_u128(1), 4.0)]);
        assert_eq!(previous.uncovered_hours, 2.0);
        assert_eq!(previous.unknown_availability_user_ids, [Uuid::from_u128(5)]);
        assert!(fits_capacity(&previous));
    }
    request.rerun_department_id = None;
    let regenerated = reassign_work(&request, &previous);
    assert_eq!(regenerated.uncovered_hours, 2.0);
    assert!(fits_capacity(&regenerated));
}

#[test]
fn full_utilization_allows_no_extra_hours_or_ineligible_people() {
    let mut preview = assign_work(&sales_request());
    assert!(fits_capacity(&preview));
    let mut extra = preview.assignments[0].clone();
    extra.hours = 0.1;
    preview.assignments.push(extra);
    assert!(!fits_capacity(&preview));
    preview.assignments.pop();
    let id = preview.assignments[0].user_id;
    for row in &mut preview.people {
        if row.user_id == id {
            row.in_scope = false;
        }
    }
    assert!(!fits_capacity(&preview));
    preview.people.clear();
    assert!(!fits_capacity(&preview));
}

fn capacity_preview(week_key: Option<&str>, assigned: f64) -> AssignmentPreview {
    let key = week_key.map(str::to_owned);
    AssignmentPreview {
        available_hours_by_unit: BTreeMap::new(),
        department_id: None,
        rerun_department_id: None,
        preserved_department_ids: vec![],
        people: vec![PersonAvailability {
            week_key: key.clone(),
            user_id: Uuid::from_u128(50),
            name: None,
            active: true,
            in_scope: true,
            role_eligible: true,
            eligible: false,
            weekly_hours: Some(8.0),
            booked_project_hours: 0.0,
            booked_task_hours: 0.0,
            booked_hours: 0.0,
            leave_hours: 0.0,
            locked_hours: 0.0,
            available_hours: Some(8.0),
            availability_known: true,
            timezone: None,
            bookings_deduplicated: 0,
            exclusion_reason: Some("no_remaining_capacity".into()),
            reason: String::new(),
        }],
        assignments: vec![WorkAssignment {
            week_key: key,
            work_item_key: "capacity-check".into(),
            user_id: Uuid::from_u128(50),
            hours: assigned,
            reason: String::new(),
            pinned: false,
        }],
        unassigned: vec![],
        uncovered_hours: 0.0,
        unknown_availability_user_ids: vec![],
        explanations: vec![],
        unassigned_queue_id: Uuid::nil(),
        ownership_rule: String::new(),
    }
}

#[test]
fn capacity_is_checked_per_week_for_the_same_person() {
    let mut first = capacity_preview(Some("2025-03-03"), 6.0);
    let second = capacity_preview(Some("2025-03-10"), 6.0);
    first.people.extend(second.people);
    first.assignments.extend(second.assignments);
    assert!(fits_capacity(&first));

    first.assignments[1].hours = 8.1;
    assert!(!fits_capacity(&first));
}

#[test]
fn legacy_untagged_assignments_still_check_numeric_capacity() {
    let mut legacy = capacity_preview(None, 8.0);
    assert!(fits_capacity(&legacy));
    legacy.assignments[0].hours = 8.1;
    assert!(!fits_capacity(&legacy));
}

#[test]
fn initiative_capacity_deducts_existing_work_and_leave_once() {
    let mut request = sales_request();
    let sales = Uuid::from_u128(10);
    for person in &mut request.people {
        person.unit_ids = vec![sales, sales];
    }
    request.people.push(request.people[0].clone());
    let totals = unit_capacity(&request.people, &request.bookings);
    assert_eq!(totals.get(&sales), Some(&10.0));
}

#[test]
fn regenerated_initiatives_reuse_capacity_before_the_draft_allocations() -> Result<(), serde_json::Error> {
    let mut request = sales_request();
    let sales = Uuid::from_u128(10);
    for person in &mut request.people {
        person.unit_ids = vec![sales];
    }
    let mut other = request.work_items[0].clone();
    other.item_key = "second".into();
    request.work_items[0].effort_hours = 1.0;
    other.effort_hours = 1.0;
    request.work_items.push(other);
    let mut stored = serde_json::to_value(assign_work(&request))?;
    let loaded: AssignmentPreview = serde_json::from_value(stored.clone())?;
    request.people.clear();
    request.bookings.clear();
    request.week_key = None;
    let replay = reassign_work(&request, &loaded);
    assert_eq!(replay.available_hours_by_unit.get(&sales), Some(&10.0));
    assert_eq!(replay.assignments.len(), 2);
    if let Some(fields) = stored.as_object_mut() {
        fields.remove("available_hours_by_unit");
    }
    let legacy: AssignmentPreview = serde_json::from_value(stored)?;
    assert!(legacy.available_hours_by_unit.is_empty());
    Ok(())
}

#[test]
fn a_pin_cannot_allocate_hours_outside_the_people_directory_unit() {
    let mut request = sales_request();
    let other = Uuid::from_u128(99);
    for person in &mut request.people {
        person.unit_ids = vec![other];
    }
    request.pinned.push(WorkAssignment {
        week_key: None,
        work_item_key: "sales".into(),
        user_id: Uuid::from_u128(1),
        hours: 2.0,
        pinned: true,
        reason: String::new(),
    });
    let preview = assign_work(&request);
    assert!(preview.assignments.is_empty());
    assert_eq!(preview.uncovered_hours, 12.0);
}
