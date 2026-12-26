use super::*;
use chrono::{NaiveDate, Utc};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("fixture date")
}

fn project() -> Project {
    Project {
        id: Uuid::from_u128(1),
        organization_id: Uuid::nil(),
        name: "Plant".to_string(),
        description: None,
        start_date: date(2026, 9, 4),
        end_date: None,
        status: ProjectStatus::Planning,
        owner_id: Uuid::nil(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings: ProjectSettings::default(),
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    }
}

fn task(id: Uuid) -> ProjectTask {
    ProjectTask {
        id,
        project_id: Uuid::from_u128(1),
        parent_id: None,
        name: "A".to_string(),
        description: None,
        task_type: TaskType::Task,
        start_date: date(2026, 9, 4),
        end_date: date(2026, 9, 4),
        duration_days: 1,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: None,
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: "1".to_string(),
        outline_level: 1,
        is_milestone: false,
        is_summary: false,
        is_critical: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        actual_start: None,
        actual_finish: None,
        remaining_duration_days: None,
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: Default::default(),
    }
}

fn native_header() -> Vec<u8> {
    let mut header = vec![0u8; 512];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header
}

#[test]
fn capabilities_separate_read_write_and_project_xml() {
    let caps = capabilities_json();
    assert_eq!(caps["import"]["mpp"]["read"], json!(true));
    assert_eq!(caps["import"]["mpp"]["write"], json!(false));
    assert_eq!(caps["export"]["mpp"]["write"], json!(false));
    assert_eq!(caps["export"]["xml"]["write"], json!(true));
    assert_eq!(caps["legacy_xml_consumers"]["explicit_format"], json!("xml"));
    assert!(caps["export"]["mpp"]["note"]
        .as_str()
        .map(|note| note.contains("desktop round trip"))
        .unwrap_or(false));
}

#[test]
fn capabilities_publish_host_requirements_and_no_verified_round_trip() {
    let caps = capabilities_json();
    let hosts = &caps["writer"]["host_requirements"];
    for platform in ["windows", "linux", "macos"] {
        assert_eq!(hosts[platform]["supports_native_write"], json!(false));
        assert!(hosts[platform]["requirement"].is_string());
        assert!(hosts[platform]["behavior"].is_string());
    }
    assert_eq!(caps["writer"]["verified"], json!(false));
    assert_eq!(caps["export"]["mpp"]["verified_round_trips"], json!([]));
    assert_eq!(caps["export"]["mpp"]["write_versions"], json!([]));
    assert!(caps["export"]["mpp"]["verification_checks"]
        .as_array()
        .map(|checks| checks.len() >= 4)
        .unwrap_or(false));
}

#[test]
fn save_copy_preflight_discloses_unsupported_fields_with_task_links() {
    let mut project = project();
    project.status_date = Some(date(2026, 9, 5));
    let first = Uuid::from_u128(10);
    let second = Uuid::from_u128(11);
    let mut a = task(first);
    a.actual_start = Some(date(2026, 9, 4));
    a.actual_finish = Some(date(2026, 9, 4));
    a.remaining_work_hours = Some(2.0);
    a.actual_work.push(DailyActualWork {
        date: date(2026, 9, 4),
        hours: 2.0,
    });
    let mut b = task(second);
    b.fixed_cost = Some(100.0);
    let preflight = mpp_save_preflight(&project, &[a, b], &[], true);
    assert_eq!(preflight.save_mode, "save_copy");
    assert!(!preflight.native_write_available);
    assert!(!preflight.fidelity_established);
    assert!(!preflight.destructive_overwrite_allowed);
    assert!(preflight.source_bytes_preserved);
    assert!(preflight.source_present);
    assert_eq!(preflight.affected_total, 3);
    let actual_fields: Vec<&str> = preflight
        .unsupported_fields
        .iter()
        .map(|field| field.field.as_str())
        .collect();
    assert!(
        !actual_fields.contains(&"actual_dates") && !actual_fields.contains(&"fixed_cost"),
        "fields the candidate writer maps are not reported as dropped: {actual_fields:?}"
    );
    let remaining = preflight
        .unsupported_fields
        .iter()
        .find(|field| field.field == "remaining_work")
        .expect("remaining work disclosed");
    assert_eq!(remaining.affected_count, 1);
    assert_eq!(remaining.task_ids, vec![first]);
    assert_eq!(remaining.task_links, vec![format!("#task-{first}")]);
    let actual_work = preflight
        .unsupported_fields
        .iter()
        .find(|field| field.field == "actual_work")
        .expect("time-phased actual work disclosed");
    assert_eq!(actual_work.task_ids, vec![first]);
    assert!(preflight
        .actions
        .iter()
        .any(|action| action.action == "export_xml" && action.format.as_deref() == Some("xml")));
    assert!(preflight.actions.iter().any(|action| action.action == "cancel"));
}

#[test]
fn preflight_maps_calendar_rules_and_flags_only_orphan_calendars() {
    let mut project = project();
    project.settings.holidays = vec![date(2026, 9, 7)];
    project.settings.calendar_exceptions = vec![CalendarException {
        date: date(2026, 9, 7),
        working: false,
        windows: Vec::new(),
        name: None,
    }];
    project.settings.calendars = vec![CalendarDefinition {
        uid: Some(2),
        name: Some("Site".to_string()),
        working_days: Vec::new(),
        working_windows: Vec::new(),
        exceptions: Vec::new(),
        source: crate::types::SourceIdentity::default(),
    }];
    let first = Uuid::from_u128(12);
    let mut task = task(first);
    task.meta.calendar_uid = Some(2);
    let resource = |id: u128, calendar_uid: i32| Resource {
        id: Uuid::from_u128(id),
        project_id: project.id,
        user_id: None,
        name: format!("Resource {id}"),
        resource_type: ResourceType::Work,
        email: None,
        max_units: 100.0,
        standard_rate: None,
        overtime_rate: None,
        cost_per_use: None,
        calendar_id: None,
        created_at: Utc::now(),
        meta: ResourceMeta {
            calendar_uid: Some(calendar_uid),
            ..ResourceMeta::default()
        },
    };
    let preflight =
        mpp_save_preflight(&project, &[task], &[resource(1, 2), resource(2, 99)], false);
    assert!(!preflight.source_present);
    assert!(
        !preflight.source_bytes_preserved,
        "a project with no retained source cannot claim preserved source bytes"
    );
    let reported: Vec<&str> = preflight
        .unsupported_fields
        .iter()
        .map(|field| field.field.as_str())
        .collect();
    assert!(
        !reported.contains(&"calendar_exceptions")
            && !reported.contains(&"calendars")
            && !reported.contains(&"working_windows"),
        "calendar rules mapped by the writer are not reported as dropped: {reported:?}"
    );
    let task_calendars = preflight
        .unsupported_fields
        .iter()
        .find(|field| field.field == "task_calendars")
        .expect("task calendar references disclosed");
    assert_eq!(task_calendars.task_ids, vec![first]);
    assert_eq!(task_calendars.task_links, vec![format!("#task-{first}")]);
    let resource_calendars = preflight
        .unsupported_fields
        .iter()
        .find(|field| field.field == "resource_calendars")
        .expect("orphan resource calendar disclosed");
    assert_eq!(resource_calendars.affected_count, 1);
}

#[test]
fn native_write_returns_explicit_unsupported_format_not_xml_or_original() {
    let project = project();
    let error = export_mpp_copy(project.id, &project, &[], &[], &[])
        .expect_err("native writer is not verified");
    assert_eq!(error.error, "unsupported_format");
    assert!(error.read_supported);
    assert!(!error.write_supported);
    assert!(error.message.contains("XML"));
    assert!(error
        .actions
        .iter()
        .any(|action| action.format.as_deref() == Some("xml")));
}

#[test]
fn destructive_overwrite_is_refused_and_renamed_xml_is_not_native_mpp() {
    let project = project();
    let preflight = mpp_save_preflight(&project, &[], &[], false);
    let refusal = ensure_destructive_overwrite_allowed(&preflight)
        .expect_err("unproven fidelity refuses overwrite");
    assert!(refusal.contains("left untouched"));
    assert!(!is_native_mpp_payload(b"<?xml version=\"1.0\"?><Project/>"));
    assert!(is_native_mpp_payload(&native_header()));
}

#[test]
fn validation_rejects_xml_renamed_and_original_bytes_after_edits() {
    let project = project();
    let xml = b"<?xml version=\"1.0\"?><Project/>";
    let renamed = validate_mpp_copy_output(project.id, None, xml, true)
        .expect_err("XML renamed to .mpp fails acceptance");
    assert_eq!(renamed.error, "not_native_mpp");
    assert!(renamed.message.contains("left untouched"));

    let original = native_header();
    let unchanged = validate_mpp_copy_output(project.id, Some(&original), &original, true)
        .expect_err("byte-for-byte original after edits fails acceptance");
    assert_eq!(unchanged.error, "unchanged_source_bytes");

    let mut changed = native_header();
    changed[100] = 1;
    assert!(validate_mpp_copy_output(project.id, Some(&original), &changed, true).is_ok());
}

#[test]
fn agent_export_action_wording_never_claims_edited_mpp_was_saved() {
    assert!(
        !MPP_NATIVE_WRITE_VERIFIED,
        "this test asserts the current build has native MPP write disabled"
    );
    let wording = export_action_wording();
    assert!(wording.contains("editable internal project plan"));
    assert!(wording.contains("Native Microsoft Project (.mpp) write is disabled"));
    assert!(wording.contains("no edited .mpp file was saved"));
    assert!(wording.contains("Project XML (.xml) copy"));
    assert!(wording.contains("byte-preserving XML copy"));
    assert!(wording.contains("regenerated Project XML copy"));
    assert!(!wording.contains("write is verified"));
    assert!(!wording.contains("saved an edited .mpp"));

    let verified = export_action_wording_for(true);
    assert!(verified.contains("write is verified"));
    assert!(!verified.contains("disabled"));
    assert!(!verified.contains("no edited .mpp file was saved"));
}
