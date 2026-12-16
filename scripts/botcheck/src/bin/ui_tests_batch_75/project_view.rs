use crate::project_preview::{is_stale, preview_move};
use crate::project_simulation::{contributors, create_calendar, Model};
use crate::project_types::{
    Assignment, Contributor, LoadRow, MoveRequest, Options, Preview, Resource, Task,
    TaskDescription,
};
use crate::support::{date_from_day, escape_html, format_number};

fn hours(value: f64) -> String {
    format!("{}h", format_number(value))
}

fn days(value: i64) -> String {
    format!("{value}d")
}

fn reason_label(reason: &str) -> String {
    match reason {
        "time-off" => "Time off".to_string(),
        "holiday" => "Holiday".to_string(),
        "weekend" => "Non-working day".to_string(),
        _ => String::new(),
    }
}

pub fn status_label(status: &str) -> &'static str {
    match status {
        "feasible" => "Feasible",
        "overload" => "Still overloaded",
        "blocked" => "Blocked by a dependency",
        "delay" => "Delays the milestone",
        "unknown" => "Unknown — missing estimates",
        "cycle" => "Blocked by a dependency cycle",
        _ => "Cannot preview",
    }
}

fn task_cell(row: &LoadRow) -> String {
    if row.tasks.is_empty() {
        return "<span class=\"project-load-muted\">—</span>".to_string();
    }
    let mut parts: Vec<String> = row
        .tasks
        .iter()
        .map(|task| {
            format!(
                "<span class=\"project-load-task\" data-task-id=\"{}\">{} <span class=\"project-load-muted\">{}</span></span>",
                escape_html(&task.id),
                escape_html(&task.name),
                escape_html(&hours(task.hours))
            )
        })
        .collect();
    if row.unknown {
        parts.push(
            "<span class=\"project-load-badge is-unknown\">Missing estimate</span>".to_string(),
        );
    }
    let reason = reason_label(&row.reason);
    if !reason.is_empty() {
        parts.push(format!(
            "<span class=\"project-load-badge\">{}</span>",
            escape_html(&reason)
        ));
    }
    parts.join(" ")
}

pub fn render_load_table(model: &Model) -> String {
    if model.rows.is_empty() {
        return "<div class=\"empty-state-inline\" role=\"status\">No dated effort to simulate. Add hours to assignments to see the load.</div>".to_string();
    }
    let head = concat!(
        "<tr>",
        "<th scope=\"col\">Resource</th>",
        "<th scope=\"col\">Day</th>",
        "<th scope=\"col\" class=\"num\">Assigned</th>",
        "<th scope=\"col\" class=\"num\">Available</th>",
        "<th scope=\"col\" class=\"num\">Over</th>",
        "<th scope=\"col\">Tasks</th>",
        "</tr>"
    );
    let mut body = String::new();
    for row in &model.rows {
        let over = row.overload > 0.0;
        let over_class = if over { " is-over" } else { "" };
        let over_value = if over {
            escape_html(&hours(row.overload))
        } else {
            "—".to_string()
        };
        body.push_str(&format!(
            "<tr class=\"project-load-row{over_class}\" data-resource-id=\"{}\" data-day=\"{}\">",
            escape_html(&row.resource_id),
            escape_html(&row.date)
        ));
        body.push_str(&format!(
            "<td>{}</td><td>{}</td>",
            escape_html(&row.resource_name),
            escape_html(&row.date)
        ));
        body.push_str(&format!(
            "<td class=\"num\">{}</td><td class=\"num\">{}</td>",
            escape_html(&hours(row.allocated)),
            escape_html(&hours(row.capacity))
        ));
        body.push_str(&format!(
            "<td class=\"num project-load-over{over_class}\">{over_value}</td>"
        ));
        body.push_str(&format!("<td>{}</td></tr>", task_cell(row)));
    }
    format!(
        "<div class=\"project-load-table-wrap\"><table class=\"task-list-table project-load-table\"><caption class=\"project-load-caption\">Workload by person and day</caption><thead>{head}</thead><tbody>{body}</tbody></table></div>"
    )
}

fn describe_dates(entry: &TaskDescription) -> String {
    let critical = if entry.is_critical {
        " · Critical"
    } else {
        ""
    };
    format!(
        "{} → {} · Total float {}{}",
        escape_html(&entry.early_start),
        escape_html(&entry.early_finish),
        escape_html(&days(entry.total_float)),
        critical
    )
}

