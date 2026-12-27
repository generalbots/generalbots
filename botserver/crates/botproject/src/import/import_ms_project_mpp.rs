use super::*;
use super::mpp_support::MPP_SUPPORT_MATRIX;
use alterion_mpp_parser::MppError;

/// #3698 / #4267 — an upload that cannot be read must fail before
/// `ProjectService::import_data`, so an unsupported plan can never create an
/// empty project that looks like a successful import. #4267 restores the
/// compiled MPP14 decoder while keeping every unreadable input refused by name.
pub(super) const MPP_UNSUPPORTED_MESSAGE: &str = "This Microsoft Project (.mpp) file cannot be read here. Supported: MPP14 (Microsoft Project 2010 and later). In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created.";
pub(super) const MPP_PASSWORD_MESSAGE: &str = "This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. Remove the password in Microsoft Project, then try again or save it as XML. No project was created.";
pub(super) const MPP_NOT_COMPOUND_MESSAGE: &str = "This file is not a Microsoft Project (.mpp) compound document. It may be renamed or damaged. In Microsoft Project, choose File > Save As > XML. No project was created.";
pub(super) const MPP_TRUNCATED_MESSAGE: &str = "This Microsoft Project (.mpp) file is truncated or incomplete. Open it in Microsoft Project and save it again, or choose File > Save As > XML. No project was created.";
pub(super) const MPP_PARSE_FAILED_MESSAGE: &str = "This Microsoft Project (.mpp) file could not be read. In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created.";

/// An OLE Compound File always starts with this signature (MS-CFB).
const CFB_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// A compound file carries a full 512-byte header. Anything shorter is a
/// truncated upload, not a plan that can be parsed.
const CFB_HEADER_BYTES: usize = 512;

impl ProjectImportService {
    /// #4267 — read MPP14 (Project 2010 and later) directly. Earlier
    /// generations, password-protected files and damaged containers are named
    /// and refused before any project is built. The container generation is
    /// detected from the file contents, never from the upload extension or the
    /// authoring product branding.
    pub(super) fn import_ms_project_mpp<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Failed to read Microsoft Project (.mpp) content: {error}"))?;

        if bytes.is_empty() {
            return Err(MPP_TRUNCATED_MESSAGE.to_string());
        }
        if bytes.get(..CFB_SIGNATURE.len()) != Some(CFB_SIGNATURE.as_slice()) {
            return Err(MPP_NOT_COMPOUND_MESSAGE.to_string());
        }
        // A compound file carries a full 512-byte header. A signed file
        // shorter than that is a truncated upload, not a plan that can be
        // parsed. Check the signature first so a short renamed text/XML upload
        // is still named as "not a Microsoft Project".
        if bytes.len() < CFB_HEADER_BYTES {
            return Err(MPP_TRUNCATED_MESSAGE.to_string());
        }

