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

    let collect = |predicate: &dyn Fn(&ProjectTask) -> bool| -> Vec<Uuid> {
        tasks
            .iter()
            .filter(|task| predicate(task))
            .map(|task| task.id)
            .collect()
    };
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
    let elapsed_ids = collect(&|task| task.meta.elapsed_duration);
    push_field(
        &mut fields,
        "elapsed_duration",
        "task",
        elapsed_ids.len(),
        elapsed_ids,
    );
    let task_calendar_ids = collect(&|task| {
        task.meta
            .calendar_uid
            .map(|uid| uid > 0)
            .unwrap_or(false)
    });
    push_field(
        &mut fields,
        "task_calendars",
        "task",
        task_calendar_ids.len(),
        task_calendar_ids,
    );

    let known_calendar_uids: BTreeSet<i32> = project
        .settings
        .source_calendar_uid
        .into_iter()
        .chain(
            project
                .settings
                .calendars
                .iter()
                .filter_map(|calendar| calendar.uid),
        )
        .collect();
    let orphan_resource_calendars = resources
        .iter()
        .filter(|resource| {
            resource.calendar_id.is_some()
                || resource
                    .meta
                    .calendar_uid
                    .map(|uid| uid > 0 && !known_calendar_uids.contains(&uid))
                    .unwrap_or(false)
        })
        .count();
    push_field(
        &mut fields,
        "resource_calendars",
        "resource",
        orphan_resource_calendars,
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
