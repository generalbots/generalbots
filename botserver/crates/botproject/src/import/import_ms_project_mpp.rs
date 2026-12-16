use super::*;
use super::mpp_support::MPP_SUPPORT_MATRIX;

/// #3698 — native `.mpp` is a binary container this importer does not read
/// yet. Refusing the format here runs before `ProjectService::import_data`, so
/// an unsupported upload can never create an empty project that looks like a
/// successful import. The message names only the supported alternative.
pub(super) const MPP_UNSUPPORTED_MESSAGE: &str = "Native Microsoft Project (.mpp) files cannot be read here yet. In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created.";

impl ProjectImportService {
    pub(super) fn import_ms_project_mpp<R: Read>(
        &self,
        _reader: R,
        _options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        // Keep the refusal tied to the same version inventory the preview and
        // future decoder will consume; a file extension alone is not support.
        let _known_generations = MPP_SUPPORT_MATRIX.len();
        Err(MPP_UNSUPPORTED_MESSAGE.to_string())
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
            tasks: Option<Vec<JsonTask>>,
        }

        #[derive(Deserialize)]
        struct JsonTask {
            name: String,
            start_date: Option<String>,
            end_date: Option<String>,
            duration: Option<u32>,
            progress: Option<u8>,
        }

        let json_project: JsonProject =
            serde_json::from_str(&content).map_err(|e| format!("Failed to parse JSON: {e}"))?;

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
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
        };

        let mut tasks = Vec::new();
        let mut stats = ImportStats {
            tasks_imported: 0,
            tasks_skipped: 0,
            resources_imported: 0,
            dependencies_imported: 0,
            assignments_imported: 0,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        };

        if let Some(json_tasks) = json_project.tasks {
            for (idx, json_task) in json_tasks.iter().enumerate() {
                let start_date = json_task
                    .start_date
                    .as_ref()
                    .and_then(|s| parse_date_flexible(s))
                    .unwrap_or_else(|| Utc::now().date_naive());

                let end_date = json_task
                    .end_date
                    .as_ref()
                    .and_then(|s| parse_date_flexible(s))
                    .unwrap_or(start_date);

                let task = ProjectTask {
                    id: Uuid::new_v4(),
                    project_id: project.id,
                    parent_id: None,
                    name: json_task.name.clone(),
                    description: None,
                    task_type: TaskType::Task,
                    start_date,
                    end_date,
                    duration_days: json_task.duration.unwrap_or(1),
                    duration_working_minutes: None,
                    percent_complete: json_task.progress.unwrap_or(0),
                    status: TaskStatus::NotStarted,
                    priority: TaskPriority::Normal,
                    assigned_to: Vec::new(),
                    dependencies: Vec::new(),
                    estimated_hours: None,
                    actual_hours: None,
                    cost: None,
                    notes: None,
                    wbs: format!("{}", idx + 1),
                    outline_level: 1,
                    is_milestone: false,
                    is_summary: false,
                    is_critical: false,
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                };

                tasks.push(task);
                stats.tasks_imported += 1;
            }
        }

        let duration = start.elapsed().as_millis() as u64;
        stats.import_duration_ms = duration;

        Ok(ImportResult {
            project,
            tasks,
            resources: Vec::new(),
            assignments: Vec::new(),
            warnings: Vec::new(),
            errors: Vec::new(),
            stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpp_is_refused_before_any_project_is_built() {
        let service = ProjectImportService::new();
        let options = ImportOptions {
            format: ImportFormat::MsProjectMpp,
            ..ImportOptions::default()
        };

        let result = service.import(std::io::empty(), options);

        assert_eq!(result.err(), Some(MPP_UNSUPPORTED_MESSAGE.to_string()));
    }
}
