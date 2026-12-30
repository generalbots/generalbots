use super::*;
use crate::display_list::Color;

fn fixture_schedule() -> ScheduleResult {
    let mut calendar = WorkCalendar::standard();
    calendar.holidays.insert(0);
    ScheduleResult {
        tasks: vec![
            GanttTask {
                uid: 1,
                name: "Design".to_string(),
                start_day: 1,
                end_day: 3,
                is_milestone: false,
                is_critical: true,
                baseline: Some(BaselineBar {
                    start_day: 0,
                    end_day: 2,
                }),
                actual_start_day: Some(1),
                actual_end_day: None,
                parent_uid: None,
                depth: 0,
                constraint: Some(TaskConstraint::MustStartOn(1)),
            },
            GanttTask {
                uid: 2,
                name: "Build".to_string(),
                start_day: 4,
                end_day: 6,
                is_milestone: false,
                is_critical: false,
                baseline: None,
                actual_start_day: None,
                actual_end_day: None,
                parent_uid: Some(1),
                depth: 1,
                constraint: None,
            },
            GanttTask {
                uid: 3,
                name: "Milestone".to_string(),
                start_day: 7,
                end_day: 7,
                is_milestone: true,
                is_critical: true,
                baseline: None,
                actual_start_day: None,
                actual_end_day: None,
                parent_uid: Some(1),
                depth: 1,
                constraint: None,
            },
            GanttTask {
                uid: 4,
                name: "Review".to_string(),
                start_day: 8,
                end_day: 8,
                is_milestone: false,
                is_critical: false,
                baseline: None,
                actual_start_day: None,
                actual_end_day: None,
                parent_uid: None,
                depth: 0,
                constraint: None,
            },
        ],
        dependencies: vec![
            Dependency {
                predecessor_uid: 1,
                successor_uid: 2,
                kind: DependencyKind::FinishToStart,
                lag_days: 1,
            },
            Dependency {
                predecessor_uid: 2,
                successor_uid: 3,
                kind: DependencyKind::StartToStart,
                lag_days: 0,
            },
        ],
        calendar,
    }
}

#[test]
fn monday_holiday_appears_as_nonworking_time() {
    let schedule = fixture_schedule();
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let geometry = render_gantt(&schedule, &request);
    assert!(geometry.is_ok());
    if let Ok(geometry) = geometry {
        let holiday = geometry
            .working_bands
            .iter()
            .find(|band| band.start_day <= 0 && band.end_day >= 0);
        assert!(holiday.is_some());
        if let Some(holiday) = holiday {
            assert!(!holiday.working);
            assert!(holiday.holiday);
        }
        let sunday = geometry
            .working_bands
            .iter()
            .find(|band| band.start_day <= -1 && band.end_day >= -1);
        assert!(sunday.is_some());
        if let Some(sunday) = sunday {
            assert!(!sunday.working);
            assert!(!sunday.holiday);
        }
        let tuesday = geometry
            .working_bands
            .iter()
            .find(|band| band.start_day <= 1 && band.end_day >= 1);
        assert!(tuesday.is_some());
        if let Some(tuesday) = tuesday {
            assert!(tuesday.working);
        }
        assert_eq!(request.date_margin_days, 1);
        assert_eq!(geometry.effective_start_day, -2);
        assert_eq!(geometry.effective_end_day, 10);
        assert_eq!(geometry.rendered_days, 13);
    }
}

