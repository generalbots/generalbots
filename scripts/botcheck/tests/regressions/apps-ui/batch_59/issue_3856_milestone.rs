use crate::apps_ui::batch_59::folder_root::support::{require_text, suite};
use std::cmp::Ordering;

#[derive(Clone, Debug)]
struct Task {
    id: String,
    name: String,
    is_milestone: bool,
    task_type: String,
    status: String,
    percent_complete: i32,
    end_date: String,
    dependencies: Vec<String>,
}

impl Task {
    fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            is_milestone: false,
            task_type: String::new(),
            status: String::new(),
            percent_complete: 0,
            end_date: String::new(),
            dependencies: Vec::new(),
        }
    }

    fn milestone(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            is_milestone: true,
            task_type: String::new(),
            status: "in_progress".to_string(),
            percent_complete: 0,
            end_date: "2099-06-01".to_string(),
            dependencies: Vec::new(),
        }
    }

    fn with_status(mut self, status: &str) -> Self {
        self.status = status.to_string();
        self
    }

    fn with_percent(mut self, percent: i32) -> Self {
        self.percent_complete = percent;
        self
    }

    fn with_end(mut self, end_date: &str) -> Self {
        self.end_date = end_date.to_string();
        self
    }
}

fn date_of(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    value.chars().take(10).collect()
}

fn is_open(task: &Task) -> bool {
    task.percent_complete < 100 && task.status != "completed" && task.status != "done"
}

fn is_milestone(task: &Task) -> bool {
    task.is_milestone || task.task_type.to_lowercase() == "milestone"
}

fn next_milestone<'a>(tasks: &'a [Task], today: &str) -> Option<&'a Task> {
    let mut milestones: Vec<&Task> = tasks
        .iter()
        .filter(|task| is_milestone(task))
        .filter(|task| is_open(task))
        .filter(|task| {
            let due = date_of(&task.end_date);
            due.is_empty() || due.as_str() >= today
        })
        .collect();
    milestones.sort_by(|a, b| {
        let due_a = date_of(&a.end_date);
        let due_b = date_of(&b.end_date);
        if !due_a.is_empty() && !due_b.is_empty() && due_a != due_b {
            return due_a.cmp(&due_b);
        }
        if !due_a.is_empty() && due_b.is_empty() {
            return Ordering::Less;
        }
        if due_a.is_empty() && !due_b.is_empty() {
            return Ordering::Greater;
        }
        match a.id.cmp(&b.id) {
            Ordering::Equal => a.name.cmp(&b.name),
            other => other,
        }
    });
    milestones.first().copied()
}

