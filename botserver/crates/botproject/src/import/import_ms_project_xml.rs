use super::*;
use crate::types::normalize_labor_currency;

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
        let calendar = CalendarSummary::from_project(
            declared_hours,
            ms_project.calendar_uid,
            ms_project.calendars.as_ref(),
            &resource_calendar_uids,
        );
        fidelity.apply_calendar(&calendar);
        let hours_per_day = calendar.hours_per_day;
        let day_minutes = f64::from(hours_per_day.max(0.1)) * 60.0;

        let project_name = ms_project
            .title
            .or(ms_project.name)
            .unwrap_or_else(|| "Imported Project".to_string());

        let start_date = ms_project
            .start_date
            .as_ref()
            .and_then(|s| parse_ms_date(s))
            .unwrap_or_else(|| Utc::now().date_naive());
        if let Some(minutes) = ms_project
            .start_date
            .as_ref()
            .and_then(|s| minutes_since_midnight(s))
        {
            fidelity.note_project_start(minutes);
        }
        if ms_project
            .start_date
            .as_deref()
            .map(has_timezone_offset)
            .unwrap_or(false)
        {
            fidelity.note_timezone();
        }

        let end_date = ms_project
            .finish_date
            .as_ref()
            .and_then(|s| parse_ms_date(s));
        if ms_project
            .finish_date
            .as_ref()
            .and_then(|s| minutes_since_midnight(s))
            .map(|minutes| minutes != 0)
            .unwrap_or(false)
        {
            fidelity.note_task_time();
        }

        let project = Project {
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
                currency: ms_project.currency_code.as_deref().and_then(normalize_labor_currency)
                    .unwrap_or_else(|| ProjectSettings::default().currency),
                source_calendar_uid: calendar.uid,
                source_calendar_name: calendar.name.clone(),
                ..ProjectSettings::default()
            },
        };

        let mut tasks = Vec::new();
        let mut task_uid_map: HashMap<i32, Uuid> = HashMap::new();

        if let Some(ms_tasks) = &ms_project.tasks {
            for ms_task in &ms_tasks.task {
                if ms_task.is_null.unwrap_or(false) {
                    continue;
                }

                if ms_task.name.is_none()
                    || ms_task.name.as_ref().map(|n| n.is_empty()).unwrap_or(true)
                {
                    stats.tasks_skipped += 1;
                    continue;
                }

                let task_id = Uuid::new_v4();
                task_uid_map.insert(ms_task.uid, task_id);

                let task_start = ms_task
                    .start
                    .as_ref()
                    .and_then(|s| parse_ms_date(s))
                    .unwrap_or(start_date);
                if ms_task
                    .start
                    .as_ref()
                    .and_then(|s| minutes_since_midnight(s))
                    .map(|minutes| minutes != 0)
                    .unwrap_or(false)
                {
                    fidelity.note_task_time();
                }
                if ms_task
                    .start
                    .as_deref()
                    .map(has_timezone_offset)
                    .unwrap_or(false)
                {
                    fidelity.note_timezone();
                }

                let is_milestone = ms_task.milestone.unwrap_or(false);
                let duration_minutes = parse_ms_duration_minutes(
                    ms_task.duration.as_deref(),
                    hours_per_day,
                );
                let (duration_days, duration_working_minutes) = match duration_minutes {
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

                let task_end = ms_task
                    .finish
                    .as_ref()
                    .and_then(|s| parse_ms_date(s))
                    .or_else(|| {
                        Some(task_start + chrono::Duration::days(i64::from(duration_days)))
                    })
                    .unwrap_or(task_start);
                if ms_task
                    .finish
                    .as_ref()
                    .and_then(|s| minutes_since_midnight(s))
                    .map(|minutes| minutes != 0)
                    .unwrap_or(false)
                {
                    fidelity.note_task_time();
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
                    estimated_hours: parse_ms_work(&ms_task.work),
                    actual_hours: None,
                    cost: ms_task.cost,
                    notes: ms_task.notes.clone(),
                    wbs: ms_task.wbs.clone().unwrap_or_default(),
                    outline_level: ms_task.outline_level.unwrap_or(1) as u32,
                    is_milestone,
                    is_summary: ms_task.summary.unwrap_or(false),
                    is_critical: ms_task.critical.unwrap_or(false),
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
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

                    let resource_id = Uuid::new_v4();
                    resource_uid_map.insert(ms_resource.uid, resource_id);

                    let resource_type = match ms_resource.resource_type.unwrap_or(1) {
                        0 => ResourceType::Material,
                        1 => ResourceType::Work,
                        2 => ResourceType::Cost,
                        _ => ResourceType::Work,
                    };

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
                        max_units: ms_resource.max_units.unwrap_or(1.0) as f32,
                        standard_rate: Some(
                            ms_resource
                                .standard_rate
                                .unwrap_or(options.default_resource_rate),
                        ),
                        overtime_rate: ms_resource.overtime_rate,
                        rate_currency: Some(project.settings.currency.clone()),
                        cost_per_use: Some(ms_resource.cost_per_use.unwrap_or(0.0)),
                        calendar_id: None,
                        created_at: Utc::now(),
                    };

                    resources.push(resource);
                    stats.resources_imported += 1;
                }
            }
        }

        let mut assignments = Vec::new();

        if options.import_assignments {
            if let Some(ms_assignments) = &ms_project.assignments {
                for ms_assignment in &ms_assignments.assignment {
                    let task_id = task_uid_map.get(&ms_assignment.task_uid);
                    let resource_id = resource_uid_map.get(&ms_assignment.resource_uid);

                    match (task_id, resource_id) {
                        (Some(tid), Some(rid)) => {
                            let assignment_start = ms_assignment
                                .start
                                .as_ref()
                                .and_then(|s| parse_ms_date(s))
                                .unwrap_or(start_date);

                            let assignment_end = ms_assignment
                                .finish
                                .as_ref()
                                .and_then(|s| parse_ms_date(s))
                                .unwrap_or(assignment_start);
                            for value in [&ms_assignment.start, &ms_assignment.finish] {
                                if value
                                    .as_ref()
                                    .and_then(|s| minutes_since_midnight(s))
                                    .map(|minutes| minutes != 0)
                                    .unwrap_or(false)
                                {
                                    fidelity.note_task_time();
                                }
                            }

                            let work_hours = parse_ms_work(&ms_assignment.work).unwrap_or(0.0);

                            let assignment = ResourceAssignment {
                                id: Uuid::new_v4(),
                                task_id: *tid,
                                resource_id: *rid,
                                units: ms_assignment.units.unwrap_or(1.0) as f32,
                                work_hours,
                                start_date: assignment_start,
                                end_date: assignment_end,
                                cost: ms_assignment.cost.unwrap_or(0.0),
                                labor: None,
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
