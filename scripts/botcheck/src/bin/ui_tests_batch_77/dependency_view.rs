//! Rust port of the Tasks dependency editor markup (#4110).

use crate::dependency_model as model;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub links: Vec<String>,
    pub baseline: Vec<String>,
    pub query: String,
    pub preview_id: String,
    pub notice: String,
    pub notice_kind: String,
    pub saving: bool,
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn link_items(links: &[model::Link], upstream: bool) -> String {
    if links.is_empty() {
        let empty = if upstream {
            "No upstream tasks."
        } else {
            "This task does not block any other task."
        };
        return format!("<li class=\"gb-dep-empty\">{}</li>", esc(empty));
    }
    links
        .iter()
        .map(|entry| {
            let label = if entry.available && !entry.title.is_empty() {
                entry.title.clone()
            } else {
                "Unavailable task".to_string()
            };
            let mut actions = String::new();
            if entry.available {
                actions.push_str(&format!(
                    "<button type=\"button\" class=\"gb-dep-btn ghost\" data-gb-dep-goto=\"{}\">Open</button>",
                    esc(&entry.id)
                ));
            }
            if upstream {
                actions.push_str(&format!(
                    "<button type=\"button\" class=\"gb-dep-btn ghost\" data-gb-dep-remove=\"{}\">&times;</button>",
                    esc(&entry.id)
                ));
            }
            format!(
                "<li class=\"gb-dep-link\"><span class=\"gb-dep-link-name\">{}</span><span class=\"gb-dep-link-status\">{}</span>{}</li>",
                esc(&label),
                esc(&entry.status),
                actions
            )
        })
        .collect()
}

fn preview_html(task: &model::Task, draft: &Draft, index: &BTreeMap<String, model::Task>) -> String {
    if draft.preview_id.is_empty() {
        return String::new();
    }
    let cancel = "<button type=\"button\" class=\"gb-dep-btn\" data-gb-dep-cancel=\"1\">Cancel</button>";
    if !index.contains_key(&draft.preview_id) {
        return format!(
            "<div class=\"gb-dep-preview\" role=\"status\" aria-live=\"polite\"><p>Dependency preview</p><p>Unavailable task</p>{cancel}</div>"
        );
    }
    let valid = model::validate_add(index, &task.id, &draft.links, &draft.preview_id);
    if !valid.ok && valid.code == "cycle" {
        let middle = if valid.cycle.len() >= 2 {
            &valid.cycle[1..valid.cycle.len() - 1]
        } else {
            &[][..]
        };
        let gotos: String = middle
            .iter()
            .map(|id| {
                format!(
                    "<button type=\"button\" class=\"gb-dep-btn ghost\" data-gb-dep-goto=\"{}\">Go to {}</button>",
                    esc(id),
                    esc(&model::cycle_text(index, &[id.clone()]))
                )
            })
            .collect();
        return format!(
            "<div class=\"gb-dep-preview cycle\" role=\"alert\"><p>Circular dependency</p><p>This link would create a cycle: {}</p><div class=\"gb-dep-preview-actions\">{gotos}{cancel}</div></div>",
            esc(&model::cycle_text(index, &valid.cycle))
        );
    }
    if !valid.ok {
        let code_text = if valid.code == "self" {
            "A task cannot be blocked by itself."
        } else {
            "This task is already a prerequisite."
        };
        return format!(
            "<div class=\"gb-dep-preview\" role=\"alert\"><p>Dependency preview</p><p>{}</p><div class=\"gb-dep-preview-actions\">{cancel}</div></div>",
            esc(code_text)
        );
    }
    let candidate_name = match index.get(&draft.preview_id) {
        Some(candidate) => candidate.title.clone(),
        None => draft.preview_id.clone(),
    };
    format!(
        "<div class=\"gb-dep-preview\" role=\"status\" aria-live=\"polite\"><p>Dependency preview</p><p>This link makes {} wait for {}.</p><div class=\"gb-dep-preview-actions\"><button type=\"button\" class=\"gb-dep-btn primary\" data-gb-dep-confirm=\"1\">Add prerequisite</button>{cancel}</div></div>",
        esc(&task.title),
        esc(&candidate_name)
    )
}

