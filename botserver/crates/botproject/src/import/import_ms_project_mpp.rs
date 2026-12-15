use super::*;

use alterion_mpp_parser::MppError;

/// #3698 — an upload that cannot be read must fail before
/// `ProjectService::import_data`, so an unsupported plan can never create an
/// empty project that looks like a successful import. #3699 keeps that
/// guarantee for every input this decoder cannot read, and names the one
/// generation it can.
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
    /// #3699 — read MPP14 (Project 2010 and later) directly. Earlier
    /// generations, password-protected files and damaged containers are named
    /// and refused before any project is built.
    pub(super) fn import_ms_project_mpp<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Failed to read Microsoft Project (.mpp) content: {error}"))?;

        if bytes.len() < CFB_HEADER_BYTES {
            return Err(MPP_TRUNCATED_MESSAGE.to_string());
        }
        if bytes.get(..CFB_SIGNATURE.len()) != Some(CFB_SIGNATURE.as_slice()) {
            return Err(MPP_NOT_COMPOUND_MESSAGE.to_string());
        }

        match alterion_mpp_parser::read_from(std::io::Cursor::new(bytes.as_slice())) {
            Ok(plan) => super::mpp_plan::plan_to_import_result(self, plan, options),
            Err(MppError::UnsupportedGeneration { found }) => {
                Err(super::mpp_plan::unsupported_generation_message(&found))
            }
            Err(MppError::PasswordProtected) => Err(MPP_PASSWORD_MESSAGE.to_string()),
            Err(MppError::Malformed(_)) | Err(MppError::MissingStream(_)) => {
                Err(MPP_PARSE_FAILED_MESSAGE.to_string())
            }
            Err(error) => {
                log::warn!(
                    "Microsoft Project (.mpp) import refused after container validation: {error}"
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

        assert_eq!(result.err(), Some(MPP_UNSUPPORTED_MESSAGE.to_string()));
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
