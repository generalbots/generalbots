//! #3576 — bounded project imports that fail before anything is stored.
//!
//! The upload gate bounds the *bytes* of a project file (`UploadClass::
//! ProjectImport`). It cannot bound the *shape*: a 20 MiB XML file can describe
//! a million one-line tasks, and parsing it then materialising every row is
//! what exhausts memory. Docs, Sheets and Slides already pass through the
//! shared admission gate; this module gives the project importer the same
//! "check, then commit" contract at the object level.
//!
//! [`enforce_import_limits`] runs after the parser produced an
//! [`ImportResult`] and **before** `ProjectService::import_data` writes the
//! snapshot. A refusal therefore leaves the service untouched: there is no
//! partial project, no half-inserted task list and no retry that duplicates
//! rows. The error is content-free (counts only), so it is safe to return.

use super::ImportResult;

/// Maximum tasks one import may add. A real MS Project plan stays far below
/// this; the cap exists so a hostile file cannot turn parsing into allocation.
pub const MAX_IMPORT_TASKS: usize = 5_000;
/// Maximum resources one import may add.
pub const MAX_IMPORT_RESOURCES: usize = 1_000;
/// Maximum assignments one import may add.
pub const MAX_IMPORT_ASSIGNMENTS: usize = 10_000;
/// Maximum warnings retained from one import (the rest are summarised).
pub const MAX_IMPORT_WARNINGS: usize = 200;

/// Typed refusal from the object-level import limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimitError {
    pub what: &'static str,
    pub limit: usize,
    pub found: usize,
}

impl ImportLimitError {
    /// Stable, content-free message (no filenames, task names or counts from
    /// the payload beyond the offending collection).
    #[must_use]
    pub fn message(self) -> String {
        format!(
            "Import refused: {} {} exceeds the limit of {}",
            self.found, self.what, self.limit
        )
    }

    /// Stable machine code for the API client.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self.what {
            "tasks" => "project_import_tasks_limit",
            "resources" => "project_import_resources_limit",
            "assignments" => "project_import_assignments_limit",
            "warnings" => "project_import_warnings_limit",
            _ => "project_import_limit",
        }
    }
}

/// Checks the parsed snapshot against the object-level caps.
///
/// Call this **before** the snapshot is stored. Returning `Err` is a complete
/// refusal; the caller must not persist any part of the result.
pub fn enforce_import_limits(result: &ImportResult) -> Result<(), ImportLimitError> {
    enforce_counts(
        result.tasks.len(),
        result.resources.len(),
        result.assignments.len(),
        result.warnings.len(),
    )
}

/// Preflight for MS Project XML, before `quick_xml` materialises the tree.
///
/// `quick_xml::de` allocates the whole document, so a 25 MiB file made of
/// empty `<Task>` elements can exhaust memory before the post-parse check
/// runs. Counting the opening tags is a linear, allocation-free pass that
/// stops the hostile shape at the boundary.
pub fn preflight_ms_project_xml(xml: &str) -> Result<(), ImportLimitError> {
    let tasks = xml.matches("<Task>").count() + xml.matches("<Task ").count();
    if tasks > MAX_IMPORT_TASKS {
        return Err(ImportLimitError {
            what: "tasks",
            limit: MAX_IMPORT_TASKS,
            found: tasks,
        });
    }
    Ok(())
}

/// Pure counter used by the handler and by the tests.
pub fn enforce_counts(
    tasks: usize,
    resources: usize,
    assignments: usize,
    warnings: usize,
) -> Result<(), ImportLimitError> {
    let checks = [
        ("tasks", tasks, MAX_IMPORT_TASKS),
        ("resources", resources, MAX_IMPORT_RESOURCES),
        ("assignments", assignments, MAX_IMPORT_ASSIGNMENTS),
        ("warnings", warnings, MAX_IMPORT_WARNINGS),
    ];
    for (what, found, limit) in checks {
        if found > limit {
            return Err(ImportLimitError {
                what,
                limit,
                found,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
