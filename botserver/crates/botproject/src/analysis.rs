use chrono::{NaiveDate, Utc};
use uuid::Uuid;

use crate::types::*;
use crate::service::ProjectService;

pub(crate) mod schedule;
use schedule::{build_critical_path_analysis_for_project, build_schedule_with_finish};

impl ProjectService {
    pub async fn get_gantt_chart_data(&self, project_id: Uuid) -> Option<GanttChartData> {
        let projects = self.projects.read().await;
        let project = projects.get(&project_id)?.clone();
        drop(projects);

        let tasks = self.get_tasks_for_project(project_id).await;
        let resources = self.resources.read().await;
        let assignments = self.assignments.read().await;

        // #3745 — criticality and the project date range come from the same
        // calendar-aware CPM the client renders, not from the stale stored bit.
        let schedule = build_schedule_with_finish(
            &tasks,
            &project.settings,
            project.start_date,
            project.end_date,
        );
        let critical_path = schedule.critical_path();

        let mut gantt_tasks = Vec::new();
        let mut milestones = Vec::new();
        let mut min_date = project.start_date;
        let mut max_date = project.end_date.unwrap_or(project.start_date);

        for task in &tasks {
            let scheduled = schedule.tasks.get(&task.id);
            let start_date = scheduled.map(|row| row.early_start).unwrap_or(task.start_date);
            let end_date = scheduled.map(|row| row.early_finish).unwrap_or(task.end_date);
            if start_date < min_date {
                min_date = start_date;
            }
            if end_date > max_date {
                max_date = end_date;
            }

            let assigned_resources: Vec<String> = assignments
                .values()
                .filter(|a| a.task_id == task.id)
                .filter_map(|a| resources.get(&a.resource_id))
                .map(|r| r.name.clone())
                .collect();

            let is_critical = schedule
                .tasks
                .get(&task.id)
                .map(|entry| entry.is_critical)
                .unwrap_or(task.is_critical);

            if task.is_milestone {
                milestones.push(GanttMilestone {
                    id: task.id,
                    name: task.name.clone(),
                    date: start_date,
                    is_completed: task.percent_complete == 100,
                });
            } else {
                gantt_tasks.push(GanttTask {
                    id: task.id,
                    name: task.name.clone(),
                    start_date,
                    end_date,
                    percent_complete: task.percent_complete,
                    is_critical,
                    is_summary: task.is_summary,
                    outline_level: task.outline_level,
                    dependencies: task.dependencies.iter().map(|d| d.predecessor_id).collect(),
                    assigned_resources,
                    bar_color: if is_critical {
                        Some("#e53935".to_string())
                    } else {
                        None
                    },
                });
            }
        }

        Some(GanttChartData {
            project,
            tasks: gantt_tasks,
            milestones,
            critical_path,
            date_range: DateRange {
                start: min_date,
                end: max_date,
            },
        })
    }

    pub async fn get_timeline_view(&self, project_id: Uuid) -> Option<TimelineView> {
        let projects = self.projects.read().await;
        let project = projects.get(&project_id)?.clone();
        let project_name = project.name.clone();
        drop(projects);

        let tasks = self.get_tasks_for_project(project_id).await;

        let mut items = Vec::new();
        let mut min_date = NaiveDate::MAX;
        let mut max_date = NaiveDate::MIN;

        for task in &tasks {
            if task.start_date < min_date {
                min_date = task.start_date;
            }
            if task.end_date > max_date {
                max_date = task.end_date;
            }

            let (item_type, color) = if task.is_milestone {
                (TimelineItemType::Milestone, "#9c27b0".to_string())
            } else if task.is_summary {
                (TimelineItemType::Phase, "#1976d2".to_string())
            } else {
                (TimelineItemType::Task, "#4caf50".to_string())
            };

            items.push(TimelineItem {
                id: task.id,
                name: task.name.clone(),
                item_type,
                start_date: task.start_date,
                end_date: if task.is_milestone { None } else { Some(task.end_date) },
                percent_complete: task.percent_complete,
                color,
            });
        }

        let gantt_geometry = crate::gantt_adapter::timeline_gantt_geometry(
            &tasks,
            &project.settings,
            project.start_date,
            project.end_date,
        )
        .ok();

        Some(TimelineView {
            project_id,
            project_name,
            items,
            date_range: DateRange {
                start: min_date,
                end: max_date,
            },
            gantt_geometry,
        })
    }

    pub async fn calculate_critical_path_analysis(&self, project_id: Uuid) -> Option<CriticalPathAnalysis> {
        let project = {
            let projects = self.projects.read().await;
            projects.get(&project_id)?.clone()
        };

        let tasks = self.get_tasks_for_project(project_id).await;
        if tasks.is_empty() {
            return None;
        }

        Some(build_critical_path_analysis_for_project(
            project_id,
            &tasks,
            &project.settings,
            project.start_date,
            project.end_date,
            Utc::now(),
        ))
    }
}
