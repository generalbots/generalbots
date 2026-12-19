//! Core palette row types and deterministic ranking.

use super::palette_score::{best_score, command_aliases, command_needs, fold, parse_query, score_text};
use std::cmp::Ordering;

#[derive(Clone, Debug, Default)]
pub struct Command {
    pub name: String,
    pub label: String,
    pub summary: String,
    pub deep_link: Option<String>,
    pub method: Option<String>,
    pub path: Option<String>,
    pub navigation: Option<bool>,
    pub aliases: Vec<String>,
    pub category: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct App {
    pub id: String,
    pub title: String,
    pub keywords: String,
    pub description: String,
    pub commands: Vec<Command>,
    pub toolwindow: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LocalCommand {
    pub id: String,
    pub app_id: String,
    pub app_title: String,
    pub label: String,
    pub shortcut: String,
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    App,
    Command,
    Local,
}

#[derive(Clone, Debug)]
pub struct RankRow {
    pub kind: RowKind,
    pub app_id: String,
    pub app_title: String,
    pub title: String,
    pub destination: String,
    pub summary: String,
    pub shortcut: String,
    pub order: String,
    pub command: Option<Command>,
    pub local_id: Option<String>,
    pub needs: Vec<String>,
    pub score: i32,
    pub exact: bool,
    pub exact_id: bool,
    pub local: bool,
    pub focused: bool,
    pub aria_disabled: bool,
    pub group: &'static str,
}

pub struct RankOptions<'a> {
    pub query: &'a str,
    pub apps: &'a [App],
    pub focused: &'a str,
    pub app_filter: &'a str,
    pub local_commands: &'a [LocalCommand],
}
fn group_order(group: &str) -> i32 {
    match group {
        "action" => 0,
        "application" => 1,
        "help" => 2,
        _ => 3,
    }
}

fn compare_text(a: &str, b: &str) -> Ordering {
    fold(a).cmp(&fold(b))
}

pub fn compare_rows(a: &RankRow, b: &RankRow) -> Ordering {
    b.score
        .cmp(&a.score)
        .then_with(|| match (a.local, b.local) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        })
        .then_with(|| match (a.exact_id, b.exact_id) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        })
        .then_with(|| match (a.exact, b.exact) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        })
        .then_with(|| match (a.focused, b.focused) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        })
        .then_with(|| group_order(a.group).cmp(&group_order(b.group)))
        .then_with(|| compare_text(&a.title, &b.title))
        .then_with(|| a.order.cmp(&b.order))
}

fn order_rows(mut rows: Vec<RankRow>) -> Vec<RankRow> {
    let mut ranked = rows.clone();
    ranked.sort_by(compare_rows);
    let mut group_rank: Vec<&'static str> = Vec::new();
    for row in &ranked {
        if !group_rank.contains(&row.group) {
            group_rank.push(row.group);
        }
    }
    rows.sort_by(|a, b| {
        let left = group_rank
            .iter()
            .position(|group| *group == a.group)
            .unwrap_or(usize::MAX);
        let right = group_rank
            .iter()
            .position(|group| *group == b.group)
            .unwrap_or(usize::MAX);
        left.cmp(&right).then_with(|| compare_rows(a, b))
    });
    rows
}

