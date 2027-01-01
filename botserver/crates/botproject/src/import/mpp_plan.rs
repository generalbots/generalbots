//! #3699 — normalize a decoded Microsoft Project plan into the typed import
//! model.
//!
//! The binary container is decoded by the `alterion-mpp-parser` crate, which
//! reads MPP14 (Project 2010 and later) and names the older generations so the
//! caller can offer the XML route. This module keeps that crate's model at the
//! edge: nothing below it knows the binary layout, and nothing here invents a
//! date, owner or identifier the file did not carry.
//!
//! The source UID is the stable reference for relationships. Display row
//! numbers and WBS numbering are rebuilt from the outline levels, so a filtered
//! or renumbered plan cannot break a dependency.

use super::*;

use alterion_mpp_parser::{LinkKind, Plan};
use crate::export::mpp_writer_custom::preserved_elements_from_plan;

/// The one binary generation this importer reads directly. Kept in one place so
/// the refusal message, the UI help and the tests cannot drift apart.
pub(super) const MPP_SUPPORTED_VERSIONS: &str = "MPP14 (Microsoft Project 2010 and later)";

/// Honest refusal for a generation the decoder recognises but cannot read.
pub(super) fn unsupported_generation_message(found: &str) -> String {
    format!(
        "{found} cannot be read here. Supported: {MPP_SUPPORTED_VERSIONS}. In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created."
    )
}

fn warning(code: &str, message: impl Into<String>) -> ImportWarning {
    ImportWarning {
        code: code.to_string(),
        message: message.into(),
        source_element: None,
        suggested_action: None,
    }
}

