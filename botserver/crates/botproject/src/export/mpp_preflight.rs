//! MPP save preflight: inspect what a native save would drop without writing.

use std::collections::BTreeSet;

use uuid::Uuid;

use super::{save_actions, MppSavePreflight, MppUnsupportedField, MPP_NATIVE_WRITE_VERIFIED};
use crate::types::*;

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
    let mut exception_dates: BTreeSet<chrono::NaiveDate> =
        project.settings.holidays.iter().copied().collect();
    for exception in &project.settings.calendar_exceptions {
        exception_dates.insert(exception.date);
    }
    for calendar in &project.settings.calendars {
        for exception in &calendar.exceptions {
            exception_dates.insert(exception.date);
        }
    }
    push_field(
        &mut fields,
        "calendar_exceptions",
        "project",
        exception_dates.len(),
        Vec::new(),
    );
    if !project.settings.working_windows.is_empty() {
        push_field(
            &mut fields,
            "working_windows",
            "project",
            project.settings.working_windows.len(),
            Vec::new(),
        );
    }
    if !project.settings.calendars.is_empty() {
        push_field(
            &mut fields,
            "calendars",
            "project",
            project.settings.calendars.len(),
            Vec::new(),
        );
    }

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
        source_bytes_preserved: source_bytes_present,
        source_present: source_bytes_present,
        unsupported_fields: fields,
        affected_total,
        actions: save_actions(project.id),
    }
}