pub fn rank(options: &RankOptions<'_>) -> Vec<RankRow> {
    let parsed = parse_query(options.query);
    let needle = parsed.needle.as_str();
    let assistant = parsed.assistant;
    let qualified = needle.contains('.');
    let mut rows = Vec::new();

    for app in options.apps {
        if app.toolwindow || app.id.starts_with("vibe-") {
            continue;
        }
        if !options.app_filter.is_empty() && app.id != options.app_filter {
            continue;
        }
        let title = if app.title.is_empty() {
            app.id.clone()
        } else {
            app.title.clone()
        };
        if !assistant {
            let keywords = app.keywords.as_str();
            let app_score = best_score(&[title.as_str(), app.id.as_str(), keywords], needle);
            let broad = best_score(&[app.description.as_str()], needle);
            let mut score = app_score.max(if broad > 0 { broad - 100 } else { 0 });
            if needle.is_empty() {
                score = 1;
            }
            if score > 0 {
                rows.push(RankRow {
                    kind: RowKind::App,
                    app_id: app.id.clone(),
                    app_title: title.clone(),
                    title: title.clone(),
                    destination: format!("Open {title}"),
                    summary: String::new(),
                    shortcut: String::new(),
                    order: format!("{title}\0{}", app.id),
                    command: None,
                    local_id: None,
                    needs: Vec::new(),
                    score,
                    exact: app_score == 1000,
                    exact_id: false,
                    local: false,
                    focused: app.id == options.focused,
                    aria_disabled: false,
                    group: "application",
                });
            }
        }
        for command in &app.commands {
            let label = if !command.label.is_empty() {
                command.label.clone()
            } else if !command.name.is_empty() {
                command.name.clone()
            } else {
                String::new()
            };
            let full_name = fold(&command.name);
            let name_score = if !full_name.is_empty() {
                score_text(&command.name, needle, !qualified)
            } else {
                0
            };
            let exact_id = !needle.is_empty() && full_name == needle;
            let label_score = best_score(&[label.as_str()], needle);
            let aliases = command_aliases(command);
            let alias_refs: Vec<&str> = aliases.iter().map(String::as_str).collect();
            let alias_score = best_score(&alias_refs, needle);
            let mut value = if assistant {
                if qualified {
                    name_score
                } else {
                    name_score.max(label_score).max(alias_score)
                }
            } else {
                let summary_score = best_score(&[command.summary.as_str()], needle);
                let summary_part = if summary_score > 0 {
                    summary_score - 100
                } else {
                    0
                };
                name_score
                    .max(label_score)
                    .max(alias_score)
                    .max(summary_part)
            };
            if needle.is_empty() {
                value = 1;
            }
            if value <= 0 {
                continue;
            }
            let help = command.category == "help" || command.kind == "help";
            let destination = if command.name.is_empty() {
                title.clone()
            } else {
                format!("{title} · {}", command.name)
            };
            let order = format!("{label}\0{}\0{}", command.name, app.id);
            rows.push(RankRow {
                kind: RowKind::Command,
                app_id: app.id.clone(),
                app_title: title.clone(),
                title: label,
                destination,
                summary: command.summary.clone(),
                shortcut: String::new(),
                order,
                command: Some(command.clone()),
                local_id: None,
                needs: command_needs(command),
                score: value,
                exact: exact_id || label_score == 1000 || alias_score == 1000,
                exact_id,
                local: false,
                focused: app.id == options.focused,
                aria_disabled: false,
                group: if help { "help" } else { "action" },
            });
        }
    }

    if !assistant && !needle.is_empty() {
        for local in options.local_commands {
            let id = local.id.clone();
            if id.is_empty() {
                continue;
            }
            if !options.app_filter.is_empty() && local.app_id != options.app_filter {
                continue;
            }
            let label = if local.label.is_empty() {
                id.clone()
            } else {
                local.label.clone()
            };
            let name_score = score_text(&id, needle, !qualified);
            let label_score = best_score(&[label.as_str()], needle);
            let value = name_score.max(label_score);
            if value <= 0 {
                continue;
            }
            let exact_id = fold(&id) == needle;
            let order = format!("{label}\0{id}\0{}", local.app_id);
            rows.push(RankRow {
                kind: RowKind::Local,
                app_id: local.app_id.clone(),
                app_title: local.app_title.clone(),
                title: label,
                destination: local.app_title.clone(),
                summary: String::new(),
                shortcut: local.shortcut.clone(),
                order,
                command: None,
                local_id: Some(id),
                needs: Vec::new(),
                score: value,
                exact: label_score == 1000 || exact_id,
                exact_id,
                local: true,
                focused: local.app_id == options.focused,
                aria_disabled: local.disabled,
                group: "action",
            });
        }
    }

    order_rows(rows)
}
