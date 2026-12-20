use super::support::interpolate;
use regex::Regex;
use std::cell::Cell;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Command {
    pub name: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub derived: bool,
    pub navigation: bool,
    pub deep_link: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct App {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub keywords: &'static str,
    pub url: &'static str,
    pub enabled: bool,
    pub openable: bool,
    pub open_blocker: &'static str,
    pub requires: Option<&'static str>,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug)]
pub struct MatchResult {
    pub rank: i32,
    pub command: Option<Command>,
    pub task: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub app_index: usize,
    pub found: MatchResult,
}

impl Entry {
    pub fn app_id<'a>(&self, catalog: &'a [App]) -> &'a str {
        catalog[self.app_index].id
    }
}

#[derive(Clone, Debug)]
struct IndexedCommand {
    raw: Command,
    label_norm: String,
    text: String,
}

#[derive(Clone, Debug)]
struct TaskEntry {
    label: String,
    text: String,
}

#[derive(Clone, Debug)]
struct IndexEntry {
    title: String,
    text: String,
    commands: Vec<IndexedCommand>,
    tasks: Vec<TaskEntry>,
}

pub struct StoreSearch {
    pub lang: String,
    pub task_map: BTreeMap<String, String>,
    calls: Cell<usize>,
    indexed_catalog: Option<usize>,
    indexed_locale: Option<String>,
    index: BTreeMap<String, IndexEntry>,
}

fn task_keys(app_id: &str) -> &'static [&'static str] {
    match app_id {
        "clock" => &["store-task-timezones", "store-task-stopwatch"],
        "timer" => &["store-task-stopwatch"],
        "translation" => &["store-task-translation"],
        _ => &[],
    }
}

fn stop_word(token: &str) -> bool {
    matches!(
        token,
        "a" | "an" | "the" | "to" | "for" | "of" | "in" | "on" | "my" | "me" | "your"
            | "with" | "and" | "or" | "uma" | "um" | "de" | "da" | "do" | "das" | "dos"
            | "para" | "por" | "com" | "e" | "o" | "os" | "as"
    )
}

pub fn normalize(value: &str) -> String {
    let mut out = String::new();
    for ch in value.to_lowercase().chars() {
        let base = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ý' | 'ÿ' => 'y',
            other => other,
        };
        out.push(base);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stem(word: &str) -> String {
    if word.len() > 4 && word.ends_with("ing") {
        let base = &word[..word.len() - 3];
        let last = base.chars().last().unwrap_or(' ');
        if base.len() <= 4 && "bcdfghjklmnpqrstvwxz".contains(last) {
            return format!("{base}e");
        }
        return base.to_string();
    }
    if word.len() > 3 && word.ends_with("ies") {
        return format!("{}y", &word[..word.len() - 3]);
    }
    if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        return word[..word.len() - 1].to_string();
    }
    word.to_string()
}

fn tokens(text: &str) -> Vec<String> {
    let normalized = normalize(text);
    let splitter = match Regex::new(r"[^a-z0-9]+") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    splitter
        .split(&normalized)
        .filter(|part| !part.is_empty())
        .map(stem)
        .collect()
}

fn text_matches(haystack: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = normalize(haystack);
    if text.contains(query) {
        return true;
    }
    let words = tokens(&text);
    let wanted: Vec<String> = tokens(query)
        .into_iter()
        .filter(|token| token.len() > 1 && !stop_word(token))
        .collect();
    if wanted.is_empty() {
        return text.contains(query);
    }
    wanted.iter().all(|needle| {
        words
            .iter()
            .any(|word| word == needle || word.starts_with(needle) || needle.starts_with(word))
    })
}