fn task_revision(tasks: &[Task]) -> String {
    tasks
        .iter()
        .map(|task| {
            let deps = task.dependencies.join(",");
            format!(
                "{}:{}:{}:{}:{}",
                task.id,
                task.status,
                task.percent_complete,
                date_of(&task.end_date),
                deps
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[derive(Clone, Debug)]
struct ChatSource {
    project_id: String,
    project_name: String,
    milestone_id: String,
    milestone_name: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct Handoff {
    project_id: String,
    milestone_id: String,
    revision: String,
    context: String,
}

struct Panel {
    project_id: String,
    project_name: String,
    tasks: Vec<Task>,
    loaded: bool,
    opened: Vec<String>,
    handoffs: Vec<Handoff>,
    feedback: String,
}

impl Panel {
    fn new(project_id: &str, project_name: &str, tasks: Vec<Task>) -> Self {
        Self {
            project_id: project_id.to_string(),
            project_name: project_name.to_string(),
            tasks,
            loaded: true,
            opened: Vec::new(),
            handoffs: Vec::new(),
            feedback: String::new(),
        }
    }

    fn chat_source(&self, today: &str) -> Option<ChatSource> {
        if !self.loaded || self.project_id.is_empty() {
            return None;
        }
        let milestone = next_milestone(&self.tasks, today)?;
        if !is_milestone(milestone) || milestone.id.is_empty() {
            return None;
        }
        Some(ChatSource {
            project_id: self.project_id.clone(),
            project_name: self.project_name.clone(),
            milestone_id: milestone.id.clone(),
            milestone_name: milestone.name.clone(),
            revision: task_revision(&self.tasks),
        })
    }

    fn milestone_section_text(&self, today: &str) -> String {
        match next_milestone(&self.tasks, today) {
            Some(milestone) => format!(
                "Next milestone {}\n{}",
                milestone.name,
                date_of(&milestone.end_date)
            ),
            None => "No upcoming milestone.".to_string(),
        }
    }

    fn milestone_link(&self, today: &str) -> Option<String> {
        next_milestone(&self.tasks, today).map(|milestone| milestone.id.clone())
    }

    fn chat_button_text(&self, today: &str) -> String {
        let mut text = "Summarize the blockers for this milestone".to_string();
        if let Some(milestone) = next_milestone(&self.tasks, today) {
            text.push_str(": ");
            text.push_str(&milestone.name);
        }
        text
    }

    fn click_milestone_link(&mut self, today: &str) -> bool {
        match self.milestone_link(today) {
            Some(id) => {
                self.opened.push(id);
                true
            }
            None => false,
        }
    }

    fn click_chat(&mut self, today: &str) -> bool {
        let Some(source) = self.chat_source(today) else {
            self.feedback = "Select a milestone before summarizing its blockers.".to_string();
            return false;
        };
        self.handoffs.push(Handoff {
            project_id: source.project_id.clone(),
            milestone_id: source.milestone_id.clone(),
            revision: source.revision.clone(),
            context: format!(
                "Project {} · milestone {}",
                source.project_name, source.milestone_name
            ),
        });
        self.feedback = "Added to Chat as a draft. Nothing is sent from here.".to_string();
        true
    }
}

const TODAY: &str = "2026-12-16";

#[test]
fn source_selector_only_returns_open_upcoming_milestones_with_stable_order() {
    let source = suite("project/project-status-panel.js");
    require_text(
        &source,
        "return pct < 100 && status !== \"completed\" && status !== \"done\";",
        "open excludes completed/done and 100%",
    );
    require_text(
        &source,
        "return !!task.is_milestone || String(task.task_type || \"\").toLowerCase() === \"milestone\";",
        "milestone predicate",
    );
    require_text(
        &source,
        "var milestones = projectTasks.filter(isMilestone).filter(isOpen).filter(function (task) {",
        "selector filters milestones and open items",
    );
    require_text(&source, "var due = dateOf(task.end_date || task.endDate);", "due date normalized");
    require_text(&source, "return !due || due >= today;", "past-due excluded");
    require_text(
        &source,
        "if (dueA && dueB && dueA !== dueB) return dueA < dueB ? -1 : 1;",
        "nearest date wins",
    );
    require_text(&source, "if (dueA && !dueB) return -1;", "dated before undated");
    require_text(&source, "if (!dueA && dueB) return 1;", "undated follows dated");
    require_text(&source, "if (idA !== idB) return idA < idB ? -1 : 1;", "tie breaks by id");
    require_text(
        &source,
        "return String(a.name || a.title || \"\").localeCompare(String(b.name || b.title || \"\"));",
        "tie then breaks by name",
    );
    require_text(&source, "return milestones[0] || null;", "selector returns one item or null");
    require_text(&source, "var milestone = nextMilestone(tasks());", "chat source shares selector");
    require_text(&source, "if (!milestone || !isMilestone(milestone) || !id) return null;", "chat source rejects tasks");
    require_text(
        &source,
        "esc(t(\"project-no-milestone\", \"No upcoming milestone.\"))",
        "empty milestone copy",
    );
    require_text(&source, "data-project-task=\"", "panel link carries task id");
    require_text(&source, "class=\"btn-secondary project-blockers-chat\" data-blockers-chat", "Chat action");
    require_text(&source, "milestoneId: current.milestoneId,", "handoff scopes milestone id");
    require_text(
        &source,
        "t(\"project-blockers-context\", \"Project {project} · milestone {milestone}\", {",
        "handoff context names milestone",
    );
}

#[test]
fn selector_keeps_only_open_milestones_nearest_date_and_stable_tie() {
    let regular = Task::new("1", "Write copy")
        .with_percent(20)
        .with_end("2099-02-01");
    let done = Task::milestone("2", "Approved")
        .with_percent(100)
        .with_end("2099-01-01");
    let launch = Task::milestone("3", "Launch").with_end("2099-02-01");

    assert!(next_milestone(&[regular.clone()], TODAY).is_none(), "regular task alone is not a milestone");
    assert!(next_milestone(&[done.clone()], TODAY).is_none(), "completed milestone alone is not candidate");

    let launch_tasks = vec![done.clone(), launch.clone()];
    let picked = next_milestone(&launch_tasks, TODAY).map(|task| task.id.clone());
    assert_eq!(picked.as_deref(), Some("3"), "100% milestone skipped for Launch");

    let by_status = Task::milestone("m-done", "Done by status")
        .with_status("done")
        .with_percent(40)
        .with_end("2099-01-01");
    let completed = Task::milestone("m-completed", "Done by flag")
        .with_status("completed")
        .with_percent(5)
        .with_end("2099-01-01");
    let status_tasks = vec![by_status, completed, launch.clone()];
    let picked = next_milestone(&status_tasks, TODAY).map(|task| task.id.clone());
    assert_eq!(picked.as_deref(), Some("3"), "done/completed status skipped");

    assert_eq!(
        next_milestone(&[launch.clone()], TODAY).map(|task| task.id.as_str()),
        Some("3"),
        "launch control selected"
    );

    let later = Task::milestone("m-later", "Later").with_end("2099-12-01");
    let nearer = Task::milestone("m-nearer", "Nearer").with_end("2099-05-01");
    let input = vec![later.clone(), nearer.clone()];
    assert_eq!(
        next_milestone(&[later.clone(), nearer.clone()], TODAY).map(|task| task.id.as_str()),
        Some("m-nearer"),
        "nearest due date wins in reported order"
    );
    assert_eq!(
        next_milestone(&[nearer.clone(), later.clone()], TODAY).map(|task| task.id.as_str()),
        Some("m-nearer"),
        "nearest due date wins in reverse order"
    );
    assert_eq!(input[0].id, "m-later", "input order not mutated");
    assert_eq!(input[1].id, "m-nearer", "input order not mutated");

    let past = Task::milestone("m-past", "Past").with_percent(10).with_end("2000-01-01");
    assert!(next_milestone(&[past.clone()], TODAY).is_none(), "past-due milestone is not upcoming");
    assert_eq!(
        next_milestone(&[past, launch.clone()], TODAY).map(|task| task.id.as_str()),
        Some("3"),
        "past milestone skipped in favour of launch"
    );

    let undated = Task::milestone("m-undated", "Undated").with_end("");
    let dated = Task::milestone("m-dated", "Dated").with_end("2099-06-01");
    assert_eq!(
        next_milestone(&[undated.clone(), dated], TODAY).map(|task| task.id.as_str()),
        Some("m-dated"),
        "undated follows dated"
    );
    assert_eq!(
        next_milestone(&[undated], TODAY).map(|task| task.id.as_str()),
        Some("m-undated"),
        "undated open milestone still counts"
    );

    let tied_b = Task::milestone("m-b", "Alpha").with_end("2099-03-01");
    let tied_a = Task::milestone("m-a", "Zeta").with_end("2099-03-01");
    assert_eq!(
        next_milestone(&[tied_b, tied_a], TODAY).map(|task| task.id.as_str()),
        Some("m-a"),
        "same-date ties break by id"
    );
    let same_id_b = Task::milestone("m-same", "Beta").with_end("2099-03-01");
    let same_id_a = Task::milestone("m-same", "Alpha").with_end("2099-03-01");
    assert_eq!(
        next_milestone(&[same_id_b, same_id_a], TODAY).map(|task| task.name.as_str()),
        Some("Alpha"),
        "same-id ties break by name"
    );

    let early_task = Task::new("t-early", "Write copy")
        .with_percent(20)
        .with_end("2099-01-01");
    assert_eq!(
        next_milestone(&[early_task, launch], TODAY).map(|task| task.id.as_str()),
        Some("3"),
        "regular task never outranks milestone"
    );
}

#[test]
fn panel_milestone_link_and_chat_target_agree() {
    let regular = Task::new("1", "Write copy").with_percent(20).with_end("2099-02-01");
    let done = Task::milestone("2", "Approved")
        .with_percent(100)
        .with_end("2099-01-01");
    let launch = Task::milestone("3", "Launch").with_end("2099-02-01");

    let mut panel = Panel::new("p1", "Beta", vec![done, launch]);
    let section = panel.milestone_section_text(TODAY);
    assert!(section.contains("Launch"), "section shows Launch: {section}");
    assert!(!section.contains("Approved"), "section hides completed milestone: {section}");
    assert_eq!(panel.milestone_link(TODAY).as_deref(), Some("3"), "link carries task id");
    let chat_text = panel.chat_button_text(TODAY);
    assert!(chat_text.contains("Launch"), "chat action names Launch: {chat_text}");
    assert!(!chat_text.contains("Approved"), "chat action hides Approved: {chat_text}");

    assert!(panel.click_milestone_link(TODAY), "link click handled");
    assert_eq!(panel.opened, vec!["3".to_string()], "link opens same item");
    assert!(panel.click_chat(TODAY), "chat action stages draft");
    assert_eq!(panel.handoffs.len(), 1, "chat action stages one draft");
    assert_eq!(panel.handoffs[0].milestone_id, "3", "chat scope names milestone");
    assert_eq!(panel.handoffs[0].project_id, "p1", "chat scope names project");
    assert!(!panel.handoffs[0].revision.is_empty(), "chat scope carries task revision");
    assert!(panel.handoffs[0].context.contains("Launch"), "context names Launch");
    assert_eq!(
        panel.feedback,
        "Added to Chat as a draft. Nothing is sent from here.",
        "draft feedback"
    );

    let mut empty = Panel::new("p2", "Gamma", vec![regular]);
    let empty_section = empty.milestone_section_text(TODAY);
    assert!(
        empty_section.contains("No upcoming milestone."),
        "empty panel explains missing milestone: {empty_section}"
    );
    assert!(!empty_section.contains("Write copy"), "empty panel never shows regular task");
    assert!(empty.milestone_link(TODAY).is_none(), "empty panel has no milestone link");
    assert!(
        !empty.chat_button_text(TODAY).contains("Write copy"),
        "empty chat action never promotes regular task"
    );
    assert!(!empty.click_chat(TODAY), "empty chat action does not stage draft");
    assert!(empty.handoffs.is_empty(), "no handoff without milestone");
    assert!(empty.feedback.contains("Select a milestone"), "empty chat explains missing milestone");
}