pub fn section_html(
    task: &model::Task,
    draft: &Draft,
    index: &BTreeMap<String, model::Task>,
    dirty: bool,
    error: bool,
    return_to: &str,
    return_dirty: bool,
) -> String {
    let (_, downstream) = model::link_model(index, &task.id);
    let upstream: Vec<model::Link> = draft
        .links
        .iter()
        .map(|id| model::link_for(index, id))
        .collect();
    let mut html = String::from(
        "<section class=\"gb-task-deps\" aria-labelledby=\"gb-task-deps-title\"><div class=\"gb-task-deps-head\"><h4 id=\"gb-task-deps-title\">Dependencies</h4><p class=\"gb-dep-muted\">Manual dependency changes update readiness only; they never start an automation retry.</p></div>",
    );
    if !return_to.is_empty() && return_to != task.id && return_dirty {
        let name = match index.get(return_to) {
            Some(found) if !found.title.is_empty() => found.title.clone(),
            _ => return_to.to_string(),
        };
        html.push_str(&format!(
            "<div class=\"gb-dep-return\" role=\"status\" aria-live=\"polite\"><button type=\"button\" class=\"gb-dep-btn\" data-gb-dep-return=\"{}\">Return to unsaved draft for {}</button></div>",
            esc(return_to),
            esc(&name)
        ));
    }
    if error {
        html.push_str(
            "<p class=\"gb-dep-notice error\" role=\"alert\">Could not load dependencies. <button type=\"button\" class=\"gb-dep-btn ghost\" data-gb-dep-reload=\"1\">Retry</button></p>",
        );
    }
    html.push_str(&format!(
        "<div class=\"gb-task-deps-columns\"><div class=\"gb-task-deps-column\"><h5 class=\"gb-dep-subtitle\">Blocked by (upstream)</h5><ul class=\"gb-dep-list\">{}</ul></div><div class=\"gb-task-deps-column\"><h5 class=\"gb-dep-subtitle\">Blocks (downstream)</h5><ul class=\"gb-dep-list\">{}</ul></div></div>",
        link_items(&upstream, true),
        link_items(&downstream, false)
    ));
    html.push_str(&format!(
        "<div class=\"gb-dep-picker\" role=\"search\"><label class=\"gb-dep-label\" for=\"gb-dep-search\">Add prerequisite</label><input type=\"search\" id=\"gb-dep-search\" class=\"gb-dep-search\" data-gb-dep-search=\"1\" value=\"{}\" autocomplete=\"off\" placeholder=\"Search tasks by title or ID\" /><p class=\"gb-dep-muted\" id=\"gb-dep-search-hint\">Type at least one letter to find a task.</p><div id=\"gb-dep-results\" class=\"gb-dep-search-results\"></div></div>",
        esc(&draft.query)
    ));
    html.push_str(&preview_html(task, draft, index));
    if !draft.notice.is_empty() {
        let role = if draft.notice_kind == "error" {
            "alert"
        } else {
            "status"
        };
        html.push_str(&format!(
            "<p class=\"gb-dep-notice {}\" role=\"{role}\" aria-live=\"polite\">{}</p>",
            esc(&draft.notice_kind),
            esc(&draft.notice)
        ));
    }
    html.push_str("<div class=\"gb-dep-actions\"><button type=\"button\" class=\"gb-dep-btn primary\" data-gb-dep-save=\"1\"");
    if !(dirty && !draft.saving) {
        html.push_str(" disabled");
    }
    if draft.saving {
        html.push_str(" aria-busy=\"true\"");
    }
    html.push_str(">Save dependencies</button>");
    if dirty {
        html.push_str(&format!(
            "<span class=\"gb-dep-draft\">Unsaved changes ({})</span>",
            model::draft_count(&draft.baseline, &draft.links)
        ));
    }
    html.push_str("</div></section>");
    html
}