        match alterion_mpp_parser::read_from(std::io::Cursor::new(bytes.as_slice())) {
            Ok(plan) => super::mpp_plan::plan_to_import_result(self, plan, options),
            Err(MppError::UnsupportedGeneration { found }) => {
                Err(super::mpp_plan::unsupported_generation_message(&found))
            }
            Err(MppError::PasswordProtected) => Err(MPP_PASSWORD_MESSAGE.to_string()),
            Err(MppError::Malformed(_))
            | Err(MppError::MissingStream(_))
            | Err(MppError::NotCompound(_)) => Err(MPP_PARSE_FAILED_MESSAGE.to_string()),
            Err(error) => {
                let supported = MPP_SUPPORT_MATRIX
                    .iter()
                    .find(|entry| entry.read)
                    .map(|entry| entry.id)
                    .unwrap_or("none");
                log::warn!(
                    "Microsoft Project (.mpp) import refused after container validation (supported={supported}, authoring={}): {error}",
                    super::mpp_support::authoring_build_summary()
                );
                Err(MPP_UNSUPPORTED_MESSAGE.to_string())
            }
        }
    }

    pub(super) fn import_json<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        let start = std::time::Instant::now();
        let mut content = String::new();
        reader
            .read_to_string(&mut content)
            .map_err(|e| format!("Failed to read JSON content: {e}"))?;

        #[derive(Deserialize)]
        struct JsonProject {
            name: String,
            description: Option<String>,
            start_date: Option<String>,
            #[serde(default)]
            status_date: Option<String>,
            #[serde(default)]
            source_plan_id: Option<String>,
            #[serde(default)]
            source_plan_uid: Option<i64>,
            #[serde(default)]
            settings: Option<ProjectSettings>,
            #[serde(default)]
            baselines: Option<Vec<ProjectBaselineSlot>>,
            tasks: Option<Vec<JsonTask>>,
        }

        #[derive(Deserialize)]
        struct JsonTask {
            #[serde(default)]
            id: Option<Uuid>,
            name: String,
            #[serde(default)]
            description: Option<String>,
            #[serde(default)]
            notes: Option<String>,
            #[serde(default)]
            parent_id: Option<Uuid>,
            #[serde(default)]
            source_plan_id: Option<String>,
            #[serde(default)]
            source_uid: Option<i64>,
            #[serde(default)]
            sibling_order: Option<u32>,
            start_date: Option<String>,
            end_date: Option<String>,
            duration: Option<u32>,
            #[serde(default)]
            duration_working_minutes: Option<u32>,
            #[serde(default)]
            start_datetime: Option<String>,
            #[serde(default)]
            end_datetime: Option<String>,
            #[serde(default)]
            elapsed_duration: bool,
            #[serde(default)]
            calendar_uid: Option<i32>,
            #[serde(default)]
            task_mode: Option<TaskMode>,
            #[serde(default)]
            constraint_type: Option<TaskConstraintType>,
            #[serde(default)]
            constraint_date: Option<String>,
            #[serde(default)]
            deadline: Option<String>,
            #[serde(default)]
            is_manual: Option<bool>,
            progress: Option<u8>,
            #[serde(default)]
            wbs: Option<String>,
            #[serde(default)]
            outline_level: Option<u32>,
            #[serde(default)]
            is_summary: Option<bool>,
            #[serde(default)]
            is_milestone: Option<bool>,
            #[serde(default)]
            actual_start: Option<String>,
            #[serde(default)]
            actual_finish: Option<String>,
            #[serde(default)]
            actual_hours: Option<f32>,
            #[serde(default)]
            remaining_duration_days: Option<u32>,
            #[serde(default)]
            remaining_work_hours: Option<f32>,
            #[serde(default)]
            physical_percent_complete: Option<u8>,
            #[serde(default)]
            percent_work_complete: Option<u8>,
            #[serde(default)]
            actual_work: Vec<DailyActualWork>,
            #[serde(default)]
            fixed_cost: Option<f64>,
            #[serde(default)]
            dependencies: Vec<TaskDependency>,
        }

        let json_project: JsonProject =
            serde_json::from_str(&content).map_err(|e| format!("Failed to parse JSON: {e}"))?;

        let mut settings = json_project.settings.unwrap_or_default();
        settings.source_kind = Some("json".to_string());
        if settings.source_plan_id.is_none() {
            settings.source_plan_id = json_project
                .source_plan_id
                .clone()
                .or_else(|| {
                    json_project
                        .tasks
                        .as_ref()
                        .and_then(|tasks| {
                            tasks
                                .iter()
                                .find_map(|task| task.source_plan_id.clone())
                        })
                });
        }
        if settings.source_plan_uid.is_none() {
            settings.source_plan_uid = json_project.source_plan_uid;
        }

        let project = Project {
            id: Uuid::new_v4(),
            organization_id: options.organization_id,
            name: json_project.name,
            description: json_project.description,
            start_date: json_project
                .start_date
                .as_ref()
                .and_then(|s| parse_date_flexible(s))
                .unwrap_or_else(|| Utc::now().date_naive()),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: options.owner_id,
            created_at: Utc::now(),
            status_date: json_project
                .status_date
                .as_ref()
                .and_then(|s| parse_date_flexible(s)),
            revision: 0,
            baselines: json_project.baselines.unwrap_or_default(),
            reporting_publications: Vec::new(),
            revision_rollbacks: Vec::new(),
            updated_at: Utc::now(),
            settings,
        };

        let mut tasks = Vec::new();
        let mut warnings = Vec::new();
        let mut stats = ImportStats {
            tasks_imported: 0,
            tasks_skipped: 0,
            resources_imported: 0,
            dependencies_imported: 0,
            assignments_imported: 0,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        };
        let mut old_id_map: HashMap<Uuid, Uuid> = HashMap::new();
        let mut raw_parent_ids: Vec<Option<Uuid>> = Vec::new();

        if let Some(json_tasks) = json_project.tasks {
            for (idx, json_task) in json_tasks.iter().enumerate() {
                let start_datetime = json_task
                    .start_datetime
                    .as_ref()
                    .and_then(|s| parse_ms_date_time(s));
                let end_datetime = json_task
                    .end_datetime
                    .as_ref()
                    .and_then(|s| parse_ms_date_time(s));
                let start_date = start_datetime
                    .map(|value| value.date())
                    .or_else(|| {
                        json_task
                            .start_date
                            .as_ref()
                            .and_then(|s| parse_date_flexible(s))
                    })
                    .unwrap_or_else(|| Utc::now().date_naive());

                let end_date = end_datetime
                    .map(|value| value.date())
                    .or_else(|| {
                        json_task
                            .end_date
                            .as_ref()
                            .and_then(|s| parse_date_flexible(s))
                    })
                    .unwrap_or(start_date);

                let percent_complete = json_task.progress.unwrap_or(0).min(100);
                let task_mode = json_task.task_mode.unwrap_or_else(|| {
                    if json_task.is_manual == Some(true) {
                        TaskMode::Manual
                    } else {
                        TaskMode::Auto
                    }
                });
                let constraint_type = json_task.constraint_type.unwrap_or_default();
                let constraint_date = json_task
                    .constraint_date
                    .as_ref()
                    .and_then(|s| parse_date_flexible(s));
                let deadline = json_task
                    .deadline
                    .as_ref()
                    .and_then(|s| parse_date_flexible(s));
                let task_id = Uuid::new_v4();
                if let Some(old_id) = json_task.id {
                    old_id_map.insert(old_id, task_id);
                }
                raw_parent_ids.push(json_task.parent_id);
                let task = ProjectTask {
                    id: task_id,
                    project_id: project.id,
                    parent_id: None,
                    name: json_task.name.clone(),
                    description: json_task.description.clone(),
                    task_type: if json_task.is_milestone.unwrap_or(false) {
                        TaskType::Milestone
                    } else if json_task.is_summary.unwrap_or(false) {
                        TaskType::Summary
                    } else {
                        TaskType::Task
                    },
                    start_date,
                    end_date,
                    duration_days: json_task.duration.unwrap_or(1),
                    duration_working_minutes: json_task.duration_working_minutes,
                    percent_complete,
                    status: if percent_complete >= 100 {
                        TaskStatus::Completed
                    } else if percent_complete > 0 {
                        TaskStatus::InProgress
                    } else {
                        TaskStatus::NotStarted
                    },
                    priority: TaskPriority::Normal,
                    assigned_to: Vec::new(),
                    dependencies: json_task.dependencies.clone(),
                    estimated_hours: None,
                    actual_hours: json_task.actual_hours,
                    cost: None,
                    notes: json_task.notes.clone(),
                    wbs: json_task
                        .wbs
                        .clone()
                        .unwrap_or_else(|| format!("{}", idx + 1)),
                    outline_level: json_task.outline_level.unwrap_or(1).max(1),
                    is_milestone: json_task.is_milestone.unwrap_or(false),
                    is_summary: json_task.is_summary.unwrap_or(false),
                    is_critical: false,
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                    actual_start: json_task
                        .actual_start
                        .as_ref()
                        .and_then(|s| parse_date_flexible(s)),
                    actual_finish: json_task
                        .actual_finish
                        .as_ref()
                        .and_then(|s| parse_date_flexible(s)),
                    remaining_duration_days: json_task.remaining_duration_days,
                    remaining_work_hours: json_task.remaining_work_hours,
                    physical_percent_complete: json_task.physical_percent_complete,
                    percent_work_complete: json_task.percent_work_complete,
                    actual_work: json_task.actual_work.clone(),
                    fixed_cost: json_task.fixed_cost,
                    is_manual: Some(task_mode == TaskMode::Manual),
                    meta: TaskMeta {
                        source: SourceIdentity {
                            source_plan_id: json_task
                                .source_plan_id
                                .clone()
                                .or_else(|| project.settings.source_plan_id.clone()),
                            source_uid: json_task
                                .source_uid
                                .or(Some((idx as i64).saturating_add(1))),
                            sibling_order: json_task.sibling_order.or(Some(idx as u32)),
                        },
                        start_datetime,
                        end_datetime,
                        elapsed_duration: json_task.elapsed_duration,
                        calendar_uid: json_task.calendar_uid,
                        raw_source_duration: None,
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

        for (index, task) in tasks.iter_mut().enumerate() {
            let raw_parent = raw_parent_ids.get(index).copied().flatten();
            task.parent_id = raw_parent.and_then(|old| old_id_map.get(&old).copied());
            let mut remapped = Vec::new();
            for mut dependency in std::mem::take(&mut task.dependencies) {
                if let Some(mapped) = old_id_map.get(&dependency.predecessor_id).copied() {
                    dependency.predecessor_id = mapped;
                    remapped.push(dependency);
                } else if old_id_map.is_empty() {
                    remapped.push(dependency);
                } else {
                    warnings.push(ImportWarning {
                        code: "UNRESOLVED_PREDECESSOR".to_string(),
                        message: format!(
                            "Task '{}' references predecessor {} that is not in the imported file.",
                            task.name, dependency.predecessor_id
                        ),
                        source_element: Some(format!("Task {}", task.wbs)),
                        suggested_action: Some(
                            "The unresolved dependency was skipped.".to_string(),
                        ),
                    });
                }
            }
            task.dependencies = remapped;
        }
        let has_explicit_parents = tasks.iter().any(|task| task.parent_id.is_some());
        let missing_sibling_order = tasks
            .iter()
            .any(|task| task.meta.source.sibling_order.is_none());
        if has_explicit_parents {
            if missing_sibling_order {
                self.assign_sibling_order(&mut tasks);
            }
        } else {
            self.resolve_task_hierarchy(&mut tasks);
        }

        // #4276 — disclose unsupported combination rules before the imported
        // plan is applied; the warnings travel with the import result.
        for task in &tasks {
            let manual = task.meta.task_mode == Some(TaskMode::Manual)
                || (task.meta.task_mode.is_none() && task.is_manual == Some(true));
            let has_constraint = matches!(
                task.meta.constraint_type,
                Some(value) if value != TaskConstraintType::AsSoonAsPossible
            );
            if manual && (has_constraint || !task.dependencies.is_empty()) {
                warnings.push(ImportWarning {
                    code: "SCHEDULE_COMBINATION_UNSUPPORTED".to_string(),
                    message: format!(
                        "Task '{}' is manually scheduled; its stored dates are preserved and its constraint/link rules are not applied automatically.",
                        task.name
                    ),
                    source_element: Some(format!("Task {}", task.wbs)),
                    suggested_action: Some(
                        "Switch the task to auto scheduled to let links and constraints move it."
                            .to_string(),
                    ),
                });
            }
        }

        let duration = start.elapsed().as_millis() as u64;
        stats.import_duration_ms = duration;

        Ok(ImportResult {
            project,
            tasks,
            resources: Vec::new(),
            assignments: Vec::new(),
            warnings,
            errors: Vec::new(),
            stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mpp_options() -> ImportOptions {
        ImportOptions {
            format: ImportFormat::MsProjectMpp,
            ..ImportOptions::default()
        }
    }

    #[test]
    fn an_empty_upload_is_refused_as_truncated_before_any_project_is_built() {
        let service = ProjectImportService::new();

        let result = service.import(std::io::empty(), mpp_options());

        assert_eq!(result.err(), Some(MPP_TRUNCATED_MESSAGE.to_string()));
    }

    #[test]
    fn a_file_without_the_compound_signature_is_refused_by_name() {
        let service = ProjectImportService::new();
        let bytes = vec![0u8; CFB_HEADER_BYTES];

        let result = service.import(bytes.as_slice(), mpp_options());

        assert_eq!(result.err(), Some(MPP_NOT_COMPOUND_MESSAGE.to_string()));
    }

    #[test]
    fn a_damaged_compound_container_is_refused_without_a_project() {
        let service = ProjectImportService::new();
        let mut bytes = vec![0u8; CFB_HEADER_BYTES];
        bytes[..CFB_SIGNATURE.len()].copy_from_slice(&CFB_SIGNATURE);

        let result = service.import(bytes.as_slice(), mpp_options());

        assert_eq!(result.err(), Some(MPP_PARSE_FAILED_MESSAGE.to_string()));
    }

    #[test]
    fn a_legacy_generation_names_the_supported_version_and_xml_route() {
        let message = super::super::mpp_plan::unsupported_generation_message(
            "MPP12 (Project 2007)",
        );

        assert!(message.contains("MPP12 (Project 2007)"), "{message}");
        assert!(message.contains(crate::import::mpp_plan::MPP_SUPPORTED_VERSIONS), "{message}");
        assert!(message.contains("File > Save As > XML"), "{message}");
        assert!(message.contains("No project was created"), "{message}");
    }
}