impl StoreSearch {
    pub fn new(lang: &str, task_map: BTreeMap<String, String>) -> Self {
        Self {
            lang: lang.to_string(),
            task_map,
            calls: Cell::new(0),
            indexed_catalog: None,
            indexed_locale: None,
            index: BTreeMap::new(),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.get()
    }

    pub fn set_lang(&mut self, lang: &str) {
        self.lang = lang.to_string();
    }

    fn tr(&self, key: &str, fallback: &str, params: &[(&str, String)]) -> String {
        self.calls.set(self.calls.get() + 1);
        let base = match self.task_map.get(key) {
            Some(value) if !value.is_empty() => value.clone(),
            _ => fallback.to_string(),
        };
        interpolate(&base, params)
    }

    pub fn ensure(&mut self, catalog: &[App], catalog_id: usize) {
        let locale = self.lang.clone();
        if self.indexed_catalog == Some(catalog_id) && self.indexed_locale.as_deref() == Some(&locale)
        {
            return;
        }
        self.indexed_catalog = Some(catalog_id);
        self.indexed_locale = Some(locale);
        self.index.clear();
        for app in catalog {
            let commands: Vec<IndexedCommand> = app
                .commands
                .iter()
                .filter(|cmd| !cmd.label.is_empty() && !cmd.derived)
                .map(|cmd| IndexedCommand {
                    raw: cmd.clone(),
                    label_norm: normalize(cmd.label),
                    text: normalize(&format!("{} {}", cmd.label, cmd.summary)),
                })
                .collect();
            let tasks: Vec<TaskEntry> = task_keys(app.id)
                .iter()
                .map(|key| self.tr(key, "", &[]))
                .filter(|label| !label.is_empty())
                .map(|label| TaskEntry {
                    text: normalize(&label),
                    label,
                })
                .collect();
            self.index.insert(
                app.id.to_string(),
                IndexEntry {
                    title: normalize(app.title),
                    text: normalize(&format!(
                        "{} {} {}",
                        app.title, app.description, app.keywords
                    )),
                    commands,
                    tasks,
                },
            );
        }
    }

    fn match_app(&self, app: &App, query: &str) -> Option<MatchResult> {
        let q = normalize(query);
        if q.is_empty() {
            return Some(MatchResult {
                rank: 0,
                command: None,
                task: None,
            });
        }
        let entry = self.index.get(app.id)?;
        if entry.title == q {
            return Some(MatchResult {
                rank: 0,
                command: None,
                task: None,
            });
        }
        let mut best: Option<MatchResult> = None;
        if entry.title.starts_with(&q) {
            best = Some(MatchResult {
                rank: 1,
                command: None,
                task: None,
            });
        } else if entry.title.contains(&q) {
            best = Some(MatchResult {
                rank: 2,
                command: None,
                task: None,
            });
        }
        for cmd in &entry.commands {
            let rank = if cmd.label_norm == q {
                3
            } else if cmd.label_norm.starts_with(&q) {
                4
            } else if text_matches(&cmd.text, &q) {
                5
            } else {
                -1
            };
            if rank != -1 && best.as_ref().map_or(true, |current| rank < current.rank) {
                best = Some(MatchResult {
                    rank,
                    command: Some(cmd.raw.clone()),
                    task: None,
                });
            }
        }
        for task in &entry.tasks {
            if text_matches(&task.text, &q) && best.as_ref().map_or(true, |current| 6 < current.rank)
            {
                best = Some(MatchResult {
                    rank: 6,
                    command: None,
                    task: Some(task.label.clone()),
                });
            }
        }
        if best.is_none() && text_matches(&entry.text, &q) {
            best = Some(MatchResult {
                rank: 7,
                command: None,
                task: None,
            });
        }
        best
    }

    pub fn filter(
        &mut self,
        catalog: &[App],
        catalog_id: usize,
        category: &str,
        query: &str,
    ) -> Vec<Entry> {
        let q = normalize(query);
        self.ensure(catalog, catalog_id);
        let mut list = Vec::new();
        for (app_index, app) in catalog.iter().enumerate() {
            if !category.is_empty() && category != "all" && app.category != category {
                continue;
            }
            if let Some(found) = self.match_app(app, &q) {
                list.push(Entry { app_index, found });
            }
        }
        if !q.is_empty() {
            list.sort_by_key(|entry| entry.found.rank);
        }
        list
    }

    pub fn render_match(
        &self,
        app: &App,
        found: &MatchResult,
        openable: bool,
        blocker: &str,
    ) -> String {
        if found.command.is_none() && found.task.is_none() {
            return String::new();
        }
        let kind = if found.command.is_some() {
            "command"
        } else {
            "task"
        };
        let mut html = format!(
            r#"<div class="store-match" data-store-match="{kind}">"#
        );
        if let Some(cmd) = &found.command {
            let navigation =
                cmd.navigation && cmd.deep_link.is_some() && openable;
            let label = if !cmd.label.is_empty() {
                cmd.label
            } else {
                cmd.name
            };
            let action = self.tr(
                "store-match-action",
                "Matched action: {label}",
                &[("label", label.to_string())],
            );
            html.push_str(&format!(
                r#"<div class="store-match-row"><span class="store-match-label">{}</span>"#,
                store_escape(&action)
            ));
            if navigation {
                let open = self.tr("store-match-open", "Open app", &[]);
                html.push_str(&format!(
                    r#"<button type="button" class="store-match-open" data-match-open="{}">{}</button>"#,
                    store_escape(app.id),
                    store_escape(&open)
                ));
            }
            html.push_str("</div>");
            if !cmd.summary.is_empty() {
                html.push_str(&format!(
                    r#"<span class="store-match-summary">{}</span>"#,
                    store_escape(cmd.summary)
                ));
            }
        } else if let Some(task) = &found.task {
            let matched = self.tr(
                "store-match-task",
                "Matches: {label}",
                &[("label", task.clone())],
            );
            html.push_str(&format!(
                r#"<div class="store-match-row"><span class="store-match-label">{}</span></div>"#,
                store_escape(&matched)
            ));
        }
        if let Some(req) = app.requires {
            if !req.is_empty() {
                let requires = self.tr(
                    "store-detail-requires",
                    "Requires: {name}",
                    &[("name", req.to_string())],
                );
                html.push_str(&format!(
                    r#"<span class="store-match-requires">{}</span>"#,
                    store_escape(&requires)
                ));
            }
        }
        let is_navigation = found
            .command
            .as_ref()
            .map_or(false, |cmd| cmd.navigation && cmd.deep_link.is_some());
        if !openable {
            html.push_str(&format!(
                r#"<span class="store-match-blocked">{}</span>"#,
                store_escape(blocker)
            ));
        } else if !is_navigation {
            let next = self.tr(
                "store-match-next",
                "Open this app to use this action.",
                &[],
            );
            html.push_str(&format!(
                r#"<span class="store-match-next">{}</span>"#,
                store_escape(&next)
            ));
        }
        html.push_str("</div>");
        html
    }
}

fn store_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
