use super::*;
use crate::types::{
    DependencyType, Project, ProjectSettings, ProjectStatus, ProjectTask, SourceIdentity,
    TaskConstraintType, TaskDependency, TaskMeta, TaskPriority, TaskStatus, TaskType,
    TimelineItemType, Weekday,
};
use crate::ProjectService;
use botooxml::gantt::{GanttError, GanttRenderRequest, GanttZoom, TaskConstraint};
use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;
fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid fixture date")
}
fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn dependency(pred: Uuid, kind: DependencyType, lag_days: i32) -> TaskDependency {
    TaskDependency {
        predecessor_id: pred,
        dependency_type: kind,
        lag_days,
        lag_working_ticks: None,
    }
}
fn task(
    id: Uuid,
    project_id: Uuid,
    name: &str,
    start: NaiveDate,
    duration: u32,
    is_milestone: bool,
    dependencies: Vec<TaskDependency>,
) -> ProjectTask {
    let finish = if duration > 0 {
        start
            .checked_add_signed(Duration::days(i64::from(duration) - 1))
            .unwrap_or(start)
    } else {
        start
    };
    ProjectTask {
        id,
        project_id,
        parent_id: None,
        name: name.to_string(),
        description: None,
        task_type: if is_milestone {
            TaskType::Milestone
        } else {
            TaskType::Task
        },
        start_date: start,
        end_date: finish,
        duration_days: duration,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies,
        estimated_hours: None,
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: "1".to_string(),
        outline_level: 1,
        is_milestone,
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
        meta: TaskMeta::default(),
    }
}
fn settings_with_holidays(holidays: Vec<NaiveDate>) -> ProjectSettings {
    ProjectSettings {
        working_days: vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
        ],
        holidays,
        ..ProjectSettings::default()
    }
}
fn sample_project(id: Uuid, settings: ProjectSettings) -> Project {
    Project {
        id,
        organization_id: uuid(99),
        name: "Gantt project".to_string(),
        description: None,
        start_date: date(2026, 9, 7),
        end_date: Some(date(2026, 9, 18)),
        status: ProjectStatus::Planning,
        owner_id: uuid(100),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings,
        revision: 0,
        status_date: None,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    }
}
#[test]
fn holidays_are_mapped_and_shift_dependent_schedule() {
    let monday = date(2026, 9, 7);
    let friday = date(2026, 9, 4);
    let project_id = uuid(9);
    let holiday_day = date_to_gantt_day(monday).expect("holiday day");
    let friday_day = date_to_gantt_day(friday).expect("friday day");
    assert_eq!(holiday_day.rem_euclid(7), 0, "Monday must map to day mod 7 == 0");
    let a = task(uuid(1), project_id, "A", friday, 1, false, Vec::new());
    let b = task(
        uuid(2),
        project_id,
        "B",
        friday,
        1,
        false,
        vec![dependency(a.id, DependencyType::FinishToStart, 0)],
    );
    let settings = settings_with_holidays(vec![monday]);
    let schedule = build_project_gantt_schedule(
        &[a.clone(), b.clone()],
        &settings,
        friday,
        None,
    )
    .expect("schedule converts");
    assert!(schedule.calendar.is_holiday(holiday_day));
    assert!(!schedule.calendar.is_working_day(holiday_day));
    assert!(schedule.calendar.is_working_day(holiday_day + 1));
    let dependent = schedule
        .tasks
        .iter()
        .find(|task| task.name == "B")
        .expect("B task");
    assert_eq!(dependent.start_day, holiday_day + 1, "weekend + holiday skipped");
    let request = GanttRenderRequest::new(friday_day, holiday_day + 1, GanttZoom::Day);
    let geometry = render_project_gantt(&schedule, &request).expect("geometry renders");
    let holiday_band = geometry
        .working_bands
        .iter()
        .find(|band| band.start_day <= holiday_day && band.end_day >= holiday_day)
        .expect("holiday band");
    assert!(!holiday_band.working);
    assert!(holiday_band.holiday);
    let friday_band = geometry
        .working_bands
        .iter()
        .find(|band| band.start_day <= friday_day && band.end_day >= friday_day)
        .expect("friday band");
    assert!(friday_band.working);
    assert!(!friday_band.holiday);
}
#[test]
fn milestones_render_as_markers_with_constraints_and_actuals() {
    let monday = date(2026, 9, 7);
    let project_id = uuid(9);
    let milestone_id = uuid(2);
    let mut milestone = task(milestone_id, project_id, "Gate", monday, 0, true, Vec::new());
    milestone.meta.constraint_type = Some(TaskConstraintType::MustStartOn);
    milestone.meta.constraint_date = Some(monday);
    milestone.actual_start = Some(monday);
    milestone.actual_finish = Some(monday);
    let schedule = build_project_gantt_schedule(
        &[milestone.clone()],
        &ProjectSettings::default(),
        monday,
        None,
    )
    .expect("milestone schedule converts");
    let converted = schedule.tasks.first().expect("converted task");
    assert!(converted.is_milestone);
    assert!(matches!(converted.constraint, Some(TaskConstraint::MustStartOn(_))));
    assert!(converted.actual_start_day.is_some());
    assert!(converted.actual_end_day.is_some());
    let day = date_to_gantt_day(monday).expect("day");
    let request = GanttRenderRequest::new(day - 1, day + 1, GanttZoom::Day);
    let geometry = render_project_gantt(&schedule, &request).expect("geometry renders");
    let row = geometry.rows.first().expect("milestone row");
    assert!(row.bar.is_none());
    let marker = row.milestone.as_ref().expect("milestone marker");
    assert_eq!(marker.day, day);
    assert!(marker.visible);
    assert!(row.accessible_label.contains("milestone"));
}
#[test]
fn critical_path_styles_and_all_dependency_kinds_are_preserved() {
    let monday = date(2026, 9, 7);
    let project_id = uuid(9);
    let a = task(uuid(1), project_id, "A", monday, 2, false, Vec::new());
    let b = task(
        uuid(2),
        project_id,
        "B",
        monday,
        1,
        false,
        vec![dependency(a.id, DependencyType::FinishToStart, 1)],
    );
    let c = task(
        uuid(3),
        project_id,
        "C",
        monday,
        1,
        false,
        vec![dependency(a.id, DependencyType::StartToStart, 2)],
    );
    let d = task(
        uuid(4),
        project_id,
        "D",
        monday,
        1,
        false,
        vec![
            dependency(b.id, DependencyType::FinishToFinish, 3),
            dependency(c.id, DependencyType::StartToFinish, -1),
        ],
    );
    let schedule = build_project_gantt_schedule(
        &[a.clone(), b.clone(), c.clone(), d.clone()],
        &ProjectSettings::default(),
        monday,
        None,
    )
    .expect("schedule converts");
    let codes: Vec<&str> = schedule
        .dependencies
        .iter()
        .map(|dependency| dependency.kind.code())
        .collect();
    assert!(codes.contains(&"FS"));
    assert!(codes.contains(&"SS"));
    assert!(codes.contains(&"FF"));
    assert!(codes.contains(&"SF"));
    assert!(schedule.dependencies.iter().any(|dependency| dependency.lag_days == 1));
    let critical = schedule.tasks.iter().any(|task| task.is_critical);
    assert!(critical, "CPM must expose a critical task");
    let start_day = date_to_gantt_day(monday).expect("day");
    let request = GanttRenderRequest::new(start_day, start_day + 10, GanttZoom::Day);
    let geometry = render_project_gantt(&schedule, &request).expect("geometry renders");
    assert!(geometry
        .rows
        .iter()
        .filter_map(|row| row.bar.as_ref())
        .any(|bar| bar.critical));
    assert!(!geometry.dependency_endpoints.is_empty());
    assert!(geometry
        .dependency_endpoints
        .iter()
        .any(|endpoint| endpoint.code == "FS"));
    assert!(geometry
        .dependency_endpoints
        .iter()
        .all(|endpoint| endpoint.predecessor_uid != endpoint.successor_uid));
}
#[test]
fn stable_uids_ignore_input_order_and_prefer_unique_source_uids() {
    let project_id = uuid(9);
    let monday = date(2026, 9, 7);
    let mut a = task(uuid(1), project_id, "A", monday, 1, false, Vec::new());
    a.meta = TaskMeta {
        source: SourceIdentity {
            source_uid: Some(500),
            ..SourceIdentity::default()
        },
        ..TaskMeta::default()
    };
    let b = task(uuid(2), project_id, "B", monday, 2, false, Vec::new());
    let c = task(uuid(3), project_id, "C", monday, 3, false, Vec::new());
    let forward = project_task_uids(&[a.clone(), b.clone(), c.clone()]).expect("uids");
    let reversed = project_task_uids(&[c.clone(), a.clone(), b.clone()]).expect("uids");
    assert_eq!(forward, reversed);
    assert_eq!(forward.get(&a.id), Some(&500));
    assert_eq!(forward.len(), 3);
    let mut duplicate_source = b.clone();
    duplicate_source.meta.source.source_uid = Some(500);
    let deduped = project_task_uids(&[a.clone(), duplicate_source.clone(), c.clone()]).expect("uids");
    assert_eq!(deduped.get(&a.id), Some(&500));
    assert_ne!(deduped.get(&duplicate_source.id), Some(&500));
    assert_eq!(deduped.len(), 3);
    let schedule = build_project_gantt_schedule(
        &[a, b, c],
        &ProjectSettings::default(),
        monday,
        None,
    )
    .expect("schedule converts");
    let start_day = date_to_gantt_day(monday).expect("day");
    let day_geometry = render_project_gantt(
        &schedule,
        &GanttRenderRequest::new(start_day, start_day + 5, GanttZoom::Day),
    )
    .expect("day geometry");
    let week_geometry = render_project_gantt(
        &schedule,
        &GanttRenderRequest::new(start_day, start_day + 5, GanttZoom::Week),
    )
    .expect("week geometry");
    let day_uids: Vec<u32> = day_geometry.rows.iter().map(|row| row.uid).collect();
    let week_uids: Vec<u32> = week_geometry.rows.iter().map(|row| row.uid).collect();
    assert_eq!(day_uids, week_uids);
    assert_eq!(day_geometry.rows.len(), 3);
}
#[test]
fn virtualization_and_collapse_bound_rows_and_keep_parent_uids() {
    let project_id = uuid(9);
    let monday = date(2026, 9, 7);
    let mut parent = task(uuid(1), project_id, "Phase", monday, 4, false, Vec::new());
    parent.is_summary = true;
    let mut child_a = task(uuid(2), project_id, "Child A", monday, 1, false, Vec::new());
    child_a.parent_id = Some(parent.id);
    child_a.outline_level = 2;
    let mut child_b = task(uuid(3), project_id, "Child B", monday, 2, false, Vec::new());
    child_b.parent_id = Some(parent.id);
    child_b.outline_level = 2;
    let d = task(uuid(4), project_id, "Root D", monday, 1, false, Vec::new());
    let e = task(uuid(5), project_id, "Root E", monday, 2, false, Vec::new());
    let tasks = vec![parent.clone(), child_a, child_b, d, e];
    let schedule = build_project_gantt_schedule(
        &tasks,
        &ProjectSettings::default(),
        monday,
        None,
    )
    .expect("schedule converts");
    let start_day = date_to_gantt_day(monday).expect("day");
    let mut request = GanttRenderRequest::new(start_day, start_day + 6, GanttZoom::Day);
    request.first_visible_row = 2;
    request.visible_rows = 1;
    request.row_margin = 1;
    request.max_rows = 3;
    request.max_days = 10;
    let view = render_project_gantt(&schedule, &request).expect("virtualized geometry");
    assert!(view.rendered_rows <= 3);
    assert!(view.rendered_days <= request.max_days as usize);
    assert_eq!(view.effective_start_day, start_day - 1);
    assert_eq!(view.effective_end_day, start_day + 7);
    assert!(!view.rows.is_empty());
    let uid_map = project_task_uids(&tasks).expect("uids");
    let parent_uid = *uid_map.get(&parent.id).expect("parent uid");
    let mut collapsed_request = GanttRenderRequest::new(start_day, start_day + 6, GanttZoom::Day);
    collapsed_request.collapsed_uids.insert(parent_uid);
    let collapsed = render_project_gantt(&schedule, &collapsed_request).expect("collapsed geometry");
    assert!(collapsed.rows.iter().any(|row| row.uid == parent_uid));
    assert!(!collapsed.rows.iter().any(|row| row.name == "Child A"));
    assert!(!collapsed.rows.iter().any(|row| row.name == "Child B"));
    let parent_row = collapsed
        .rows
        .iter()
        .find(|row| row.uid == parent_uid)
        .expect("parent row");
    assert_eq!(parent_row.depth, 0);
    let mut too_small = GanttRenderRequest::new(0, 5, GanttZoom::Day);
    too_small.max_days = 5;
    assert!(matches!(
        render_project_gantt(&schedule, &too_small),
        Err(GanttAdapterError::Gantt(GanttError::InvalidRequest(_)))
    ));
}

