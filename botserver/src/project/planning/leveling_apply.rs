//! #4292 — applying accepted leveling moves and comparing milestone dates.

use chrono::NaiveDate;
use uuid::Uuid;

use super::calendar::add_days;
use super::types::*;

pub fn apply_leveling_moves(tasks: &[PlanningTask], moves: &[LevelingMove]) -> Vec<PlanningTask> {
    let mut out = tasks.to_vec();
    for item in moves {
        if !item.accepted || item.rejected {
            continue;
        }
        if let Some(task) = out.iter_mut().find(|task| task.id == item.task_id) {
            task.start_constraint = Some(item.proposed_start);
            if item.reason.starts_with("Reassigned") {
                task.owner_id = Some(item.resource_id);
            }
        }
    }
    out
}

pub fn milestone_variance(before: &ScheduleOutput, after: &ScheduleOutput) -> Vec<(Uuid, i64)> {
    let mut out = Vec::new();
    for a in after.tasks.iter().filter(|entry| entry.is_milestone) {
        if let Some(b) = before.tasks.iter().find(|entry| entry.task_id == a.task_id) {
            let diff = (a.early_finish - b.early_finish).num_days();
            if diff != 0 {
                out.push((a.task_id, diff));
            }
        }
    }
    out
}

pub fn add_days_for_test(date: NaiveDate, delta: i64) -> NaiveDate {
    add_days(date, delta)
}