pub fn render_preview(preview: Option<&Preview>) -> String {
    let preview = match preview {
        Some(value) => value,
        None => {
            return "<p class=\"project-load-muted\" role=\"status\">Cannot preview</p>".to_string()
        }
    };
    let mut impacted = String::new();
    for entry in &preview.impacted_tasks {
        impacted.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_html(&entry.name),
            describe_dates(&entry.before),
            describe_dates(&entry.after)
        ));
    }
    let mut violations = String::new();
    for violation in &preview.violated_dependencies {
        violations.push_str(&format!(
            "<li>{} cannot start on {}: {} finishes on {}.</li>",
            escape_html(&violation.task_name),
            escape_html(&violation.requested),
            escape_html(&violation.predecessor_name),
            escape_html(&violation.required)
        ));
    }
    let mut notes: Vec<String> = Vec::new();
    if preview.move.snapped {
        notes.push(
            "The target is not a working day; the nearest working day was used.".to_string(),
        );
    }
    if preview.critical_changed {
        notes.push("The critical path changed.".to_string());
    }
    let before_name = preview
        .milestone
        .before
        .name
        .clone()
        .or_else(|| preview.milestone.before.id.clone())
        .unwrap_or_else(|| "—".to_string());
    let before_date = if preview.milestone.before.date.is_empty() {
        "—"
    } else {
        preview.milestone.before.date.as_str()
    };
    let after_date = if preview.milestone.after.date.is_empty() {
        "—"
    } else {
        preview.milestone.after.date.as_str()
    };
    let mut html = format!(
        "<div class=\"project-load-result\" data-status=\"{}\"><h4 class=\"project-load-result-title\">Temporary move: {} {} → {}</h4><p class=\"project-load-status\" data-status=\"{}\">{}</p><p class=\"project-load-line\"><strong>Milestone</strong> {}: {} → {}</p><p class=\"project-load-line\"><strong>Overload on affected days</strong> {} → {}</p>",
        escape_html(&preview.status),
        escape_html(&preview.move.task_name),
        escape_html(&preview.move.from_date),
        escape_html(&preview.move.to_date),
        escape_html(&preview.status),
        escape_html(status_label(&preview.status)),
        escape_html(&before_name),
        escape_html(before_date),
        escape_html(after_date),
        escape_html(&hours(preview.load.before.total)),
        escape_html(&hours(preview.load.after.total))
    );
    if !impacted.is_empty() {
        html.push_str(&format!(
            "<div class=\"project-load-impact-wrap\"><table class=\"task-list-table project-load-impact\"><caption>Impacted tasks</caption><thead><tr><th scope=\"col\">Task</th><th scope=\"col\">Before</th><th scope=\"col\">After</th></tr></thead><tbody>{impacted}</tbody></table></div>"
        ));
    }
    if !violations.is_empty() {
        html.push_str(&format!(
            "<ul class=\"project-load-violations\">{violations}</ul>"
        ));
    }
    if !notes.is_empty() {
        html.push_str(&format!(
            "<p class=\"project-load-muted\">{}</p>",
            escape_html(&notes.join(" "))
        ));
    }
    html.push_str("</div>");
    html
}

pub fn render_stale() -> String {
    "<p class=\"project-load-muted\" role=\"status\">This preview was discarded because the project changed.</p>".to_string()
}

pub struct Panel {
    pub tasks: Vec<Task>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<Assignment>,
    pub options: Options,
    pub revision: String,
    pub section_count: usize,
    pub row_count: usize,
    pub over_row_count: usize,
    pub candidate: String,
    pub target: String,
    pub preview_html: String,
    pub initial_candidates: Vec<Contributor>,
}

impl Panel {
    pub fn mount(
        tasks: Vec<Task>,
        resources: Vec<Resource>,
        assignments: Vec<Assignment>,
        options: Options,
        model: &Model,
        revision: String,
    ) -> Self {
        let candidates = contributors(model);
        let candidate = candidates
            .first()
            .map(|item| item.task_id.clone())
            .unwrap_or_default();
        let target = candidates
            .first()
            .map(|item| {
                let calendar = create_calendar(&options);
                date_from_day(calendar.shift(item.day, 1))
            })
            .unwrap_or_default();
        let over_row_count = model.rows.iter().filter(|row| row.overload > 0.0).count();
        Self {
            tasks,
            resources,
            assignments,
            options,
            revision,
            section_count: 1,
            row_count: model.rows.len(),
            over_row_count,
            candidate,
            target,
            preview_html: String::new(),
            initial_candidates: candidates,
        }
    }

    pub fn preview_click(&mut self) {
        let request = MoveRequest {
            task_id: if self.candidate.is_empty() {
                None
            } else {
                Some(self.candidate.clone())
            },
            to_date: if self.target.is_empty() {
                None
            } else {
                Some(self.target.clone())
            },
            ..MoveRequest::default()
        };
        let result = preview_move(
            &self.tasks,
            &self.resources,
            &self.assignments,
            &self.options,
            &request,
        );
        match result {
            Some(preview) if !is_stale(Some(&preview), Some(&self.revision)) => {
                self.preview_html = render_preview(Some(&preview));
            }
            Some(_) => {
                self.preview_html = render_stale();
            }
            None => {
                self.preview_html = render_preview(None);
            }
        }
    }

    pub fn discard_click(&mut self) {
        self.preview_html.clear();
    }
}
