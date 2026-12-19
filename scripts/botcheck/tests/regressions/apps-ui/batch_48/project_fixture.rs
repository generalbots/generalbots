//! Minimal project task-fetch fixture mirroring the offline DOM/VM harness.

use std::collections::BTreeMap;

pub(crate) const VIEW_IDS: &[&str] = &[
    "gantt-table-body",
    "gantt-chart-body",
    "list-container",
    "timeline-container",
    "board-tasks-not-started",
    "board-tasks-in-progress",
    "board-tasks-completed",
];

#[derive(Clone, Debug)]
pub(crate) struct Task {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) status: String,
    pub(crate) start_date: String,
}

#[derive(Clone, Debug)]
pub(crate) struct ProjectInfo {
    pub(crate) id: String,
    pub(crate) name: String,
}

#[derive(Clone, Debug)]
pub(crate) enum TasksResult {
    Ok(Vec<Task>),
    Status(u16),
    Offline,
    InvalidJson,
    NonArray,
}

pub(crate) fn tasks_for(project_id: &str) -> Vec<Task> {
    vec![
        Task {
            id: format!("{project_id}-t1"),
            name: format!("{project_id} Design"),
            status: "In Progress".into(),
            start_date: "2026-12-01".into(),
        },
        Task {
            id: format!("{project_id}-t2"),
            name: format!("{project_id} Build"),
            status: "Completed".into(),
            start_date: "2026-12-11".into(),
        },
    ]
}

pub(crate) struct ProjectState {
    pub(crate) current_project_id: Option<String>,
    pub(crate) current_project_data: Option<ProjectInfo>,
    pub(crate) current_tasks_loaded: bool,
    pub(crate) current_tasks: Vec<Task>,
    pub(crate) add_enabled: bool,
    pub(crate) export_enabled: bool,
    pub(crate) header_name: String,
    pub(crate) progress: String,
    pub(crate) views: BTreeMap<&'static str, String>,
    pub(crate) resource_body: String,
    pub(crate) generation: u32,
    pub(crate) task_calls: u32,
}

impl ProjectState {
    pub(crate) fn new() -> Self {
        Self {
            current_project_id: None,
            current_project_data: None,
            current_tasks_loaded: false,
            current_tasks: Vec::new(),
            add_enabled: false,
            export_enabled: false,
            header_name: String::new(),
            progress: "--".into(),
            views: BTreeMap::new(),
            resource_body: String::new(),
            generation: 0,
            task_calls: 0,
        }
    }

    pub(crate) fn project_is_loaded(&self) -> bool {
        match (&self.current_project_id, &self.current_project_data) {
            (Some(id), Some(data)) => {
                self.current_tasks_loaded && data.id == *id
            }
            _ => false,
        }
    }

    fn abort(&mut self) {
        self.current_project_data = None;
        self.current_tasks_loaded = false;
        self.current_tasks.clear();
        self.add_enabled = false;
        self.export_enabled = false;
    }

    fn render_header(&mut self, project: Option<&ProjectInfo>, tasks: &[Task]) {
        self.header_name = project.map(|value| value.name.clone()).unwrap_or_default();
        if !tasks.is_empty() {
            let completed = tasks
                .iter()
                .filter(|task| task.status == "Completed")
                .count();
            let pct = ((completed as f64 / tasks.len() as f64) * 100.0).round() as i64;
            self.progress = format!("{pct}%");
        } else {
            self.progress = "--".into();
        }
    }

    fn show_task_load_error(
        &mut self,
        project: &ProjectInfo,
        project_id: &str,
        generation: u32,
    ) {
        if generation != self.generation {
            return;
        }
        if self.current_project_id.as_deref() != Some(project_id) {
            return;
        }
        self.abort();
        self.render_header(Some(project), &[]);
        let error = format!(
            "<div class=\"task-load-error\" role=\"alert\"><span role=\"status\">\
             Could not load this project's tasks.</span>\
             <button type=\"button\" class=\"btn-secondary\" \
             onclick=\"retryProjectTasks('{project_id}')\">Retry</button></div>"
        );
        for id in VIEW_IDS {
            self.views.insert(id, error.clone());
        }
        self.resource_body = "No resources assigned to this project".into();
    }