#[test]
fn timeline_service_exposes_additive_validated_geometry() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let service = ProjectService::new();
        let project = sample_project(uuid(10), settings_with_holidays(Vec::new()));
        let stored = service.create_project(project.clone()).await;
        let a = task(
            uuid(101),
            stored.id,
            "Design",
            date(2026, 9, 7),
            2,
            false,
            Vec::new(),
        );
        let milestone = task(
            uuid(102),
            stored.id,
            "Launch",
            date(2026, 9, 9),
            0,
            true,
            vec![dependency(a.id, DependencyType::FinishToStart, 0)],
        );
        service.create_task(a.clone()).await;
        service.create_task(milestone.clone()).await;

        let view = service
            .get_timeline_view(stored.id)
            .await
            .expect("timeline view");
        assert_eq!(view.project_id, stored.id);
        assert_eq!(view.project_name, "Gantt project");
        assert_eq!(view.items.len(), 2);
        assert_eq!(view.date_range.start, date(2026, 9, 7));
        assert_eq!(view.date_range.end, date(2026, 9, 9));
        let milestone_item = view
            .items
            .iter()
            .find(|item| item.id == milestone.id)
            .expect("milestone timeline item");
        assert_eq!(milestone_item.item_type, TimelineItemType::Milestone);
        assert_eq!(milestone_item.end_date, None);
        assert_eq!(milestone_item.color, "#9c27b0");

        let geometry = view.gantt_geometry.as_ref().expect("additive geometry");
        assert_eq!(geometry.rows.len(), 2);
        assert!(geometry
            .rows
            .iter()
            .any(|row| row.milestone.is_some()));
        assert!(geometry.rendered_days > 0);
        assert_eq!(geometry.zoom, "day");

        let json = serde_json::to_value(&view).expect("timeline serializes");
        assert!(json.get("project_id").is_some());
        assert!(json.get("items").is_some());
        assert!(json.get("date_range").is_some());
        let serialized_geometry = json
            .get("gantt_geometry")
            .and_then(|value| value.as_object())
            .expect("geometry field");
        assert!(serialized_geometry.get("rows").is_some());
        assert!(serialized_geometry.get("working_bands").is_some());
        assert!(serialized_geometry.get("dependency_endpoints").is_some());
    });
}
