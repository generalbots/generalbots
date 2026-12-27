use super::*;

use super::import_xml_fidelity::FidelityReport;
use super::ms_project_calendar::CalendarSummary;

impl ProjectImportService {
    pub(super) fn import_ms_project_xml<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        let mut xml_content = String::new();
        reader
            .read_to_string(&mut xml_content)
            .map_err(|e| format!("Failed to read XML content: {e}"))?;

        if let Err(error) = super::mspdi_format::validate_mspdi_document(&xml_content) {
            return Err(format!(
                "Unsupported Project XML: {error}. No project was created."
            ));
        }

        // #3576 — refuse an oversized task list before `quick_xml` allocates
        // the document tree, not just after the parse.
        if let Err(error) = super::preflight_ms_project_xml(&xml_content) {
            return Err(error.message());
        }

        let ms_project: MsProjectXml = quick_xml::de::from_str(&xml_content)
            .map_err(|e| format!("Failed to parse MS Project XML: {e}"))?;

        let mut warnings = Vec::new();
        let errors = Vec::new();
        let mut stats = ImportStats {
            tasks_imported: 0,
            tasks_skipped: 0,
            resources_imported: 0,
            dependencies_imported: 0,
            assignments_imported: 0,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        };

        let mut fidelity = FidelityReport::default();
        fidelity.scan_unsupported_tags(&xml_content);
        stats.custom_fields_imported = fidelity.custom_field_count() as u32;

        let resource_calendar_uids = ms_project
            .resources
            .as_ref()
            .map(|resources| {
                resources
                    .resource
                    .iter()
                    .filter_map(|resource| resource.calendar_uid)
                    .filter(|uid| *uid > 0)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let declared_hours = ms_project.hours_per_day.or_else(|| {
            ms_project
                .minutes_per_day
                .filter(|minutes| *minutes > 0)
                .map(|minutes| minutes as f32 / 60.0)
        });
        let source_plan_uid = ms_project
            .source_plan_uid
            .or(ms_project.uid)
            .filter(|uid| *uid != 0);
        let source_plan_id = ms_project
            .source_plan_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| {
                ms_project
                    .guid
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| format!("ms-project-guid:{value}"))
            })
            .or_else(|| source_plan_uid.map(|uid| format!("ms-project-uid:{uid}")));

        let calendar = CalendarSummary::from_project(
            declared_hours,
            ms_project.calendar_uid,
            ms_project.calendars.as_ref(),
            &resource_calendar_uids,
            source_plan_id.as_deref(),
        );
        fidelity.apply_calendar(&calendar);
        let hours_per_day = calendar.hours_per_day;
        let day_minutes = f64::from(hours_per_day.max(0.1)) * 60.0;

        let project_name = ms_project
            .title
            .or(ms_project.name)
            .unwrap_or_else(|| "Imported Project".to_string());

        let start_datetime = ms_project
            .start_date
            .as_ref()
            .and_then(|s| parse_ms_date_time(s));
        let start_date = start_datetime
            .map(|value| value.date())
            .unwrap_or_else(|| Utc::now().date_naive());
        if ms_project
            .start_date
            .as_deref()
            .map(has_timezone_offset)
            .unwrap_or(false)
        {
            fidelity.note_timezone();
        }

        let finish_datetime = ms_project
            .finish_date
            .as_ref()
            .and_then(|s| parse_ms_date_time(s));
        let end_date = finish_datetime.map(|value| value.date());

        let mut project = Project {
            id: Uuid::new_v4(),
            organization_id: options.organization_id,
            name: project_name,
            description: None,
            start_date,
            end_date,
            status: ProjectStatus::Planning,
            owner_id: options.owner_id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            // #3726 — the project calendar is the only calendar the model can
            // hold: keep its working week, hours per day and identity.
            settings: ProjectSettings {
                working_days: calendar.working_days.clone(),
                hours_per_day,
                source_calendar_uid: calendar.uid,
                source_calendar_name: calendar.name.clone(),
                working_windows: calendar.working_windows.clone(),
                calendar_exceptions: calendar.exceptions.clone(),
                calendars: calendar.calendars.clone(),
                holidays: calendar
                    .exceptions
                    .iter()
                    .filter(|exception| !exception.working)
                    .map(|exception| exception.date)
                    .collect(),
                project_start_datetime: start_datetime,
                project_finish_datetime: finish_datetime,
                schedule_direction: if ms_project.schedule_from_start == Some(false) {
                    ScheduleDirection::Backward
                } else {
                    ScheduleDirection::Forward
                },
                source_plan_id: source_plan_id.clone(),
                source_plan_uid,
                source_kind: Some("ms_project_xml".to_string()),
                // #4274 — internal work-unit contract: percentage points.
                resource_units_version: RESOURCE_UNITS_PERCENT_VERSION,
                preserved_source_xml: fidelity.preserved_elements(),
                ..ProjectSettings::default()
            },
            status_date: ms_project
                .status_date
                .as_ref()
                .and_then(|s| parse_ms_date(s)),
            revision: 0,
            baselines: Vec::new(),
            reporting_publications: Vec::new(),
            revision_rollbacks: Vec::new(),
        };

