//! #3735 — CSV import for project tasks.
//!
//! The first importer split every line on `,`, so a quoted task name such as
//! `"Plan, phase 1"` became two cells and a quoted newline became two tasks.
//! It also ignored the `progress` column that [`crate::export::export_csv`]
//! writes, so an exported project came back with every task at 0 %.
//!
//! This module parses the whole document with [`csv`] — commas, newlines and
//! `""` escapes stay inside their field — and reads the same header names the
//! exporter emits. Rows that cannot be read are skipped and counted, never
//! turned into partial tasks.

use super::*;

/// Header cells are matched case-insensitively; spaces and dashes are folded to
/// underscores so `"Percent Complete"` and `percent-complete` both resolve.
fn normalise_header(raw: &str) -> String {
    raw.trim_start_matches('\u{feff}')
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-'], "_")
}

fn column_index(headers: &[String], aliases: &[&str]) -> Option<usize> {
    headers
        .iter()
        .position(|header| aliases.contains(&header.as_str()))
}

fn cell(record: &csv::StringRecord, index: Option<usize>) -> Option<&str> {
    index
        .and_then(|i| record.get(i))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Reads `40`, `40%` or `40.0` and clamps to the `u8` percentage range. A value
/// outside the column's contract is ignored, leaving the task at its default.
fn parse_percent(raw: &str) -> Option<u8> {
    let value = raw.trim().strip_suffix('%').unwrap_or(raw).trim();
    let parsed = value.parse::<f64>().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(parsed.clamp(0.0, 100.0).round() as u8)
}

fn status_for(percent: u8) -> TaskStatus {
    match percent {
        0 => TaskStatus::NotStarted,
        100 => TaskStatus::Completed,
        _ => TaskStatus::InProgress,
    }
}

impl ProjectImportService {
    pub(super) fn import_csv<R: Read>(
        &self,
        mut reader: R,
        options: &ImportOptions,
    ) -> Result<ImportResult, String> {
        let mut content = String::new();
        reader
            .read_to_string(&mut content)
            .map_err(|e| format!("Failed to read CSV content: {e}"))?;

        let project = Project {
            id: Uuid::new_v4(),
            organization_id: options.organization_id,
            name: "Imported CSV Project".to_string(),
            description: None,
            start_date: Utc::now().date_naive(),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: options.owner_id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings {
                source_kind: Some("csv".to_string()),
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
            custom_fields_imported: 0,
            import_duration_ms: 0,
        };

        if content.trim().is_empty() {
            return Ok(ImportResult {
                project,
                tasks: Vec::new(),
                resources: Vec::new(),
                assignments: Vec::new(),
                warnings: vec![ImportWarning {
                    code: "EMPTY_CSV".to_string(),
                    message: "CSV file is empty".to_string(),
                    source_element: None,
                    suggested_action: None,
                }],
                errors: Vec::new(),
                stats,
            });
        }

        let mut csv_reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .flexible(true)
            .from_reader(content.as_bytes());

        let headers: Vec<String> = match csv_reader.headers() {
            Ok(headers) => headers
                .iter()
                .map(normalise_header)
                .collect(),
            Err(_) => return Err("Failed to parse the CSV header row".to_string()),
        };

        let name_idx = column_index(&headers, &["name", "task", "task_name"]);
        let start_idx = column_index(&headers, &["start", "start_date"]);
        let end_idx = column_index(&headers, &["end", "finish", "end_date", "finish_date"]);
        let duration_idx = column_index(&headers, &["duration", "duration_days"]);
        let progress_idx = column_index(
            &headers,
            &[
                "progress",
                "percent",
                "percent_complete",
                "percentage",
                "completion",
                "complete",
            ],
        );

        let mut tasks = Vec::new();
        for record in csv_reader.records() {
            let record = match record {
                Ok(record) => record,
                Err(_) => {
                    stats.tasks_skipped += 1;
                    continue;
                }
            };

            let name = match name_idx {
                Some(index) => match cell(&record, Some(index)) {
                    Some(value) => value.to_string(),
                    None => {
                        stats.tasks_skipped += 1;
                        continue;
                    }
                },
                // A plan without a name column still imports, as before.
                None => format!("Task {}", tasks.len() + 1),
            };

            let start_date = cell(&record, start_idx)
                .and_then(parse_date_flexible)
                .unwrap_or_else(|| Utc::now().date_naive());
            let end_date = cell(&record, end_idx)
                .and_then(parse_date_flexible)
                .unwrap_or(start_date);
            let duration_days = cell(&record, duration_idx)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            let percent_complete = cell(&record, progress_idx)
                .and_then(parse_percent)
                .unwrap_or(0);

            let source_uid = (tasks.len() as i64).saturating_add(1);
            tasks.push(ProjectTask {
                id: Uuid::new_v4(),
                project_id: project.id,
                parent_id: None,
                name,
                description: None,
                task_type: TaskType::Task,
                start_date,
                end_date,
                duration_days,
                duration_working_minutes: None,
                percent_complete,
                status: status_for(percent_complete),
                priority: TaskPriority::Normal,
                assigned_to: Vec::new(),
                dependencies: Vec::new(),
                estimated_hours: None,
                actual_hours: None,
                cost: None,
                notes: None,
                wbs: (tasks.len() + 1).to_string(),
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
                meta: TaskMeta {
                    source: SourceIdentity {
                        source_plan_id: None,
                        source_uid: Some(source_uid),
                        sibling_order: Some((source_uid - 1) as u32),
                    },
                    ..TaskMeta::default()
                },
            });
            stats.tasks_imported += 1;
        }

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
#[path = "import_csv_tests.rs"]
mod import_csv_tests;
