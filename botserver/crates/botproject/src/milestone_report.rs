//! #4268 — executive milestone report.
//!
//! Zero-duration milestones are gates at their predecessor's finish instant.
//! This report exposes that gate instant, its stored working duration, the
//! critical-path indicator and the successor finish boundary so an executive
//! view and an import/save/reopen/export check share one deterministic model.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::analysis::schedule::build_schedule_with_finish;
use crate::types::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutiveMilestoneSuccessor {
    pub task_id: Uuid,
    pub name: String,
    pub finish_date: NaiveDate,
    pub finish_datetime: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutiveMilestoneRow {
    pub task_id: Uuid,
    pub wbs: String,
    pub name: String,
    pub start_date: NaiveDate,
    pub finish_date: NaiveDate,
    pub start_datetime: Option<NaiveDateTime>,
    pub finish_datetime: Option<NaiveDateTime>,
    pub duration_days: u32,
    pub duration_working_minutes: Option<u32>,
    pub is_critical: bool,
    pub total_float_days: i32,
    pub successors: Vec<ExecutiveMilestoneSuccessor>,
    pub successor_finish_date: Option<NaiveDate>,
    pub successor_finish_datetime: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutiveMilestoneReport {
    pub project_id: Uuid,
    pub project_name: String,
    pub project_start: NaiveDate,
    pub project_finish: NaiveDate,
    pub milestones: Vec<ExecutiveMilestoneRow>,
}

fn is_milestone(task: &ProjectTask) -> bool {
    task.is_milestone || matches!(task.task_type, TaskType::Milestone)
}

fn exact_on_date(value: Option<NaiveDateTime>, date: NaiveDate) -> Option<NaiveDateTime> {
    value.filter(|timestamp| timestamp.date() == date)
}

fn datetime_text(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Build the executive milestone report from the same working-day CPM used by
/// the Gantt chart and analysis API. Exact gate timestamps come from the task's
/// preserved local instants; a moved task cannot carry a stale timestamp.
pub fn build_executive_milestone_report(
    project: &Project,
    tasks: &[ProjectTask],
) -> ExecutiveMilestoneReport {
    let schedule = build_schedule_with_finish(
        tasks,
        &project.settings,
        project.start_date,
        project.end_date,
    );
    let mut milestones = Vec::new();
    for task in tasks.iter().filter(|task| is_milestone(task)) {
        let scheduled = schedule.tasks.get(&task.id);
        let start_date = scheduled
            .map(|row| row.early_start)
            .unwrap_or(task.start_date);
        let finish_date = scheduled
            .map(|row| row.early_finish)
            .unwrap_or(task.end_date);
        let successors = tasks
            .iter()
            .filter(|candidate| {
                candidate.id != task.id
                    && candidate
                        .dependencies
                        .iter()
                        .any(|dep| dep.predecessor_id == task.id)
            })
            .map(|candidate| {
                let successor_schedule = schedule.tasks.get(&candidate.id);
                let successor_finish = successor_schedule
                    .map(|row| row.early_finish)
                    .unwrap_or(candidate.end_date);
                ExecutiveMilestoneSuccessor {
                    task_id: candidate.id,
                    name: candidate.name.clone(),
                    finish_date: successor_finish,
                    finish_datetime: exact_on_date(
                        candidate.meta.end_datetime,
                        successor_finish,
                    ),
                }
            })
            .collect::<Vec<_>>();
        let earliest_successor = successors.iter().min_by(|left, right| {
            left.finish_date
                .cmp(&right.finish_date)
                .then_with(|| left.finish_datetime.cmp(&right.finish_datetime))
        });
        let duration_working_minutes = task.duration_working_minutes.or_else(|| {
            if task.duration_days == 0 {
                Some(0)
            } else {
                None
            }
        });
        milestones.push(ExecutiveMilestoneRow {
            task_id: task.id,
            wbs: task.wbs.clone(),
            name: task.name.clone(),
            start_date,
            finish_date,
            start_datetime: exact_on_date(task.meta.start_datetime, start_date),
            finish_datetime: exact_on_date(task.meta.end_datetime, finish_date),
            duration_days: task.duration_days,
            duration_working_minutes,
            is_critical: scheduled.map(|row| row.is_critical).unwrap_or(false),
            total_float_days: scheduled
                .map(|row| {
                    row.total_float_days
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                        as i32
                })
                .unwrap_or(0),
            successor_finish_date: earliest_successor.map(|row| row.finish_date),
            successor_finish_datetime: earliest_successor
                .and_then(|row| row.finish_datetime),
            successors,
        });
    }
    ExecutiveMilestoneReport {
        project_id: project.id,
        project_name: project.name.clone(),
        project_start: schedule.project_start,
        project_finish: schedule.project_end,
        milestones,
    }
}

/// Markdown export for the executive milestone report. Milestone gate start
/// and finish use exact local timestamps when the plan carries them.
pub fn export_executive_milestone_report_markdown(report: &ExecutiveMilestoneReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# Executive milestone report - {}\n\n",
        report.project_name.replace('|', "/")
    ));
    out.push_str(&format!("- Project start: {}\n", report.project_start));
    out.push_str(&format!("- Project finish: {}\n", report.project_finish));
    out.push_str(&format!("- Milestones: {}\n\n", report.milestones.len()));
    out.push_str("| WBS | Milestone | Gate start | Gate finish | Duration (working min) | Duration (days) | Critical | Total float (days) | Successor | Successor finish |\n");
    out.push_str("| --- | --- | --- | --- | ---: | ---: | --- | ---: | --- | --- |\n");
    for row in &report.milestones {
        let gate_start = row
            .start_datetime
            .map(datetime_text)
            .unwrap_or_else(|| row.start_date.to_string());
        let gate_finish = row
            .finish_datetime
            .map(datetime_text)
            .unwrap_or_else(|| row.finish_date.to_string());
        let duration_minutes = row
            .duration_working_minutes
            .map(|minutes| minutes.to_string())
            .unwrap_or_else(|| "-".to_string());
        let successors = if row.successors.is_empty() {
            "-".to_string()
        } else {
            row.successors
                .iter()
                .map(|successor| successor.name.replace('|', "/"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let successor_finish = row
            .successor_finish_datetime
            .map(datetime_text)
            .or_else(|| row.successor_finish_date.map(|date| date.to_string()))
            .unwrap_or_else(|| "-".to_string());
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            row.wbs.replace('|', "/"),
            row.name.replace('|', "/"),
            gate_start,
            gate_finish,
            duration_minutes,
            row.duration_days,
            if row.is_critical { "yes" } else { "no" },
            row.total_float_days,
            successors,
            successor_finish
        ));
    }
    out
}