/// Build a stable WBS display number from the outline depth. Source UIDs stay
/// in `task_uid_map`; this value is presentation only.
fn next_wbs(levels: &mut Vec<u32>, level: u32) -> String {
    let level = level.max(1) as usize;
    if levels.len() < level {
        levels.resize(level, 0);
    }
    levels.truncate(level);
    levels[level - 1] = levels[level - 1].saturating_add(1);
    for counter in levels.iter_mut().take(level - 1) {
        if *counter == 0 {
            *counter = 1;
        }
    }
    levels
        .iter()
        .map(|counter| counter.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn dependency_type(kind: LinkKind) -> DependencyType {
    match kind {
        LinkKind::FinishToStart => DependencyType::FinishToStart,
        LinkKind::StartToStart => DependencyType::StartToStart,
        LinkKind::FinishToFinish => DependencyType::FinishToFinish,
        LinkKind::StartToFinish => DependencyType::StartToFinish,
    }
}

/// A summary row owns at least one later, deeper row. Deriving that from the
/// outline levels keeps the hierarchy correct even when the file's own summary
/// flag is absent, and the flag is still honoured when it is present.
fn summary_flags(ordered: &[&alterion_mpp_parser::Task]) -> Vec<bool> {
    ordered
        .iter()
        .enumerate()
        .map(|(index, task)| {
            let level = task.outline_level.unwrap_or(1).max(1);
            // Outline rows are contiguous: the next row is either this task's
            // first child (deeper) or a sibling/summary (same or shallower).
            ordered
                .get(index + 1)
                .map(|next| next.outline_level.unwrap_or(1).max(1) > level)
                .unwrap_or(false)
        })
        .collect()
}

/// The plan's own title when it has one; otherwise a neutral placeholder. The
/// upload name is not substituted for a missing title, so a temporary local file
/// name never becomes the project's permanent name.
fn project_name(plan: &Plan) -> String {
    plan.properties
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "Imported Project".to_string())
}

/// Map a decoded plan onto the existing importer result.
///
/// Any field the project model cannot hold is disclosed in `warnings` instead
/// of being silently dropped. A task without a name or a start date is skipped
/// and named by UID; a missing relationship is skipped and named too.
pub(super) fn plan_to_import_result(
    service: &ProjectImportService,
    plan: Plan,
    options: &ImportOptions,
) -> Result<ImportResult, String> {
    let mut warnings: Vec<ImportWarning> = plan
        .warnings
        .iter()
        .map(|note| warning("MPP_READER_WARNING", note.clone()))
        .collect();

    // The typed project model has no place for these constructs. Disclose the
    // loss once, up front, rather than pretending the plan round-trips.
    warnings.push(warning(
        "MPP_UNSUPPORTED_FIELDS",
        "Baselines, calendar exceptions, additional or resource calendars and time-phased data are not imported. Task and resource custom fields are preserved for native and XML re-export.",
    ));
    warnings.push(warning(
        "MPP_LOSSY_FIELDS",
        "Task priority, cost, work/actual hours, resource type, max units and email are not read from the binary file.",
    ));

    let day_minutes = plan
        .properties
        .minutes_per_day
        .filter(|minutes| *minutes > 0)
        .map(|minutes| minutes as f64)
        .unwrap_or(8.0 * 60.0);
    let hours_per_day = (day_minutes / 60.0) as f32;

    let declared_start = plan.properties.start.map(|value| value.date());
    let ordered = plan.ordered_tasks();
    let first_task_start = ordered
        .iter()
        .filter_map(|task| task.start.map(|value| value.date()))
        .min();
    let project_start = match declared_start.or(first_task_start) {
        Some(date) => date,
        None => {
            return Err(
                "This Microsoft Project (.mpp) file contains no dated task, so a project start cannot be established. Nothing was imported and no project was created. Open the plan in Microsoft Project and save it as XML, then import the XML."
                    .to_string(),
            );
        }
    };
    let summaries = summary_flags(&ordered);
    let (preserved_custom_fields, custom_fields_imported) = preserved_elements_from_plan(&plan);

    let project = Project {
        id: Uuid::new_v4(),
        organization_id: options.organization_id,
        name: project_name(&plan),
        description: None,
        start_date: project_start,
        end_date: None,
        status: ProjectStatus::Planning,
        owner_id: options.owner_id,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings: ProjectSettings {
            source_kind: Some("ms_project_mpp".to_string()),
            hours_per_day,
            project_start_datetime: plan.properties.start,
            resource_units_version: RESOURCE_UNITS_PERCENT_VERSION,
            preserved_source_xml: preserved_custom_fields,
            ..ProjectSettings::default()
        },
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    };

    let mut stats = ImportStats {
        tasks_imported: 0,
        tasks_skipped: 0,
        resources_imported: 0,
        dependencies_imported: 0,
        assignments_imported: 0,
        custom_fields_imported,
        import_duration_ms: 0,
    };

    let mut tasks: Vec<ProjectTask> = Vec::new();
    let mut task_uid_map: HashMap<u32, Uuid> = HashMap::new();
    let mut wbs_levels: Vec<u32> = Vec::new();

    // `Plan::ordered_tasks()` intentionally filters the UID-0 project summary
    // row out of its result, so account for it before walking the ordered rows
    // to keep the skipped count and warning explicit.
    for _ in plan.tasks.iter().filter(|task| task.uid == 0) {
        stats.tasks_skipped += 1;
        warnings.push(warning(
            "MPP_SUMMARY_TASK_UID_ZERO",
            "Task UID 0 is the project summary row and is represented by the project itself; it was not imported as a work task.",
        ));
    }

    for (row, source) in ordered.iter().enumerate() {
        let source = *source;
        let name = match source.name.as_deref().map(str::trim) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => {
                stats.tasks_skipped += 1;
                warnings.push(warning(
                    "MPP_TASK_NO_NAME",
                    format!("Task UID {} has no name and was skipped.", source.uid),
                ));
                continue;
            }
        };

        let start_date = match source.start.map(|value| value.date()).or(declared_start) {
            Some(date) => date,
            None => {
                stats.tasks_skipped += 1;
                warnings.push(warning(
                    "MPP_TASK_NO_START",
                    format!("Task UID {} has no start date and was skipped.", source.uid),
                ));
                continue;
            }
        };

        let is_milestone = source.is_milestone;
        let owns_child = summaries.get(row).copied().unwrap_or(false);
        let is_summary = !is_milestone && (source.is_summary || owns_child);
        let duration_minutes = source
            .duration_minutes
            .unwrap_or(if is_milestone { 0 } else { day_minutes as i64 });
        let duration_days = if duration_minutes <= 0 {
            0
        } else {
            ((duration_minutes as f64 / day_minutes).ceil() as u32).max(1)
        };
        let duration_working_minutes = match source.duration_minutes {
            Some(minutes) => Some(minutes.clamp(0, u32::MAX as i64) as u32),
            None if is_milestone => Some(0),
            None => None,
        };

        let end_date = match source.finish {
            Some(value) => value.date(),
            None => start_date + chrono::Duration::days(i64::from(duration_days.saturating_sub(1))),
        };
        let end_date = end_date.max(start_date);

        let percent_complete = source.percent_complete.unwrap_or(0).min(100);
        let status = match percent_complete {
            0 => TaskStatus::NotStarted,
            100 => TaskStatus::Completed,
            _ => TaskStatus::InProgress,
        };
        let task_type = if is_milestone {
            TaskType::Milestone
        } else if is_summary {
            TaskType::Summary
        } else {
            TaskType::Task
        };

        let outline_level = source.outline_level.unwrap_or(1).max(1);
        if task_uid_map.contains_key(&source.uid) {
            stats.tasks_skipped += 1;
            warnings.push(warning(
                "MPP_DUPLICATE_TASK_UID",
                format!(
                    "Task UID {} appears more than once; the later duplicate was skipped.",
                    source.uid
                ),
            ));
            continue;
        }
        let wbs = next_wbs(&mut wbs_levels, outline_level);
        let task_id = Uuid::new_v4();
        task_uid_map.insert(source.uid, task_id);
        // PostgreSQL JSONB rejects U+0000; RTF notes extracted from real
        // Microsoft Project files can carry a trailing NUL terminator.
        let notes = source
            .notes
            .as_deref()
            .map(|text| text.replace('\0', ""))
            .filter(|text| !text.trim().is_empty());

        tasks.push(ProjectTask {
            id: task_id,
            project_id: project.id,
            parent_id: None,
            name,
            description: None,
            task_type,
            start_date,
            end_date,
            duration_days,
            duration_working_minutes,
            percent_complete,
            status,
            priority: TaskPriority::Normal,
            assigned_to: Vec::new(),
            dependencies: Vec::new(),
            estimated_hours: None,
            actual_hours: None,
            cost: None,
            notes,
            wbs,
            outline_level,
            is_milestone,
            is_summary,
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
            meta: TaskMeta {
                source: SourceIdentity {
                    source_plan_id: None,
                    source_uid: Some(i64::from(source.uid)),
                    sibling_order: None,
                },
                start_datetime: source.start,
                end_datetime: source.finish,
                ..TaskMeta::default()
            },
        });
        stats.tasks_imported += 1;
    }

    let mut task_positions: HashMap<Uuid, usize> = HashMap::new();
    for (index, task) in tasks.iter().enumerate() {
        task_positions.insert(task.id, index);
    }

    if options.import_dependencies {
        for source in &plan.tasks {
            let Some(task_id) = task_uid_map.get(&source.uid) else {
                continue;
            };
            let Some(&task_index) = task_positions.get(task_id) else {
                continue;
            };
            for predecessor in &source.predecessors {
                let Some(predecessor_id) = task_uid_map.get(&predecessor.uid) else {
                    warnings.push(warning(
                        "MPP_PREDECESSOR_MISSING",
                        format!(
                            "Task UID {} references predecessor UID {} that is not in the plan; the link was skipped.",
                            source.uid, predecessor.uid
                        ),
                    ));
                    continue;
                };
                let ticks = predecessor
                    .lag_minutes
                    .saturating_mul(10)
                    .clamp(i32::MIN as i64, i32::MAX as i64)
                    as i32;
                let lag_days = (predecessor.lag_minutes as f64 / day_minutes).round() as i32;
                tasks[task_index].dependencies.push(TaskDependency {
                    predecessor_id: *predecessor_id,
                    dependency_type: dependency_type(predecessor.kind),
                    lag_days,
                    lag_working_ticks: Some(ticks),
                });
                stats.dependencies_imported += 1;
            }
        }
    }

    let mut resources: Vec<Resource> = Vec::new();
    let mut resource_uid_map: HashMap<u32, Uuid> = HashMap::new();

    if options.import_resources {
        for source in &plan.resources {
            if resource_uid_map.contains_key(&source.uid) {
                warnings.push(warning(
                    "MPP_DUPLICATE_RESOURCE_UID",
                    format!(
                        "Resource UID {} appears more than once; the later duplicate was skipped.",
                        source.uid
                    ),
                ));
                continue;
            }
            let name = match source.name.as_deref().map(str::trim) {
                Some(value) if !value.is_empty() => value.to_string(),
                _ => continue,
            };
            let resource_id = Uuid::new_v4();
            resource_uid_map.insert(source.uid, resource_id);
            let user_id = options.map_users.get(name.as_str()).copied();
            resources.push(Resource {
                id: resource_id,
                project_id: project.id,
                user_id,
                name,
                resource_type: ResourceType::Work,
                email: None,
                // #4274 — internal capacity unit is percentage points.
                max_units: 100.0,
                standard_rate: Some(source.standard_rate.unwrap_or(options.default_resource_rate)),
                overtime_rate: None,
                cost_per_use: None,
                calendar_id: None,
                created_at: Utc::now(),
                meta: ResourceMeta {
                    source: SourceIdentity {
                        source_plan_id: None,
                        source_uid: Some(i64::from(source.uid)),
                        sibling_order: Some(stats.resources_imported),
                    },
                    units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
                    ..ResourceMeta::default()
                },
            });
            stats.resources_imported += 1;
        }
    }

    let mut assignments: Vec<ResourceAssignment> = Vec::new();

    if options.import_assignments {
        for booking in &plan.bookings {
            match (
                task_uid_map.get(&booking.task_uid),
                resource_uid_map.get(&booking.resource_uid),
            ) {
                (Some(task_id), Some(resource_id)) => {
                    let (start_date, end_date) = tasks
                        .iter()
                        .find(|task| task.id == *task_id)
                        .map(|task| (task.start_date, task.end_date))
                        .unwrap_or((project_start, project_start));
                    let units_present = booking.units.is_some();
                    // #4274 — binary booking units are ratios (0.5 = 50%).
                    let units = booking
                        .units
                        .map(percent_from_xml_ratio)
                        .unwrap_or(0.0);
                    let work_hours = booking
                        .work_minutes
                        .map(|minutes| minutes as f32 / 60.0)
                        .unwrap_or(0.0);
                    let work_present = booking.work_minutes.is_some();
                    assignments.push(ResourceAssignment {
                        id: Uuid::new_v4(),
                        task_id: *task_id,
                        resource_id: *resource_id,
                        units,
                        work_hours,
                        start_date,
                        end_date,
                        cost: booking.cost.unwrap_or(0.0),
                        meta: AssignmentMeta {
                            source: SourceIdentity {
                                source_plan_id: None,
                                source_uid: Some(i64::from(stats.assignments_imported) + 1),
                                sibling_order: Some(stats.assignments_imported),
                            },
                            units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
                            units_present: Some(units_present),
                            work_present: Some(work_present),
                            ..AssignmentMeta::default()
                        },
                    });
                    if let Some(task) = tasks.iter_mut().find(|task| task.id == *task_id) {
                        if !task.assigned_to.contains(resource_id) {
                            task.assigned_to.push(*resource_id);
                        }
                    }
                    stats.assignments_imported += 1;
                }
                _ => warnings.push(warning(
                    "MPP_ASSIGNMENT_REF_MISSING",
                    format!(
                        "Assignment for task UID {} and resource UID {} references a row that was not imported; it was skipped.",
                        booking.task_uid, booking.resource_uid
                    ),
                )),
            }
        }
    }

    service.resolve_task_hierarchy(&mut tasks);

    let end_date = plan
        .properties
        .finish
        .map(|value| value.date())
        .or_else(|| tasks.iter().map(|task| task.end_date).max());
    let project = Project { end_date, ..project };

    if warnings.len() > MAX_IMPORT_WARNINGS {
        warnings.truncate(MAX_IMPORT_WARNINGS.saturating_sub(1));
        warnings.push(warning(
            "MPP_WARNINGS_TRUNCATED",
            "Additional import notes were omitted.",
        ));
    }

    if let Err(error) = super::limits::enforce_counts(
        tasks.len(),
        resources.len(),
        assignments.len(),
        warnings.len(),
    ) {
        return Err(error.message());
    }

    Ok(ImportResult {
        project,
        tasks,
        resources,
        assignments,
        warnings,
        errors: Vec::new(),
        stats,
    })
}

#[cfg(test)]
#[path = "mpp_plan_tests.rs"]
mod tests;
