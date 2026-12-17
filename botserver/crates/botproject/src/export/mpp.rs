//! #4266 — Microsoft Project (.mpp) capability and save-copy contract.
//!
//! Reading MPP14 is provided by the compiled binary reader. Native writing is
//! a separate capability: until a writer has been proven with a Microsoft
//! Project desktop round trip it stays unavailable and cannot be advertised,
//! faked with XML, or allowed to overwrite the source plan.

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::types::*;

/// Flipped only by a writer build with a recorded desktop round trip.
pub const MPP_NATIVE_WRITE_VERIFIED: bool = false;
pub const MPP_SUPPORTED_READ_VERSIONS: &[&str] =
    &["MPP14 (Microsoft Project 2010 and later)"];
pub const MPP_SUPPORTED_WRITE_VERSIONS: &[&str] = &[];
pub const MPP_NATIVE_WRITE_REASON: &str = "Native Microsoft Project (.mpp) writing is not available in this build. MPP14 import is supported, but a native save requires a verified Microsoft Project desktop round trip. Use Export Project XML (.xml); the original file is left untouched and no project was overwritten.";

#[derive(Debug, Clone, Serialize)]
pub struct MppSaveAction {
    pub action: String,
    pub label: String,
    pub format: Option<String>,
    pub href: Option<String>,
    pub destructive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppUnsupportedField {
    pub field: String,
    pub scope: String,
    pub affected_count: usize,
    pub task_ids: Vec<Uuid>,
    pub task_links: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppSavePreflight {
    /// Save a copy is always the default; destructive overwrite needs proven
    /// fidelity and an explicit separate confirmation path.
    pub save_mode: String,
    pub native_write_available: bool,
    pub fidelity_established: bool,
    pub destructive_overwrite_allowed: bool,
    pub source_bytes_preserved: bool,
    pub source_present: bool,
    pub unsupported_fields: Vec<MppUnsupportedField>,
    pub affected_total: usize,
    pub actions: Vec<MppSaveAction>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MppWriteError {
    pub error: &'static str,
    pub format: &'static str,
    pub read_supported: bool,
    pub write_supported: bool,
    pub message: &'static str,
    pub actions: Vec<MppSaveAction>,
}

impl MppWriteError {
    pub fn unsupported(project_id: Uuid) -> Self {
        Self {
            error: "unsupported_format",
            format: "mpp",
            read_supported: true,
            write_supported: MPP_NATIVE_WRITE_VERIFIED,
            message: MPP_NATIVE_WRITE_REASON,
            actions: save_actions(project_id),
        }
    }
}

fn save_actions(project_id: Uuid) -> Vec<MppSaveAction> {
    vec![
        MppSaveAction {
            action: "export_xml".to_string(),
            label: "Export Project XML".to_string(),
            format: Some("xml".to_string()),
            href: Some(format!("/api/projects/{project_id}/export?format=xml")),
            destructive: false,
        },
        MppSaveAction {
            action: "cancel".to_string(),
            label: "Cancel".to_string(),
            format: None,
            href: None,
            destructive: false,
        },
    ]
}

/// Capability manifest exposed to the UI and API clients. Read, native write
/// and Project XML are separate entries, each tied to the tested build.
pub fn capabilities_json() -> Value {
    let build = env!("CARGO_PKG_VERSION");
    json!({
        "build": build,
        "import": {
            "mpp": {
                "read": true,
                "write": false,
                "content_type": "application/vnd.ms-project",
                "extension": "mpp",
                "versions": MPP_SUPPORTED_READ_VERSIONS,
                "tested_build": build
            },
            "xml": {
                "read": true,
                "write": true,
                "content_type": "application/xml",
                "extension": "xml",
                "tested_build": build
            }
        },
        "export": {
            "xml": {
                "read": true,
                "write": true,
                "content_type": "application/xml; charset=utf-8",
                "extension": "xml",
                "tested_build": build
            },
            "mpp": {
                "read": true,
                "write": MPP_NATIVE_WRITE_VERIFIED,
                "content_type": "application/vnd.ms-project",
                "extension": "mpp",
                "read_versions": MPP_SUPPORTED_READ_VERSIONS,
                "write_versions": MPP_SUPPORTED_WRITE_VERSIONS,
                "tested_build": build,
                "note": MPP_NATIVE_WRITE_REASON
            },
            "csv": {
                "read": true,
                "write": true,
                "content_type": "text/csv; charset=utf-8",
                "extension": "csv",
                "tested_build": build
            },
            "json": {
                "read": true,
                "write": true,
                "content_type": "application/json; charset=utf-8",
                "extension": "json",
                "tested_build": build
            }
        },
        "legacy_xml_consumers": {
            "requested_format": "mpp",
            "result": "unsupported_format",
            "explicit_format": "xml",
            "versioned_alias": "mpp-legacy-xml",
            "deprecated": true,
            "note": "The old format=mpp XML fallback is removed; use format=xml or the versioned mpp-legacy-xml transition alias."
        }
    })
}

fn task_link(task_id: Uuid) -> String {
    format!("#task-{task_id}")
}

fn push_field(
    fields: &mut Vec<MppUnsupportedField>,
    field: &str,
    scope: &str,
    affected_count: usize,
    task_ids: Vec<Uuid>,
) {
    if affected_count == 0 {
        return;
    }
    let task_links = task_ids.iter().map(|id| task_link(*id)).collect();
    fields.push(MppUnsupportedField {
        field: field.to_string(),
        scope: scope.to_string(),
        affected_count,
        task_ids,
        task_links,
    });
}

/// Inspect what a native save would drop and show affected counts with task
/// links before any write. Save a copy is the default and the source bytes are
/// never touched when writing is unavailable, cancelled or refused.
pub fn mpp_save_preflight(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    source_bytes_present: bool,
) -> MppSavePreflight {
    let mut fields = Vec::new();

    if project.status_date.is_some() {
        push_field(&mut fields, "status_date", "project", 1, Vec::new());
    }
    push_field(
        &mut fields,
        "baselines",
        "project",
        project.baselines.len(),
        Vec::new(),
    );
    push_field(
        &mut fields,
        "calendar_exceptions",
        "project",
        project.settings.holidays.len(),
        Vec::new(),
    );

    let collect = |predicate: &dyn Fn(&ProjectTask) -> bool| -> Vec<Uuid> {
        tasks
            .iter()
            .filter(|task| predicate(task))
            .map(|task| task.id)
            .collect()
    };
    let actual_ids = collect(&|task| {
        task.actual_start.is_some() || task.actual_finish.is_some()
    });
    push_field(
        &mut fields,
        "actual_dates",
        "task",
        actual_ids.len(),
        actual_ids,
    );
    let remaining_ids = collect(&|task| {
        task.remaining_duration_days.is_some()
            || task.remaining_work_hours.is_some()
            || task.physical_percent_complete.is_some()
            || task.percent_work_complete.is_some()
    });
    push_field(
        &mut fields,
        "remaining_work",
        "task",
        remaining_ids.len(),
        remaining_ids,
    );
    let actual_work_ids = collect(&|task| !task.actual_work.is_empty());
    push_field(
        &mut fields,
        "actual_work",
        "task",
        actual_work_ids.len(),
        actual_work_ids,
    );
    let cost_ids = collect(&|task| task.fixed_cost.is_some());
    push_field(&mut fields, "fixed_cost", "task", cost_ids.len(), cost_ids);
    let manual_ids = collect(&|task| {
        task.is_manual.is_some()
            || task.meta.task_mode.is_some()
            || task.meta.constraint_type.is_some()
            || task.meta.constraint_date.is_some()
            || task.meta.deadline.is_some()
    });
    push_field(
        &mut fields,
        "task_mode",
        "task",
        manual_ids.len(),
        manual_ids,
    );
    let constraint_ids = collect(&|task| {
        matches!(
            task.meta.constraint_type,
            Some(value) if value != TaskConstraintType::AsSoonAsPossible
        ) || task.meta.constraint_date.is_some()
            || task.meta.deadline.is_some()
    });
    push_field(
        &mut fields,
        "task_constraints",
        "task",
        constraint_ids.len(),
        constraint_ids,
    );

    let resource_calendars = resources
        .iter()
        .filter(|resource| resource.calendar_id.is_some())
        .count();
    push_field(
        &mut fields,
        "resource_calendars",
        "resource",
        resource_calendars,
        Vec::new(),
    );

    let affected_total = fields.iter().map(|field| field.affected_count).sum();
    let native_write_available = MPP_NATIVE_WRITE_VERIFIED;
    let fidelity_established = native_write_available && fields.is_empty();
    MppSavePreflight {
        save_mode: "save_copy".to_string(),
        native_write_available,
        fidelity_established,
        destructive_overwrite_allowed: fidelity_established,
        source_bytes_preserved: true,
        source_present: source_bytes_present,
        unsupported_fields: fields,
        affected_total,
        actions: save_actions(project.id),
    }
}

/// Refuse a destructive overwrite whenever native fidelity is not proven.
pub fn ensure_destructive_overwrite_allowed(preflight: &MppSavePreflight) -> Result<(), String> {
    if preflight.destructive_overwrite_allowed && preflight.fidelity_established {
        Ok(())
    } else {
        Err("Destructive overwrite refused: native Microsoft Project save fidelity could not be established. Save a copy or export Project XML instead; the original file was left untouched.".to_string())
    }
}

/// Native `.mpp` write entry point. It never returns XML bytes or the original
/// bytes disguised with an `.mpp` suffix.
pub fn export_mpp_copy(
    project_id: Uuid,
    _project: &Project,
    _tasks: &[ProjectTask],
    _resources: &[Resource],
    _assignments: &[ResourceAssignment],
) -> Result<Vec<u8>, MppWriteError> {
    Err(MppWriteError::unsupported(project_id))
}

/// Whether a payload is a real OLE/CFB Microsoft Project container rather than
/// XML or text renamed to `.mpp`.
pub fn is_native_mpp_payload(bytes: &[u8]) -> bool {
    bytes.len() >= 512
        && bytes.get(..8) == Some(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, Utc};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("fixture date")
    }

    fn project() -> Project {
        Project {
            id: Uuid::from_u128(1),
            organization_id: Uuid::nil(),
            name: "Plant".to_string(),
            description: None,
            start_date: date(2026, 9, 4),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: Uuid::nil(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
            status_date: None,
            revision: 0,
            baselines: Vec::new(),
            reporting_publications: Vec::new(),
        }
    }

    fn task(id: Uuid) -> ProjectTask {
        ProjectTask {
            id,
            project_id: Uuid::from_u128(1),
            parent_id: None,
            name: "A".to_string(),
            description: None,
            task_type: TaskType::Task,
            start_date: date(2026, 9, 4),
            end_date: date(2026, 9, 4),
            duration_days: 1,
            duration_working_minutes: None,
            percent_complete: 0,
            status: TaskStatus::NotStarted,
            priority: TaskPriority::Normal,
            assigned_to: Vec::new(),
            dependencies: Vec::new(),
            estimated_hours: None,
            actual_hours: None,
            cost: None,
            notes: None,
            wbs: "1".to_string(),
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
            meta: Default::default(),
        }
    }

    #[test]
    fn capabilities_separate_read_write_and_project_xml() {
        let caps = capabilities_json();
        assert_eq!(caps["import"]["mpp"]["read"], json!(true));
        assert_eq!(caps["import"]["mpp"]["write"], json!(false));
        assert_eq!(caps["export"]["mpp"]["write"], json!(false));
        assert_eq!(caps["export"]["xml"]["write"], json!(true));
        assert_eq!(caps["legacy_xml_consumers"]["explicit_format"], json!("xml"));
        assert!(caps["export"]["mpp"]["note"]
            .as_str()
            .map(|note| note.contains("desktop round trip"))
            .unwrap_or(false));
    }

    #[test]
    fn save_copy_preflight_discloses_unsupported_fields_with_task_links() {
        let mut project = project();
        project.status_date = Some(date(2026, 9, 5));
        let first = Uuid::from_u128(10);
        let second = Uuid::from_u128(11);
        let mut a = task(first);
        a.actual_start = Some(date(2026, 9, 4));
        a.actual_finish = Some(date(2026, 9, 4));
        let mut b = task(second);
        b.fixed_cost = Some(100.0);
        let preflight = mpp_save_preflight(&project, &[a, b], &[], true);
        assert_eq!(preflight.save_mode, "save_copy");
        assert!(!preflight.native_write_available);
        assert!(!preflight.fidelity_established);
        assert!(!preflight.destructive_overwrite_allowed);
        assert!(preflight.source_bytes_preserved);
        assert_eq!(preflight.affected_total, 3);
        let actual = preflight
            .unsupported_fields
            .iter()
            .find(|field| field.field == "actual_dates")
            .expect("actual dates disclosed");
        assert_eq!(actual.affected_count, 1);
        assert_eq!(actual.task_ids, vec![first]);
        assert_eq!(actual.task_links, vec![format!("#task-{first}")]);
        let cost = preflight
            .unsupported_fields
            .iter()
            .find(|field| field.field == "fixed_cost")
            .expect("fixed cost disclosed");
        assert_eq!(cost.task_ids, vec![second]);
        assert!(preflight
            .actions
            .iter()
            .any(|action| action.action == "export_xml" && action.format.as_deref() == Some("xml")));
        assert!(preflight.actions.iter().any(|action| action.action == "cancel"));
    }

    #[test]
    fn native_write_returns_explicit_unsupported_format_not_xml_or_original() {
        let project = project();
        let error = export_mpp_copy(project.id, &project, &[], &[], &[])
            .expect_err("native writer is not verified");
        assert_eq!(error.error, "unsupported_format");
        assert!(error.read_supported);
        assert!(!error.write_supported);
        assert!(error.message.contains("XML"));
        assert!(error
            .actions
            .iter()
            .any(|action| action.format.as_deref() == Some("xml")));
    }

    #[test]
    fn destructive_overwrite_is_refused_and_renamed_xml_is_not_native_mpp() {
        let project = project();
        let preflight = mpp_save_preflight(&project, &[], &[], false);
        let refusal = ensure_destructive_overwrite_allowed(&preflight)
            .expect_err("unproven fidelity refuses overwrite");
        assert!(refusal.contains("left untouched"));
        assert!(!is_native_mpp_payload(b"<?xml version=\"1.0\"?><Project/>"));
        let mut header = vec![0u8; 512];
        header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        assert!(is_native_mpp_payload(&header));
    }
}
