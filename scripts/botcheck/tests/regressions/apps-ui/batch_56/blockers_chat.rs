use super::support::{require_match, require_text, suite};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Task {
    id: String,
    name: String,
    status: String,
    percent_complete: u32,
    is_milestone: bool,
    end_date: String,
    dependencies: Vec<String>,
}

impl Task {
    fn plain(id: &str, name: &str, percent: u32, date: &str, deps: &[&str]) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            status: "in_progress".to_string(),
            percent_complete: percent,
            is_milestone: false,
            end_date: date.to_string(),
            dependencies: deps.iter().map(|dep| (*dep).to_string()).collect(),
        }
    }

    fn milestone(id: &str, name: &str, percent: u32, date: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            status: "in_progress".to_string(),
            percent_complete: percent,
            is_milestone: true,
            end_date: date.to_string(),
            dependencies: Vec::new(),
        }
    }

    fn is_open(&self) -> bool {
        let status = self.status.to_lowercase();
        self.percent_complete < 100 && status != "completed" && status != "done"
    }
}

fn blocked_tasks() -> Vec<Task> {
    vec![
        Task::milestone("m1", "Launch", 25, "2026-12-31"),
        Task::plain("t-build", "Build", 40, "2026-12-20", &["t-design"]),
        Task::plain("t-design", "Design", 20, "2026-12-18", &[]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    project_id: String,
    project_name: String,
    milestone_id: String,
    milestone_name: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct HandoffArgs {
    source: String,
    context: String,
    question: String,
    project_id: String,
    milestone_id: String,
    revision: String,
    check_access: bool,
}

#[derive(Clone, Debug)]
struct Feedback {
    text: String,
    tone: String,
}

#[derive(Clone, Debug)]
struct Panel {
    project_id: String,
    project_name: String,
    project_status: String,
    tasks: Vec<Task>,
    loaded: bool,
    source: Option<Source>,
    button_text: String,
    feedback: Option<Feedback>,
    handoff: Option<HandoffArgs>,
    input: String,
    active_element: Option<String>,
    focus_calls: Vec<String>,
    fetches: Vec<String>,
}

impl Panel {
    fn open_project(&mut self, id: &str, name: &str, status: &str, tasks: Vec<Task>) {
        self.project_id = id.to_string();
        self.project_name = name.to_string();
        self.project_status = status.to_string();
        self.tasks = tasks;
        self.loaded = true;
    }

    fn next_milestone(&self) -> Option<&Task> {
        let mut milestones: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|task| task.is_milestone && task.is_open())
            .filter(|task| task.end_date.is_empty() || task.end_date.as_str() >= "2026-12-16")
            .collect();
        milestones.sort_by(|a, b| {
            let due_a = !a.end_date.is_empty();
            let due_b = !b.end_date.is_empty();
            if due_a && due_b && a.end_date != b.end_date {
                return a.end_date.cmp(&b.end_date);
            }
            if due_a && !due_b {
                return std::cmp::Ordering::Less;
            }
            if !due_a && due_b {
                return std::cmp::Ordering::Greater;
            }
            a.id.cmp(&b.id).then_with(|| a.name.cmp(&b.name))
        });
        milestones.into_iter().next()
    }

    fn task_revision(project_tasks: &[Task]) -> String {
        project_tasks
            .iter()
            .map(|task| {
                format!(
                    "{}:{}:{}:{}:{}",
                    task.id,
                    task.status,
                    task.percent_complete,
                    task.end_date,
                    task.dependencies.join(",")
                )
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    fn chat_source(&self) -> Option<Source> {
        if !self.loaded || self.project_id.is_empty() {
            return None;
        }
        let milestone = self.next_milestone()?;
        if !milestone.is_milestone || milestone.id.is_empty() {
            return None;
        }
        Some(Source {
            project_id: self.project_id.clone(),
            project_name: self.project_name.clone(),
            milestone_id: milestone.id.clone(),
            milestone_name: if milestone.name.is_empty() {
                milestone.id.clone()
            } else {
                milestone.name.clone()
            },
            revision: Self::task_revision(&self.tasks),
        })
    }

    fn feedback(&mut self, message: &str, tone: &str) {
        self.feedback = Some(Feedback {
            text: message.to_string(),
            tone: tone.to_string(),
        });
    }

    fn render(&mut self) {
        if !self.loaded {
            return;
        }
        let source = self.chat_source();
        self.source = source;
        let milestone_name = self
            .next_milestone()
            .map(|milestone| milestone.name.clone());
        self.button_text = match milestone_name {
            Some(name) => format!("Summarize the blockers for this milestone: {name}"),
            None => "Summarize the blockers for this milestone".to_string(),
        };
        self.feedback = None;
    }

    fn same_source(&self, snapshot: &Source) -> bool {
        match self.chat_source() {
            Some(current) => {
                current.project_id == snapshot.project_id
                    && current.milestone_id == snapshot.milestone_id
                    && current.revision == snapshot.revision
            }
            None => false,
        }
    }

    fn click_blockers_chat(&mut self) {
        let current = self.chat_source();
        let previous = self.source.clone();
        let current = match current {
            Some(current) => current,
            None => {
                if previous.is_some() {
                    self.feedback(
                        "The project changed. Select the milestone again.",
                        "error",
                    );
                } else {
                    self.feedback(
                        "Select a milestone before summarizing its blockers.",
                        "error",
                    );
                }
                return;
            }
        };
        if let Some(previous) = &previous {
            if previous.project_id != current.project_id
                || previous.milestone_id != current.milestone_id
                || previous.revision != current.revision
            {
                self.feedback(
                    "The project changed. Select the milestone again.",
                    "error",
                );
                return;
            }
        }
        let check_access = self.same_source(&current);
        let context = format!(
            "Project {} · milestone {}",
            if current.project_name.is_empty() {
                "—"
            } else {
                current.project_name.as_str()
            },
            if current.milestone_name.is_empty() {
                "—"
            } else {
                current.milestone_name.as_str()
            }
        );
        let question =
            "Summarize the blockers for this milestone. Use only this project and its tasks.";
        self.handoff = Some(HandoffArgs {
            source: "project".to_string(),
            context: context.clone(),
            question: question.to_string(),
            project_id: current.project_id.clone(),
            milestone_id: current.milestone_id.clone(),
            revision: current.revision.clone(),
            check_access,
        });
        if check_access {
            let draft = format!("Context: {context}\n{question}");
            if self.input.trim().is_empty() {
                self.input = draft;
            } else {
                self.input = format!("{draft}\n{}", self.input);
            }
            self.active_element = Some("messageInput".to_string());
            self.focus_calls.push("chat".to_string());
            self.feedback(
                "Added to Chat as a draft. Nothing is sent from here.",
                "success",
            );
        } else {
            self.feedback(
                "The project changed. Select the milestone again.",
                "error",
            );
        }
    }
}

#[test]
fn project_status_source_uses_shared_project_handoff_and_stale_guard() {
    let source = suite("project/project-status-panel.js");
    require_match(&source, r#"chat\.handoff\(\s*"project""#, "project handoff source");
    require_text(&source, "Summarize the blockers for this milestone", "button label");
    require_text(&source, "data-blockers-chat", "button marker");
    require_text(&source, "checkAccess: function () { return sameSource(current); }", "scope check");
    require_text(&source, "project-blockers-stale", "stale project copy");
    require_text(&source, "project-blockers-no-milestone", "no milestone copy");
    require_text(&source, "Nothing is sent from here.", "read-only feedback");
    require_text(&source, "taskRevision", "task revision snapshot");
}

#[test]
fn loaded_milestone_stages_scoped_unsent_chat_draft() {
    let mut panel = Panel {
        project_id: String::new(),
        project_name: String::new(),
        project_status: String::new(),
        tasks: Vec::new(),
        loaded: false,
        source: None,
        button_text: String::new(),
        feedback: None,
        handoff: None,
        input: String::new(),
        active_element: None,
        focus_calls: Vec::new(),
        fetches: Vec::new(),
    };
    panel.open_project("p1", "Beta", "active", blocked_tasks());
    panel.render();
    assert!(panel.button_text.contains("Summarize the blockers"));
    assert!(panel.button_text.contains("Launch"));
    let before_tasks = panel.tasks.clone();
    let status_before = panel.project_status.clone();
    panel.click_blockers_chat();
    assert!(panel.input.contains("Beta"));
    assert!(panel.input.contains("Launch"));
    assert!(panel.input.contains("Summarize the blockers"));
    assert_eq!(panel.active_element.as_deref(), Some("messageInput"));
    assert!(panel.focus_calls.iter().any(|id| id == "chat"));
    assert!(panel.fetches.is_empty());
    assert_eq!(panel.project_status, status_before);
    assert_eq!(panel.tasks, before_tasks);
    let feedback = panel.feedback.clone().unwrap_or_else(|| { assert!(false, "feedback"); unreachable!() });
    assert!(feedback.text.contains("Nothing is sent"));
    let handoff = panel.handoff.clone().unwrap_or_else(|| { assert!(false, "handoff args"); unreachable!() });
    assert_eq!(handoff.source, "project");
    assert!(handoff.context.contains("Project Beta · milestone Launch"));
    assert!(handoff.question.contains("Summarize the blockers"));
    assert_eq!(handoff.project_id, "p1");
    assert_eq!(handoff.milestone_id, "m1");
    assert!(!handoff.revision.is_empty());
    assert!(handoff.check_access);
}

#[test]
fn project_without_milestone_shows_explicit_error_and_leaves_chat_alone() {
    let mut panel = Panel {
        project_id: String::new(),
        project_name: String::new(),
        project_status: String::new(),
        tasks: Vec::new(),
        loaded: false,
        source: None,
        button_text: String::new(),
        feedback: None,
        handoff: None,
        input: String::new(),
        active_element: None,
        focus_calls: Vec::new(),
        fetches: Vec::new(),
    };
    panel.open_project(
        "p1",
        "Beta",
        "active",
        vec![Task::plain("t-only", "Only task", 10, "2026-12-20", &[])],
    );
    panel.render();
    panel.click_blockers_chat();
    let feedback = panel.feedback.clone().unwrap_or_else(|| { assert!(false, "inline feedback"); unreachable!() });
    assert!(feedback.text.contains("Select a milestone"));
    assert_eq!(feedback.tone, "error");
    assert_eq!(panel.input, "");
    assert!(panel.active_element.is_none());
    assert!(panel.fetches.is_empty());
}

#[test]
fn switching_project_invalidates_rendered_milestone_selection() {
    let mut panel = Panel {
        project_id: String::new(),
        project_name: String::new(),
        project_status: String::new(),
        tasks: Vec::new(),
        loaded: false,
        source: None,
        button_text: String::new(),
        feedback: None,
        handoff: None,
        input: String::new(),
        active_element: None,
        focus_calls: Vec::new(),
        fetches: Vec::new(),
    };
    panel.open_project("p1", "Beta", "active", blocked_tasks());
    panel.render();
    panel.open_project("p2", "Beta", "active", blocked_tasks());
    panel.click_blockers_chat();
    let feedback = panel.feedback.clone().unwrap_or_else(|| { assert!(false, "inline feedback"); unreachable!() });
    assert!(feedback.text.contains("Select the milestone again"));
    assert_eq!(feedback.tone, "error");
    assert_eq!(panel.input, "");
    assert!(panel.fetches.is_empty());
}