    pub(crate) fn begin_load(&mut self, project_id: &str) -> u32 {
        self.generation += 1;
        let generation = self.generation;
        self.current_project_id = Some(project_id.to_string());
        self.abort();
        for id in VIEW_IDS {
            self.views
                .insert(id, "Loading tasks…".to_string());
        }
        self.resource_body = "Loading resources…".into();
        self.task_calls += 1;
        generation
    }

    pub(crate) fn complete_load(&mut self, generation: u32, project_id: &str, result: TasksResult) {
        if generation != self.generation {
            return;
        }
        let staged = ProjectInfo {
            id: project_id.to_string(),
            name: format!("Plan {project_id}"),
        };
        match result {
            TasksResult::Ok(tasks) => {
                self.current_project_data = Some(staged.clone());
                self.current_tasks_loaded = true;
                self.current_tasks = tasks.clone();
                self.add_enabled = true;
                self.export_enabled = true;
                self.render_header(Some(&staged), &tasks);
                self.render_views(&tasks);
                self.resource_body = "No resources assigned to this project".into();
            }
            TasksResult::Status(_)
            | TasksResult::Offline
            | TasksResult::InvalidJson
            | TasksResult::NonArray => {
                self.show_task_load_error(&staged, project_id, generation);
            }
        }
    }

    fn render_views(&mut self, tasks: &[Task]) {
        let names: Vec<&str> = tasks.iter().map(|task| task.name.as_str()).collect();
        if tasks.is_empty() {
            self.views
                .insert("gantt-table-body", "No tasks in this project".into());
            self.views.insert("gantt-chart-body", "No tasks to display".into());
            self.views.insert("list-container", "No tasks found".into());
            self.views
                .insert("timeline-container", "No tasks in this project".into());
            for id in [
                "board-tasks-not-started",
                "board-tasks-in-progress",
                "board-tasks-completed",
            ] {
                self.views.insert(id, "No tasks".into());
            }
            return;
        }
        let joined = names.join(" ");
        self.views.insert("gantt-table-body", joined.clone());
        self.views.insert("gantt-chart-body", joined.clone());
        self.views.insert("list-container", joined);
        let mut timeline_tasks = tasks.to_vec();
        timeline_tasks.sort_by(|a, b| a.start_date.cmp(&b.start_date));
        let timeline_names: Vec<&str> = timeline_tasks
            .iter()
            .map(|task| task.name.as_str())
            .collect();
        self.views
            .insert("timeline-container", timeline_names.join(" "));
        let not_started: Vec<&str> = tasks
            .iter()
            .filter(|task| {
                task.status.is_empty()
                    || task.status == "Not Started"
                    || task.status == "not_started"
            })
            .map(|task| task.name.as_str())
            .collect();
        let in_progress: Vec<&str> = tasks
            .iter()
            .filter(|task| task.status == "In Progress" || task.status == "in_progress")
            .map(|task| task.name.as_str())
            .collect();
        let completed: Vec<&str> = tasks
            .iter()
            .filter(|task| task.status == "Completed")
            .map(|task| task.name.as_str())
            .collect();
        self.views.insert(
            "board-tasks-not-started",
            if not_started.is_empty() {
                "No tasks".into()
            } else {
                not_started.join(" ")
            },
        );
        self.views.insert(
            "board-tasks-in-progress",
            if in_progress.is_empty() {
                "No tasks".into()
            } else {
                in_progress.join(" ")
            },
        );
        self.views.insert(
            "board-tasks-completed",
            if completed.is_empty() {
                "No tasks".into()
            } else {
                completed.join(" ")
            },
        );
    }

    pub(crate) fn retry_project_tasks(&mut self, project_id: &str, result: TasksResult) -> bool {
        match self.current_project_id.clone() {
            None => false,
            Some(current) if current != project_id => false,
            Some(current) => {
                let generation = self.begin_load(&current);
                self.complete_load(generation, &current, result);
                true
            }
        }
    }

    pub(crate) fn view(&self, id: &str) -> String {
        self.views.get(id).cloned().unwrap_or_default()
    }

    pub(crate) fn error_in(&self, id: &str) -> Option<String> {
        let body = self.view(id);
        if body.contains("task-load-error") {
            Some(body)
        } else {
            None
        }
    }
}

pub(crate) fn load_once(state: &mut ProjectState, project_id: &str, result: TasksResult) {
    let generation = state.begin_load(project_id);
    state.complete_load(generation, project_id, result);
}