#[test]
fn milestone_baseline_and_critical_styles_are_derived() {
    let schedule = fixture_schedule();
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let geometry = match render_gantt(&schedule, &request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    let design = geometry.rows.iter().find(|row| row.uid == 1);
    let build = geometry.rows.iter().find(|row| row.uid == 2);
    let milestone = geometry.rows.iter().find(|row| row.uid == 3);
    assert!(design.is_some() && build.is_some() && milestone.is_some());
    if let (Some(design), Some(build), Some(milestone)) = (design, build, milestone) {
        let bar = match &design.bar {
            Some(bar) => bar,
            None => return,
        };
        assert_eq!(bar.width_css_px, 3.0 * 40.0);
        assert!(bar.critical);
        assert_eq!(bar.x_css_px, (1.0 - (-2.0)) * 40.0);
        let baseline = match &design.baseline_bar {
            Some(baseline) => baseline,
            None => return,
        };
        assert_eq!(baseline.width_css_px, 3.0 * 40.0);
        assert_eq!(baseline.x_css_px, (0.0 - (-2.0)) * 40.0);
        assert_eq!(baseline.fill, Color { r: 107, g: 114, b: 128, a: 255 });
        if let Some(bar) = &build.bar {
            assert!(!bar.critical);
            assert_ne!(bar.fill, design.bar.as_ref().map(|bar| bar.fill).unwrap_or(Color { r: 37, g: 99, b: 235, a: 255 }));
        }
        assert!(milestone.bar.is_none());
        let marker = milestone.milestone.as_ref();
        assert!(marker.is_some());
        if let Some(marker) = marker {
            assert!(marker.visible);
            assert_eq!(marker.size_css_px, MILESTONE_MARKER_SIZE_CSS_PX);
            assert!(marker.size_css_px > 0.0);
            assert_eq!(marker.day, 7);
            assert!(marker.critical);
        }
    }
}

#[test]
fn accessible_labels_and_dependency_endpoints_are_emitted() {
    let schedule = fixture_schedule();
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let geometry = match render_gantt(&schedule, &request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    let design = geometry.rows.iter().find(|row| row.uid == 1);
    let milestone = geometry.rows.iter().find(|row| row.uid == 3);
    if let Some(design) = design {
        assert!(design.accessible_label.contains("Design"));
        assert!(design.accessible_label.contains("critical"));
        assert!(design.accessible_label.contains("baseline"));
    }
    if let Some(milestone) = milestone {
        assert!(milestone.accessible_label.contains("Milestone"));
        assert!(milestone.accessible_label.contains("milestone"));
        assert!(milestone.accessible_label.contains("critical"));
    }
    assert_eq!(geometry.dependency_endpoints.len(), 2);
    let fs = geometry
        .dependency_endpoints
        .iter()
        .find(|endpoint| endpoint.code == "FS");
    assert!(fs.is_some());
    if let Some(fs) = fs {
        assert_eq!(fs.predecessor_uid, 1);
        assert_eq!(fs.successor_uid, 2);
        assert_eq!(fs.from_x_css_px, (4.0 - (-2.0)) * 40.0);
        assert_eq!(fs.to_x_css_px, (4.0 - (-2.0)) * 40.0);
        assert_eq!(fs.lag_days, 1);
        let design_y = geometry.rows.iter().find(|row| row.uid == 1).map(|row| row.top_css_px + row.height_css_px / 2.0);
        assert_eq!(Some(fs.from_y_css_px), design_y);
    }
    let ss = geometry
        .dependency_endpoints
        .iter()
        .find(|endpoint| endpoint.code == "SS");
    assert!(ss.is_some());
    if let Some(ss) = ss {
        assert_eq!(ss.from_x_css_px, (4.0 - (-2.0)) * 40.0);
        assert_eq!(ss.to_x_css_px, (7.0 - (-2.0)) * 40.0);
    }
}

#[test]
fn zoom_changes_geometry_while_timeline_data_and_uids_stay_unchanged() {
    let schedule = fixture_schedule();
    let snapshot = schedule.clone();
    let day_request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let week_request = GanttRenderRequest::new(-1, 9, GanttZoom::Week);
    let day = match render_gantt(&schedule, &day_request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    let week = match render_gantt(&schedule, &week_request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    assert_eq!(day.px_per_day, 40.0);
    assert_eq!(week.px_per_day, 18.0);
    let day_uids: Vec<u32> = day.rows.iter().map(|row| row.uid).collect();
    let week_uids: Vec<u32> = week.rows.iter().map(|row| row.uid).collect();
    assert_eq!(day_uids, week_uids);
    let day_width = day.rows.first().and_then(|row| row.bar.as_ref()).map(|bar| bar.width_css_px);
    let week_width = week.rows.first().and_then(|row| row.bar.as_ref()).map(|bar| bar.width_css_px);
    assert!(day_width.is_some() && week_width.is_some());
    assert!(day_width.unwrap_or(0.0) > week_width.unwrap_or(0.0));
    assert_eq!(schedule, snapshot);
    let day_labels: Vec<&str> = day.rows.iter().map(|row| row.accessible_label.as_str()).collect();
    let week_labels: Vec<&str> = week.rows.iter().map(|row| row.accessible_label.as_str()).collect();
    assert_eq!(day_labels, week_labels);
}

#[test]
fn collapse_and_row_date_virtualization_keep_stable_uids() {
    let schedule = fixture_schedule();
    let expanded_request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let expanded = match render_gantt(&schedule, &expanded_request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    let mut collapsed_request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    collapsed_request.collapsed_uids.insert(1);
    let collapsed = match render_gantt(&schedule, &collapsed_request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    assert_eq!(expanded.rows.iter().map(|row| row.uid).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
    assert_eq!(collapsed.rows.iter().map(|row| row.uid).collect::<Vec<_>>(), vec![1, 4]);
    let mut virtual_request = GanttRenderRequest::new(0, 4, GanttZoom::Day);
    virtual_request.first_visible_row = 2;
    virtual_request.visible_rows = 1;
    virtual_request.row_margin = 1;
    virtual_request.max_rows = 4;
    virtual_request.max_days = 10;
    let virtual_view = match render_gantt(&schedule, &virtual_request) {
        Ok(geometry) => geometry,
        Err(_) => return,
    };
    assert!(virtual_view.rows.len() <= 3);
    assert_eq!(virtual_view.effective_start_day, -1);
    assert_eq!(virtual_view.effective_end_day, 5);
    assert_eq!(virtual_view.rendered_days, 7);
    let centered = virtual_view.rows.iter().find(|row| row.uid == 3);
    assert!(centered.is_some());
    if let Some(centered) = centered {
        assert_eq!(centered.top_css_px, 0.0);
    }
}

#[test]
fn unsupported_constraint_drag_preview_is_refused_without_mutating_schedule() {
    let mut schedule = fixture_schedule();
    let task_index = schedule.tasks.iter().position(|task| task.uid == 2);
    assert!(task_index.is_some());
    if let Some(index) = task_index {
        schedule.tasks[index].constraint = Some(TaskConstraint::Unsupported("external-only".to_string()));
    }
    let snapshot = schedule.clone();
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    let checked = render_gantt(&schedule, &request);
    assert!(checked.is_ok());
    if let Some(task) = schedule.tasks.iter().find(|task| task.uid == 2) {
        let refused = preview_drag(task, 5, 6, &schedule.calendar);
        assert_eq!(
            refused,
            Err(PreviewRefusal::UnsupportedConstraint {
                uid: 2,
                reason: "external-only".to_string(),
            })
        );
    }
    if let Some(task) = schedule.tasks.iter().find(|task| task.uid == 1) {
        let preview = preview_drag(task, 2, 4, &schedule.calendar);
        assert!(preview.is_ok());
        if let Ok(preview) = preview {
            assert!(preview.preview_only);
            assert!(preview.requires_explicit_commit);
            assert!(!preview.applied);
            assert_eq!(preview.task_uid, 1);
        }
    }
    assert_eq!(schedule, snapshot);
}

#[test]
fn invalid_requests_and_unknown_dependencies_are_refused() {
    let schedule = fixture_schedule();
    let mut request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    request.date_margin_days = MAX_DATE_MARGIN_DAYS + 1;
    assert_eq!(render_gantt(&schedule, &request), Err(GanttError::InvalidRequest("date margin")));
    let mut request = GanttRenderRequest::new(0, 100, GanttZoom::Day);
    request.max_days = 10;
    assert!(render_gantt(&schedule, &request).is_err());
    let mut bad = schedule.clone();
    bad.dependencies.push(Dependency {
        predecessor_uid: 999,
        successor_uid: 1,
        kind: DependencyKind::FinishToStart,
        lag_days: 0,
    });
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    assert_eq!(render_gantt(&bad, &request), Err(GanttError::UnknownDependency(999)));
    let mut duplicate = schedule;
    let first_copy = duplicate.tasks[0].clone();
    duplicate.tasks.push(first_copy);
    let request = GanttRenderRequest::new(-1, 9, GanttZoom::Day);
    assert_eq!(render_gantt(&duplicate, &request), Err(GanttError::DuplicateUid(1)));
}

#[test]
fn gantt_preview_bridge_native_wasm_fixture_parity() {
    let fixture = include_str!("../scripts/fixtures/gantt-preview-parity.txt");
    let mut lines = fixture
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut count = 0usize;
    while let (Some(request), Some(expected)) = (lines.next(), lines.next()) {
        let actual = run_preview_request(request.as_bytes());
        let text = String::from_utf8_lossy(&actual);
        assert_eq!(text.trim_end_matches('\n'), expected, "request {request}");
        count += 1;
    }
    assert!(lines.next().is_none(), "fixture has unmatched request line");
    assert_eq!(count, 8);
}

#[test]
fn gantt_preview_bridge_encode_parity_preserves_dates_actuals_and_baseline() {
    let mut task = GanttTask {
        uid: 7,
        name: "Tracked".to_string(),
        start_day: 1,
        end_day: 3,
        is_milestone: false,
        is_critical: true,
        baseline: Some(BaselineBar {
            start_day: 0,
            end_day: 2,
        }),
        actual_start_day: Some(1),
        actual_end_day: Some(2),
        parent_uid: None,
        depth: 0,
        constraint: Some(TaskConstraint::AsSoonAsPossible),
    };
    let snapshot = task.clone();
    let calendar = WorkCalendar::standard();
    let request = encode_preview_request(&task, 0, 2, &calendar);
    assert_eq!(
        String::from_utf8_lossy(&request),
        "GBGP1|uid=7|start=0|end=2|constraint=as_soon_as_possible|weekdays=1111100|holidays=\n"
    );
    let response = run_preview_request(&request);
    assert_eq!(
        String::from_utf8_lossy(&response).trim_end_matches('\n'),
        "GBGP1|status=ok|task_uid=7|start_day=0|end_day=2|preview_only=true|requires_explicit_commit=true|applied=false"
    );
    assert_eq!(task, snapshot);
    let schedule = ScheduleResult {
        tasks: vec![task.clone()],
        dependencies: Vec::new(),
        calendar: calendar.clone(),
    };
    let schedule_snapshot = schedule.clone();
    let render_request = GanttRenderRequest::new(0, 2, GanttZoom::Day);
    assert!(render_gantt(&schedule, &render_request).is_ok());

    task.constraint = Some(TaskConstraint::Unsupported("external-only".to_string()));
    let unsupported = encode_preview_request(&task, 1, 2, &calendar);
    let refused = run_preview_request(&unsupported);
    let refused_text = String::from_utf8_lossy(&refused);
    assert!(refused_text.contains("status=refused|code=unsupported_constraint"));
    assert!(refused_text.contains("applied=false"));
    assert_eq!(schedule.tasks[0], schedule_snapshot.tasks[0]);
    assert_eq!(schedule, schedule_snapshot);
}

#[test]
fn gantt_preview_bridge_codec_enforces_bounded_strict_inputs() {
    let oversized = vec![b'a'; MAX_GANTT_MESSAGE_BYTES + 1];
    assert_eq!(
        String::from_utf8_lossy(&run_preview_request(&oversized)),
        "GBGP1|status=error|code=too_large\n"
    );
    for malformed in [
        "GBGP1|uid=0|start=0|end=1|constraint=none|weekdays=1111100|holidays=\n",
        "GBGP1|uid=7|start=0|end=1|constraint=none|weekdays=1111100|holidays=0|\n",
        "GBGP1|uid=7|start=0|end=1|constraint=bogus|weekdays=1111100|holidays=\n",
    ] {
        assert_eq!(
            String::from_utf8_lossy(&run_preview_request(malformed.as_bytes())),
            "GBGP1|status=error|code=malformed_encoding\n"
        );
    }
    let holidays = (0..=MAX_GANTT_HOLIDAYS as i64)
        .map(|day| day.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let too_many = format!(
        "GBGP1|uid=7|start=1|end=1|constraint=none|weekdays=1111100|holidays={holidays}\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&run_preview_request(too_many.as_bytes())),
        "GBGP1|status=error|code=too_large\n"
    );
    let long_reason = format!(
        "GBGP1|uid=7|start=1|end=1|constraint=unsupported:{}|weekdays=1111100|holidays=\n",
        "61".repeat(MAX_GANTT_REASON_BYTES + 1)
    );
    assert_eq!(
        String::from_utf8_lossy(&run_preview_request(long_reason.as_bytes())),
        "GBGP1|status=error|code=too_large\n"
    );
}
