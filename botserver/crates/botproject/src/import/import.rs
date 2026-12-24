use super::*;

impl ProjectImportService {
    pub fn new() -> Self {
        Self
    }

    pub fn import<R: Read>(
        &self,
        reader: R,
        options: ImportOptions,
    ) -> Result<ImportResult, String> {
        let start_time = std::time::Instant::now();

        let result = match options.format {
            ImportFormat::MsProjectXml => self.import_ms_project_xml(reader, &options),
            ImportFormat::MsProjectMpp => self.import_ms_project_mpp(reader, &options),
            ImportFormat::Csv => self.import_csv(reader, &options),
            ImportFormat::Json => self.import_json(reader, &options),
            ImportFormat::Jira => self.import_generic_json(reader, &options, "Jira"),
            ImportFormat::Asana => self.import_generic_json(reader, &options, "Asana"),
            ImportFormat::Trello => self.import_generic_json(reader, &options, "Trello"),
        };

        result.map(|mut r| {
            r.stats.import_duration_ms = start_time.elapsed().as_millis() as u64;
            r.project.settings.import_key = options.idempotency_key.clone();
            r
        })
    }

    pub(super) fn import_generic_json<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
        source_name: &str,
    ) -> Result<ImportResult, String> {
        let mut content = String::new();
        reader
            .read_to_string(&mut content)
            .map_err(|e| format!("Failed to read {source_name} content: {e}"))?;

        let project = Project {
            id: Uuid::new_v4(),
            organization_id: options.organization_id,
            name: format!("Imported {source_name} Project"),
            description: Some(format!(
                "{source_name} import - manual task mapping may be required"
            )),
            start_date: Utc::now().date_naive(),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: options.owner_id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings {
                source_kind: Some(source_name.to_ascii_lowercase()),
                ..ProjectSettings::default()
            },
            status_date: None,
            revision: 0,
            baselines: Vec::new(),
            reporting_publications: Vec::new(),
            revision_rollbacks: Vec::new(),
        };

        Ok(ImportResult {
            project,
            tasks: Vec::new(),
            resources: Vec::new(),
            assignments: Vec::new(),
            warnings: vec![ImportWarning {
                code: format!("{}_BASIC_IMPORT", source_name.to_uppercase()),
                message: format!("{source_name} import creates a basic project structure. Tasks may need manual adjustment."),
                source_element: None,
                suggested_action: Some("Review and adjust imported tasks as needed".to_string()),
            }],
            errors: Vec::new(),
            stats: ImportStats {
                tasks_imported: 0,
                tasks_skipped: 0,
                resources_imported: 0,
                dependencies_imported: 0,
                assignments_imported: 0,
                custom_fields_imported: 0,
                import_duration_ms: 0,
            },
        })
    }

    /// #4265 / #4275 — outline rows arrive in preorder. Keep a stack of the
    /// open parent rows so a later sibling cannot steal an earlier branch's
    /// children (the old last-seen-id-per-level map attached every earlier
    /// depth-2 row to the last depth-2 row in the whole plan).
    pub(super) fn resolve_task_hierarchy(&self, tasks: &mut [ProjectTask]) {
        let mut stack: Vec<(u32, Uuid)> = Vec::new();
        let mut sibling_counts: HashMap<Option<Uuid>, u32> = HashMap::new();

        for task in tasks.iter_mut() {
            let level = task.outline_level.max(1);
            while matches!(stack.last(), Some((stack_level, _)) if *stack_level >= level) {
                stack.pop();
            }
            let parent = match task.parent_id {
                Some(explicit) => Some(explicit),
                None => stack.last().map(|(_, id)| *id),
            };
            task.parent_id = parent;
            let next_order = sibling_counts.entry(parent).or_insert(0);
            task.meta.source.sibling_order = Some(*next_order);
            *next_order = (*next_order).saturating_add(1);
            stack.push((level, task.id));
        }
    }

    /// #4275 — assign sibling order for explicit parent links without replacing
    /// the parent relationship already present in a JSON/round-trip snapshot.
    pub(super) fn assign_sibling_order(&self, tasks: &mut [ProjectTask]) {
        let mut counts: HashMap<Option<Uuid>, u32> = HashMap::new();
        for task in tasks.iter_mut() {
            let key = match task.parent_id {
                Some(parent) if task.parent_id != Some(task.id) => Some(parent),
                _ => None,
            };
            let next_order = counts.entry(key).or_insert(0);
            task.meta.source.sibling_order = Some(*next_order);
            *next_order = (*next_order).saturating_add(1);
        }
    }
}