        let mut tasks = Vec::new();
        let mut task_uid_map: HashMap<i32, Uuid> = HashMap::new();

        if let Some(ms_tasks) = &ms_project.tasks {
            for ms_task in &ms_tasks.task {
                if ms_task.is_null.unwrap_or(false) {
                    continue;
                }

                // #4275 — MS Project reserves task UID 0 for the project
                // summary row. It is represented by the Project itself and is
                // never imported as a duplicate work/summary task.
                if ms_task.uid == 0 {
                    stats.tasks_skipped += 1;
                    warnings.push(ImportWarning {
                        code: "SUMMARY_TASK_UID_ZERO".to_string(),
                        message: "Task UID 0 is the project summary row and is represented by the project itself; it was not imported as a work task.".to_string(),
                        source_element: Some("Task UID 0".to_string()),
                        suggested_action: Some(
                            "Use the project fields for the summary row; child tasks keep their own source UIDs."
                                .to_string(),
                        ),
                    });
                    continue;
                }

                if ms_task.name.is_none()
                    || ms_task.name.as_ref().map(|n| n.is_empty()).unwrap_or(true)
                {
                    stats.tasks_skipped += 1;
                    continue;
                }

                if task_uid_map.contains_key(&ms_task.uid) {
                    stats.tasks_skipped += 1;
                    warnings.push(ImportWarning {
                        code: "DUPLICATE_TASK_UID".to_string(),
                        message: format!(
                            "Task UID {} appears more than once; the later duplicate was skipped.",
                            ms_task.uid
                        ),
                        source_element: Some(format!("Task UID {}", ms_task.uid)),
                        suggested_action: Some(
                            "Give every source task a unique UID before comparing revisions."
                                .to_string(),
                        ),
                    });
                    continue;
                }

                let task_id = Uuid::new_v4();
                task_uid_map.insert(ms_task.uid, task_id);

                let task_start_datetime = ms_task
                    .start
                    .as_ref()
                    .and_then(|s| parse_ms_date_time(s))
                    .or_else(|| {
                        start_datetime.or_else(|| {
                            start_date.and_hms_opt(0, 0, 0)
                        })
                    })
                    .unwrap_or_default();
                let task_start = task_start_datetime.date();
                if ms_task
                    .start
                    .as_deref()
                    .map(has_timezone_offset)
                    .unwrap_or(false)
                {
                    fidelity.note_timezone();
                }

                let is_milestone = ms_task.milestone.unwrap_or(false);
                let elapsed_duration = ms_task.elapsed_duration.unwrap_or(false);
                let duration_minutes = parse_ms_duration_minutes(
                    ms_task.duration.as_deref(),
                    hours_per_day,
                );
                let (mut duration_days, mut duration_working_minutes) = match duration_minutes {
                    Some(minutes) => {
                        fidelity.note_duration(minutes, hours_per_day);
                        let days = if minutes <= 0.0 {
                            0
                        } else {
                            ((minutes / day_minutes).ceil() as u32).max(1)
                        };
                        (days, Some(minutes.round().clamp(0.0, u32::MAX as f64) as u32))
                    }
                    None => {
                        if ms_task.duration.is_some() {
                            fidelity.note_unparsed_duration();
                        }
                        (if is_milestone { 0 } else { 1 }, None)
                    }
                };
                let raw_source_duration = if duration_minutes.is_none() {
                    ms_task.duration.clone()
                } else {
                    None
                };

                let task_calendar = crate::work_time::settings_for_calendar(
                    &project.settings,
                    ms_task.calendar_uid,
                );
                let task_end_datetime = ms_task
                    .finish
                    .as_ref()
                    .and_then(|s| parse_ms_date_time(s))
                    .unwrap_or_else(|| {
                        let minutes = duration_working_minutes
                            .map(f64::from)
                            .unwrap_or(f64::from(duration_days.max(1)) * day_minutes);
                        crate::work_time::add_working_minutes(
                            &task_calendar,
                            task_start_datetime,
                            minutes.round().clamp(0.0, f64::from(u32::MAX)) as u32,
                            elapsed_duration,
                        )
                    });
                let task_end = task_end_datetime.date();
                if duration_working_minutes.is_none() && ms_task.finish.is_some() {
                    let minutes = if elapsed_duration {
                        (task_end_datetime - task_start_datetime).num_minutes().max(0)
                    } else {
                        crate::work_time::working_minutes_between(
                            &task_calendar,
                            task_start_datetime,
                            task_end_datetime,
                        )
                        .max(0)
                    }
                    .clamp(0, i64::from(u32::MAX)) as u32;
                    duration_working_minutes = Some(minutes);
                    duration_days = if minutes == 0 {
                        0
                    } else {
                        ((f64::from(minutes) / day_minutes).ceil() as u32).max(1)
                    };
                }
                if ms_task
                    .finish
                    .as_deref()
                    .map(has_timezone_offset)
                    .unwrap_or(false)
                {
                    fidelity.note_timezone();
                }

                let priority = match ms_task.priority.unwrap_or(500) {
                    0..=200 => TaskPriority::Low,
                    201..=400 => TaskPriority::Normal,
                    401..=700 => TaskPriority::High,
                    _ => TaskPriority::Critical,
                };

                let task_type = if is_milestone {
                    TaskType::Milestone
                } else if ms_task.summary.unwrap_or(false) {
                    TaskType::Summary
                } else {
                    TaskType::Task
                };

                let actual_work: Vec<DailyActualWork> = ms_task
                    .actuals
                    .as_ref()
                    .map(|actuals| {
                        actuals
                            .actual_work_entry
                            .iter()
                            .filter_map(|entry| {
                                let date = entry.date.as_deref().and_then(parse_ms_date)?;
                                let hours = entry.hours.unwrap_or(0.0);
                                Some(DailyActualWork::manual(date, hours))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let actual_hours = parse_ms_work(&ms_task.actual_work, hours_per_day).or_else(|| {
                    if actual_work.is_empty() {
                        None
                    } else {
                        Some(actual_work.iter().map(|entry| entry.hours).sum())
                    }
                });
                let remaining_duration_days = ms_task
                    .remaining_duration
                    .as_deref()
                    .and_then(|value| parse_ms_duration_minutes(Some(value), hours_per_day))
                    .map(|minutes| {
                        if minutes <= 0.0 {
                            0
                        } else {
                            ((minutes / day_minutes).ceil() as u32).max(1)
                        }
                    });
                let physical_percent_complete = ms_task
                    .physical_percent_complete
                    .map(|value| value.clamp(0, 100) as u8);
                let percent_work_complete = ms_task
                    .percent_work_complete
                    .map(|value| value.clamp(0, 100) as u8);

                let task_mode = if ms_task.manual.unwrap_or(false) {
                    TaskMode::Manual
                } else {
                    TaskMode::Auto
                };
                let constraint_type = match ms_task.constraint_type.unwrap_or(0) {
                    1 => TaskConstraintType::AsLateAsPossible,
                    2 => TaskConstraintType::MustStartOn,
                    3 => TaskConstraintType::MustFinishOn,
                    4 => TaskConstraintType::StartNoEarlierThan,
                    5 => TaskConstraintType::StartNoLaterThan,
                    6 => TaskConstraintType::FinishNoEarlierThan,
                    7 => TaskConstraintType::FinishNoLaterThan,
                    _ => TaskConstraintType::AsSoonAsPossible,
                };
                let constraint_date = ms_task
                    .constraint_date
                    .as_deref()
                    .and_then(parse_ms_date);
                let deadline = ms_task.deadline.as_deref().and_then(parse_ms_date);

                let task = ProjectTask {
                    id: task_id,
                    project_id: project.id,
                    parent_id: None,
                    name: ms_task.name.clone().unwrap_or_default(),
                    description: None,
                    task_type,
                    start_date: task_start,
                    end_date: task_end,
                    duration_days,
                    duration_working_minutes,
                    percent_complete: ms_task.percent_complete.unwrap_or(0) as u8,
                    status: if ms_task.percent_complete.unwrap_or(0) >= 100 {
                        TaskStatus::Completed
                    } else if ms_task.percent_complete.unwrap_or(0) > 0 {
                        TaskStatus::InProgress
                    } else {
                        TaskStatus::NotStarted
                    },
                    priority,
                    assigned_to: Vec::new(),
                    dependencies: Vec::new(),
                    estimated_hours: parse_ms_work(&ms_task.work, hours_per_day),
                    actual_hours,
                    cost: ms_task.cost,
                    notes: ms_task.notes.clone(),
                    wbs: ms_task.wbs.clone().unwrap_or_default(),
                    outline_level: ms_task.outline_level.unwrap_or(1) as u32,
                    is_milestone,
                    is_summary: ms_task.summary.unwrap_or(false),
                    is_critical: ms_task.critical.unwrap_or(false),
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                    actual_start: ms_task.actual_start.as_deref().and_then(parse_ms_date),
                    actual_finish: ms_task.actual_finish.as_deref().and_then(parse_ms_date),
                    remaining_duration_days,
                    remaining_work_hours: parse_ms_work(&ms_task.remaining_work, hours_per_day),
                    physical_percent_complete,
                    percent_work_complete,
                    actual_work,
                    fixed_cost: ms_task.fixed_cost,
                    is_manual: Some(task_mode == TaskMode::Manual),
                    meta: TaskMeta {
                        source: SourceIdentity {
                            source_plan_id: source_plan_id.clone(),
                            source_uid: Some(i64::from(ms_task.uid)),
                            sibling_order: None,
                        },
                        start_datetime: Some(task_start_datetime),
                        end_datetime: Some(task_end_datetime),
                        elapsed_duration,
                        calendar_uid: ms_task.calendar_uid.filter(|uid| *uid > 0),
                        raw_source_duration,
                        task_mode: Some(task_mode),
                        constraint_type: Some(constraint_type),
                        constraint_date,
                        deadline,
                        ..TaskMeta::default()
                    },
                };

                tasks.push(task);
                stats.tasks_imported += 1;
            }
        }

        if options.import_dependencies {
            if let Some(ms_tasks) = &ms_project.tasks {
                stats.dependencies_imported = self.import_xml_dependencies(
                    ms_tasks,
                    &task_uid_map,
                    &mut tasks,
                    &mut fidelity,
                    hours_per_day,
                    &mut warnings,
                );
            }
        }

        // #4276 — disclose combination rules before the plan is applied:
        // manual tasks keep their dates and ignore links or automatic
        // constraints, so name each affected task instead of silently dropping
        // the incoming relationship/constraint.
        for task in &tasks {
            let manual = task.meta.task_mode == Some(TaskMode::Manual)
                || (task.meta.task_mode.is_none() && task.is_manual == Some(true));
            if !manual {
                continue;
            }
            let has_constraint = matches!(
                task.meta.constraint_type,
                Some(value) if value != TaskConstraintType::AsSoonAsPossible
            );
            if has_constraint || !task.dependencies.is_empty() {
                warnings.push(ImportWarning {
                    code: "SCHEDULE_COMBINATION_UNSUPPORTED".to_string(),
                    message: format!(
                        "Task '{}' is manually scheduled; its stored dates are preserved and its constraint/link rules are not applied automatically.",
                        task.name
                    ),
                    source_element: Some(format!("Task UID {}", task.wbs)),
                    suggested_action: Some(
                        "Switch the task to auto scheduled to let links and constraints move it."
                            .to_string(),
                    ),
                });
            }
        }

        let mut resources = Vec::new();
        let mut resource_uid_map: HashMap<i32, Uuid> = HashMap::new();

        if options.import_resources {
            if let Some(ms_resources) = &ms_project.resources {
                for ms_resource in &ms_resources.resource {
                    if ms_resource.is_null.unwrap_or(false) {
                        continue;
                    }

                    if ms_resource.name.is_none()
                        || ms_resource
                            .name
                            .as_ref()
                            .map(|n| n.is_empty())
                            .unwrap_or(true)
                    {
                        continue;
                    }

                    if resource_uid_map.contains_key(&ms_resource.uid) {
                        warnings.push(ImportWarning {
                            code: "DUPLICATE_RESOURCE_UID".to_string(),
                            message: format!(
                                "Resource UID {} appears more than once; the later duplicate was skipped.",
                                ms_resource.uid
                            ),
                            source_element: Some(format!("Resource UID {}", ms_resource.uid)),
                            suggested_action: Some(
                                "Give every source resource a unique UID before comparing revisions."
                                    .to_string(),
                            ),
                        });
                        continue;
                    }

                    let resource_id = Uuid::new_v4();
                    resource_uid_map.insert(ms_resource.uid, resource_id);

                    let resource_type = match ms_resource.resource_type.unwrap_or(1) {
                        0 => ResourceType::Material,
                        1 => ResourceType::Work,
                        2 => ResourceType::Cost,
                        _ => ResourceType::Work,
                    };
                    // #4274 — MS Project MaxUnits is a ratio for work
                    // resources (1 = 100%); convert once to internal percent.
                    let max_units = units_from_xml_ratio(
                        ms_resource.max_units.unwrap_or(1.0),
                        resource_type,
                    );

                    let resource = Resource {
                        id: resource_id,
                        project_id: project.id,
                        user_id: options
                            .map_users
                            .get(ms_resource.name.as_ref().unwrap_or(&String::new()))
                            .copied(),
                        name: ms_resource.name.clone().unwrap_or_default(),
                        resource_type,
                        email: ms_resource.email_address.clone(),
                        max_units,
                        standard_rate: Some(
                            ms_resource
                                .standard_rate
                                .unwrap_or(options.default_resource_rate),
                        ),
                        overtime_rate: Some(ms_resource.overtime_rate.unwrap_or(0.0)),
                        cost_per_use: Some(ms_resource.cost_per_use.unwrap_or(0.0)),
                        calendar_id: None,
                        created_at: Utc::now(),
                        meta: ResourceMeta {
                            source: SourceIdentity {
                                source_plan_id: source_plan_id.clone(),
                                source_uid: Some(i64::from(ms_resource.uid)),
                                sibling_order: Some(stats.resources_imported),
                            },
                            calendar_uid: ms_resource.calendar_uid.filter(|uid| *uid > 0),
                            units_version: Some(units_version_for_type(resource_type)),
                            ..ResourceMeta::default()
                        },
                    };

                    resources.push(resource);
                    stats.resources_imported += 1;
                }
            }
        }

        let mut assignments = Vec::new();
        let mut assignment_uids: std::collections::HashSet<i32> = std::collections::HashSet::new();

        if options.import_assignments {
            if let Some(ms_assignments) = &ms_project.assignments {
                for ms_assignment in &ms_assignments.assignment {
                    if !assignment_uids.insert(ms_assignment.uid) {
                        warnings.push(ImportWarning {
                            code: "DUPLICATE_ASSIGNMENT_UID".to_string(),
                            message: format!(
                                "Assignment UID {} appears more than once; the later duplicate was skipped.",
                                ms_assignment.uid
                            ),
                            source_element: Some(format!(
                                "Assignment UID {}",
                                ms_assignment.uid
                            )),
                            suggested_action: Some(
                                "Give every source assignment a unique UID before comparing revisions."
                                    .to_string(),
                            ),
                        });
                        continue;
                    }
                    let task_id = task_uid_map.get(&ms_assignment.task_uid);
                    let resource_id = resource_uid_map.get(&ms_assignment.resource_uid);

                    match (task_id, resource_id) {
                        (Some(tid), Some(rid)) => {
                            let assignment_start_datetime = ms_assignment
                                .start
                                .as_ref()
                                .and_then(|s| parse_ms_date_time(s));
                            let assignment_end_datetime = ms_assignment
                                .finish
                                .as_ref()
                                .and_then(|s| parse_ms_date_time(s));
                            let assignment_start = assignment_start_datetime
                                .map(|value| value.date())
                                .unwrap_or(start_date);
                            let assignment_end = assignment_end_datetime
                                .map(|value| value.date())
                                .unwrap_or(assignment_start);
                            for value in [&ms_assignment.start, &ms_assignment.finish] {
                                if value
                                    .as_deref()
                                    .map(has_timezone_offset)
                                    .unwrap_or(false)
                                {
                                    fidelity.note_timezone();
                                }
                            }

                            let work_parsed = parse_ms_work(&ms_assignment.work, hours_per_day);
                            let work_present = work_parsed.is_some();
                            let work_hours = work_parsed.unwrap_or(0.0);
                            let resource_type = resources
                                .iter()
                                .find(|item| item.id == *rid)
                                .map(|item| item.resource_type)
                                .unwrap_or(ResourceType::Work);
                            // #4274 — MS Project assignment Units is a ratio
                            // for work resources (0.5 = 50%). Missing Units
                            // stays unknown instead of becoming 100%.
                            let units_present = ms_assignment.units.is_some();
                            let units = ms_assignment
                                .units
                                .map(|ratio| units_from_xml_ratio(ratio, resource_type))
                                .unwrap_or(0.0);

                            let assignment = ResourceAssignment {
                                id: Uuid::new_v4(),
                                task_id: *tid,
                                resource_id: *rid,
                                units,
                                work_hours,
                                start_date: assignment_start,
                                end_date: assignment_end,
                                cost: ms_assignment.cost.unwrap_or(0.0),
                                meta: AssignmentMeta {
                                    source: SourceIdentity {
                                        source_plan_id: source_plan_id.clone(),
                                        source_uid: Some(i64::from(ms_assignment.uid)),
                                        sibling_order: Some(stats.assignments_imported),
                                    },
                                    units_version: Some(units_version_for_type(resource_type)),
                                    units_present: Some(units_present),
                                    work_present: Some(work_present),
                                    start_datetime: assignment_start_datetime,
                                    end_datetime: assignment_end_datetime,
                                    ..AssignmentMeta::default()
                                },
                            };

                            if let Some(task) = tasks.iter_mut().find(|t| t.id == *tid) {
                                if !task.assigned_to.contains(rid) {
                                    task.assigned_to.push(*rid);
                                }
                            }

                            assignments.push(assignment);
                            stats.assignments_imported += 1;
                        }
                        _ => {
                            warnings.push(ImportWarning {
                                code: "ASSIGNMENT_REF_MISSING".to_string(),
                                message: format!(
                                    "Assignment {} references missing task or resource",
                                    ms_assignment.uid
                                ),
                                source_element: Some(format!(
                                    "Assignment UID {}",
                                    ms_assignment.uid
                                )),
                                suggested_action: Some("Assignment will be skipped".to_string()),
                            });
                        }
                    }
                }
            }
        }

        // #4278 — preserve approved baseline slots and their revisions on XML
        // exchange. The task-level `<Baseline>` elements are a fallback for
        // files written by Microsoft Project without the ProjectBaselines block.
        if let Some(slots) = &ms_project.baseline_slots {
            for slot in &slots.baseline_slot {
                let slot_number = slot.number.clamp(0, 10) as u8;
                let mut revisions = Vec::new();
                for revision in &slot.revision {
                    let mut baseline_tasks = Vec::new();
                    for baseline_task in &revision.task {
                        let task_id = task_uid_map.get(&baseline_task.task_uid).copied().or_else(|| {
                            baseline_task
                                .uid
                                .as_deref()
                                .and_then(|value| Uuid::parse_str(value).ok())
                                .filter(|id| tasks.iter().any(|task| task.id == *id))
                        });
                        let Some(task_id) = task_id else {
                            continue;
                        };
                        let source_task = tasks.iter().find(|task| task.id == task_id);
                        let start_date = baseline_task
                            .start
                            .as_deref()
                            .and_then(parse_ms_date)
                            .or_else(|| source_task.map(|task| task.start_date))
                            .unwrap_or(project.start_date);
                        let end_date = baseline_task
                            .finish
                            .as_deref()
                            .and_then(parse_ms_date)
                            .or_else(|| source_task.map(|task| task.end_date))
                            .unwrap_or(start_date);
                        let duration_minutes = baseline_task
                            .duration
                            .as_deref()
                            .and_then(|value| parse_ms_duration_minutes(Some(value), hours_per_day));
                        let duration_days = duration_minutes
                            .map(|minutes| {
                                if minutes <= 0.0 {
                                    0
                                } else {
                                    ((minutes / day_minutes).ceil() as u32).max(1)
                                }
                            })
                            .unwrap_or_else(|| source_task.map(|task| task.duration_days).unwrap_or(1));
                        let time_phased = baseline_task
                            .time_phased
                            .iter()
                            .filter_map(|entry| {
                                let date = entry.date.as_deref().and_then(parse_ms_date)?;
                                Some(TimePhasedValue {
                                    date,
                                    planned_work_hours: parse_ms_work(&entry.planned_work, hours_per_day).unwrap_or(0.0),
                                    actual_work_hours: parse_ms_work(&entry.actual_work, hours_per_day).unwrap_or(0.0),
                                    planned_cost: entry.planned_cost.unwrap_or(0.0),
                                    earned_cost: 0.0,
                                    actual_cost: entry.actual_cost.unwrap_or(0.0),
                                })
                            })
                            .collect::<Vec<_>>();
                        baseline_tasks.push(BaselineTask {
                            task_id,
                            name: baseline_task
                                .name
                                .clone()
                                .or_else(|| source_task.map(|task| task.name.clone()))
                                .unwrap_or_default(),
                            wbs: baseline_task
                                .wbs
                                .clone()
                                .or_else(|| source_task.map(|task| task.wbs.clone()))
                                .unwrap_or_default(),
                            outline_level: baseline_task
                                .outline_level
                                .map(|value| value.max(1) as u32)
                                .or_else(|| source_task.map(|task| task.outline_level))
                                .unwrap_or(1),
                            start_date,
                            end_date,
                            duration_days,
                            duration_working_minutes: duration_minutes
                                .map(|minutes| minutes.round().clamp(0.0, u32::MAX as f64) as u32),
                            work_hours: parse_ms_work(&baseline_task.work, hours_per_day).unwrap_or(0.0),
                            actual_hours: parse_ms_work(&baseline_task.actual_work, hours_per_day).unwrap_or(0.0),
                            cost: baseline_task.cost.unwrap_or(0.0),
                            percent_complete: baseline_task.percent_complete.unwrap_or(0).clamp(0, 100) as u8,
                            is_summary: baseline_task.summary.unwrap_or(false),
                            is_milestone: baseline_task.milestone.unwrap_or(false),
                            time_phased,
                        });
                    }
                    let mut baseline_assignments = Vec::new();
                    for assignment in &revision.assignment {
                        let Some(task_id) = task_uid_map.get(&assignment.task_uid).copied() else {
                            continue;
                        };
                        let Some(resource_id) = resource_uid_map.get(&assignment.resource_uid).copied() else {
                            continue;
                        };
                        let start_date = assignment
                            .start
                            .as_deref()
                            .and_then(parse_ms_date)
                            .unwrap_or(project.start_date);
                        let end_date = assignment
                            .finish
                            .as_deref()
                            .and_then(parse_ms_date)
                            .unwrap_or(start_date);
                        let resource = resources.iter().find(|item| item.id == resource_id);
                        let baseline_resource_type = resource
                            .map(|item| item.resource_type)
                            .unwrap_or(ResourceType::Work);
                        baseline_assignments.push(BaselineAssignment {
                            assignment_id: Uuid::new_v4(),
                            task_id,
                            resource_id,
                            resource_name: assignment
                                .resource_name
                                .clone()
                                .or_else(|| resource.map(|item| item.name.clone()))
                                .unwrap_or_default(),
                            units: units_from_xml_ratio(
                                assignment.units.unwrap_or(1.0),
                                baseline_resource_type,
                            ),
                            work_hours: parse_ms_work(&assignment.work, hours_per_day).unwrap_or(0.0),
                            cost: assignment.cost.unwrap_or(0.0),
                            start_date,
                            end_date,
                            standard_rate: resource.and_then(|item| item.standard_rate),
                            overtime_rate: resource.and_then(|item| item.overtime_rate),
                        });
                    }
                    let parse_timestamp = |value: Option<&str>| {
                        value
                            .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
                            .map(|parsed| parsed.with_timezone(&Utc))
                            .unwrap_or_else(Utc::now)
                    };
                    let approved_at = parse_timestamp(revision.approved_at.as_deref());
                    let effective_at = parse_timestamp(revision.effective_at.as_deref());
                    let captured_at = parse_timestamp(revision.captured_at.as_deref());
                    revisions.push(BaselineRevision {
                        id: Uuid::new_v4(),
                        revision: revision.number.max(1) as u32,
                        author: revision.author.clone().unwrap_or_else(|| "Imported".to_string()),
                        reason: revision.reason.clone().unwrap_or_else(|| "Imported baseline".to_string()),
                        approval: BaselineApproval {
                            approved: true,
                            approved_by: revision
                                .approved_by
                                .clone()
                                .unwrap_or_else(|| "Imported".to_string()),
                            approver_id: revision
                                .approver_id
                                .as_deref()
                                .and_then(|value| Uuid::parse_str(value).ok()),
                            approved_at,
                            effective_at,
                        },
                        captured_at,
                        project_start: revision
                            .project_start
                            .as_deref()
                            .and_then(parse_ms_date)
                            .unwrap_or(project.start_date),
                        project_finish: revision.project_finish.as_deref().and_then(parse_ms_date),
                        currency: revision
                            .currency
                            .clone()
                            .unwrap_or_else(|| project.settings.currency.clone()),
                        tasks: baseline_tasks,
                        assignments: baseline_assignments,
                    });
                }
                project.baselines.push(ProjectBaselineSlot {
                    slot: slot_number,
                    name: slot
                        .name
                        .clone()
                        .unwrap_or_else(|| baseline_slot_name(slot_number)),
                    revisions,
                });
            }
        } else if let Some(ms_tasks) = &ms_project.tasks {
            let mut baseline_tasks = Vec::new();
            for ms_task in &ms_tasks.task {
                let Some(task_id) = task_uid_map.get(&ms_task.uid).copied() else {
                    continue;
                };
                for baseline in &ms_task.baseline {
                    let start_date = baseline
                        .start
                        .as_deref()
                        .and_then(parse_ms_date)
                        .or_else(|| tasks.iter().find(|task| task.id == task_id).map(|task| task.start_date));
                    let end_date = baseline
                        .finish
                        .as_deref()
                        .and_then(parse_ms_date)
                        .or_else(|| tasks.iter().find(|task| task.id == task_id).map(|task| task.end_date));
                    let Some(start_date) = start_date else {
                        continue;
                    };
                    let end_date = end_date.unwrap_or(start_date);
                    let duration_minutes = baseline
                        .duration
                        .as_deref()
                        .and_then(|value| parse_ms_duration_minutes(Some(value), hours_per_day));
                    let source_task = tasks.iter().find(|task| task.id == task_id);
                    baseline_tasks.push((
                        baseline.number.clamp(0, 10) as u8,
                        BaselineTask {
                            task_id,
                            name: source_task.map(|task| task.name.clone()).unwrap_or_default(),
                            wbs: source_task.map(|task| task.wbs.clone()).unwrap_or_default(),
                            outline_level: source_task.map(|task| task.outline_level).unwrap_or(1),
                            start_date,
                            end_date,
                            duration_days: duration_minutes
                                .map(|minutes| {
                                    if minutes <= 0.0 {
                                        0
                                    } else {
                                        ((minutes / day_minutes).ceil() as u32).max(1)
                                    }
                                })
                                .unwrap_or(1),
                            duration_working_minutes: duration_minutes
                                .map(|minutes| minutes.round().clamp(0.0, u32::MAX as f64) as u32),
                            work_hours: parse_ms_work(&baseline.work, hours_per_day).unwrap_or(0.0),
                            actual_hours: parse_ms_work(&baseline.actual_work, hours_per_day).unwrap_or(0.0),
                            cost: baseline.cost.unwrap_or(0.0),
                            percent_complete: source_task.map(|task| task.percent_complete).unwrap_or(0),
                            is_summary: source_task.map(|task| task.is_summary).unwrap_or(false),
                            is_milestone: source_task.map(|task| task.is_milestone).unwrap_or(false),
                            time_phased: Vec::new(),
                        },
                    ));
                }
            }
            if !baseline_tasks.is_empty() {
                let now = Utc::now();
                for slot_number in 0..=10u8 {
                    let slot_tasks: Vec<BaselineTask> = baseline_tasks
                        .iter()
                        .filter(|(slot, _)| *slot == slot_number)
                        .map(|(_, task)| task.clone())
                        .collect();
                    if slot_tasks.is_empty() {
                        continue;
                    }
                    project.baselines.push(ProjectBaselineSlot {
                        slot: slot_number,
                        name: baseline_slot_name(slot_number),
                        revisions: vec![BaselineRevision {
                            id: Uuid::new_v4(),
                            revision: 1,
                            author: "Imported".to_string(),
                            reason: "Imported from Microsoft Project XML".to_string(),
                            approval: BaselineApproval {
                                approved: true,
                                approved_by: "Imported".to_string(),
                                approver_id: None,
                                approved_at: now,
                                effective_at: now,
                            },
                            captured_at: now,
                            project_start: project.start_date,
                            project_finish: slot_tasks.iter().map(|task| task.end_date).max(),
                            currency: project.settings.currency.clone(),
                            tasks: slot_tasks,
                            assignments: Vec::new(),
                        }],
                    });
                }
            }
        }

        if let Some(ms_tasks) = &ms_project.tasks {
            for ms_task in &ms_tasks.task {
                let Some(task_id) = task_uid_map.get(&ms_task.uid) else {
                    continue;
                };
                let Some(parent_uid) = ms_task.parent_uid else {
                    continue;
                };
                if parent_uid == 0 {
                    continue;
                }
                match task_uid_map.get(&parent_uid) {
                    Some(parent_id) if parent_id != task_id => {
                        if let Some(task) = tasks.iter_mut().find(|task| task.id == *task_id) {
                            task.parent_id = Some(*parent_id);
                        }
                    }
                    _ => warnings.push(ImportWarning {
                        code: "UNRESOLVED_PARENT".to_string(),
                        message: format!(
                            "Task UID {} references parent UID {} that is not in the plan.",
                            ms_task.uid, parent_uid
                        ),
                        source_element: Some(format!("Task UID {}", ms_task.uid)),
                        suggested_action: Some(
                            "Parent was reconstructed from the outline where possible."
                                .to_string(),
                        ),
                    }),
                }
            }
        }

        for task in &mut tasks {
            if task.meta.source.source_plan_id.is_none() {
                task.meta.source.source_plan_id = source_plan_id.clone();
            }
        }
        for resource in &mut resources {
            if resource.meta.source.source_plan_id.is_none() {
                resource.meta.source.source_plan_id = source_plan_id.clone();
            }
        }
        for assignment in &mut assignments {
            if assignment.meta.source.source_plan_id.is_none() {
                assignment.meta.source.source_plan_id = source_plan_id.clone();
            }
        }

        self.resolve_task_hierarchy(&mut tasks);
        warnings.extend(fidelity.warnings());

        Ok(ImportResult {
            project,
            tasks,
            resources,
            assignments,
            warnings,
            errors,
            stats,
        })
    }
}
