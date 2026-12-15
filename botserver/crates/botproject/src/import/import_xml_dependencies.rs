use super::*;

use super::import_xml_fidelity::FidelityReport;
use super::MsProjectTasks;

impl ProjectImportService {
    /// #3726 — predecessor edges keep the exact `LinkLag` ticks; the day value
    /// is derived with the project calendar instead of a hard-coded 4800.
    pub(super) fn import_xml_dependencies(
        &self,
        ms_tasks: &MsProjectTasks,
        task_uid_map: &HashMap<i32, Uuid>,
        tasks: &mut [ProjectTask],
        fidelity: &mut FidelityReport,
        hours_per_day: f32,
        warnings: &mut Vec<ImportWarning>,
    ) -> u32 {
        let mut imported = 0;
        for ms_task in &ms_tasks.task {
            let Some(task_id) = task_uid_map.get(&ms_task.uid) else {
                continue;
            };
            for pred_link in &ms_task.predecessor_links {
                let Some(pred_id) = task_uid_map.get(&pred_link.predecessor_uid) else {
                    warnings.push(ImportWarning {
                        code: "PRED_NOT_FOUND".to_string(),
                        message: format!(
                            "Predecessor task UID {} not found for task {}",
                            pred_link.predecessor_uid, ms_task.uid
                        ),
                        source_element: Some(format!("Task UID {}", ms_task.uid)),
                        suggested_action: Some("Dependency will be skipped".to_string()),
                    });
                    continue;
                };

                let dep_type = match pred_link.link_type.unwrap_or(1) {
                    0 => DependencyType::FinishToFinish,
                    1 => DependencyType::FinishToStart,
                    2 => DependencyType::StartToFinish,
                    3 => DependencyType::StartToStart,
                    _ => DependencyType::FinishToStart,
                };
                let lag_days = pred_link
                    .link_lag
                    .map(|ticks| {
                        let days =
                            f64::from(ticks) / (f64::from(hours_per_day.max(0.1)) * 600.0);
                        fidelity.note_lag(days);
                        days.trunc() as i32
                    })
                    .unwrap_or(0);

                if let Some(task) = tasks.iter_mut().find(|task| task.id == *task_id) {
                    task.dependencies.push(TaskDependency {
                        predecessor_id: *pred_id,
                        dependency_type: dep_type,
                        lag_days,
                        lag_working_ticks: pred_link.link_lag,
                    });
                    imported += 1;
                }
            }
        }
        imported
    }
}
