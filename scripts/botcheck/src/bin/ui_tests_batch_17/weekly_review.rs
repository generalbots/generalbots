//! Port of `3374_weekly_review_test.js` (model + rendering).

use super::{escape_html, field_str};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Filters {
    pub period: String,
    pub owner: String,
    pub team: String,
}

#[derive(Clone, Debug, Default)]
pub struct FakeSelect {
    pub html: String,
    pub value: String,
}

impl FakeSelect {
    pub fn set_html(&mut self, html: String) {
        self.html = html;
        match selected_option_value(&self.html) {
            Some(value) => self.value = value,
            None => {
                if self.html.is_empty() {
                    self.value.clear();
                }
            }
        }
    }
}

fn selected_option_value(html: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(relative) = html[search_from..].find(" selected>") {
        let selected_pos = search_from + relative;
        if let Some(option_pos) = html[..selected_pos].rfind("<option value=\"") {
            let start = option_pos + "<option value=\"".len();
            if let Some(end_relative) = html[start..selected_pos].find('"') {
                return Some(html[start..start + end_relative].to_string());
            }
        }
        search_from = selected_pos + 1;
    }
    None
}

fn js_number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

fn number(value: Option<&Value>, has_data: bool) -> String {
    if !has_data {
        return "—".to_string();
    }
    match value {
        None | Some(Value::Null) => "—".to_string(),
        Some(Value::String(text)) if text.is_empty() => "—".to_string(),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(parsed) => js_number(parsed),
            None => number.to_string(),
        },
        Some(Value::String(text)) => match text.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() => js_number(parsed),
            _ => text.clone(),
        },
        Some(other) => other.to_string(),
    }
}

fn unit_suffix(item: &Value) -> String {
    let unit = field_str(item, "unit");
    if unit.is_empty() {
        String::new()
    } else {
        format!(" {}", escape_html(unit))
    }
}

fn category_label(category: &str) -> &'static str {
    match category {
        "failed_automation" => "Failed automation",
        "pending_approval" => "Outcome to review",
        "pending_task" => "Task approval",
        "overdue_check_in" => "Overdue check-in",
        "off_track" => "Off track",
        "missing_data" => "No data",
        _ => "",
    }
}

fn next_action_label(action: &str) -> &'static str {
    match action {
        "review_outcome" => "Review outcome",
        "fix_run" => "Fix run",
        "open_task" => "Open task",
        "check_in" => "Check in",
        "review" => "Open result",
        _ => "Open",
    }
}

fn primary_action(item: &Value) -> String {
    let action = field_str(item, "next_action");
    match action {
        "review_outcome" | "fix_run" | "open_task" | "check_in" | "review" => action.to_string(),
        _ => "check_in".to_string(),
    }
}

fn item_html(item: &Value, index: usize) -> String {
    let has_data = item.get("has_data").and_then(Value::as_bool) != Some(false);
    let unit = unit_suffix(item);
    let categories: String = match item.get("categories").and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(|category| {
                let label = category_label(category);
                let text = if label.is_empty() { category } else { label };
                format!(
                    "<span class=\"review-chip\" data-review-category=\"{}\">{}</span>",
                    escape_html(category),
                    escape_html(text)
                )
            })
            .collect(),
        None => String::new(),
    };
    let trend = match item.get("trend") {
        None | Some(Value::Null) => {
            "<span class=\"review-trend\" data-trend=\"none\">No trend</span>".to_string()
        }
        Some(Value::Number(number)) => {
            let raw = number.as_f64().unwrap_or(0.0);
            let direction = if raw >= 0.0 { "up" } else { "down" };
            let prefix = if raw >= 0.0 { "▲ +" } else { "▼ " };
            format!(
                "<span class=\"review-trend\" data-trend=\"{direction}\">{prefix}{}{unit}</span>",
                escape_html(&js_number(raw))
            )
        }
        Some(other) => format!(
            "<span class=\"review-trend\" data-trend=\"none\">{}</span>",
            escape_html(&other.to_string())
        ),
    };
    let evidence = match field_str(item, "last_evidence_at") {
        "" => "<span class=\"review-missing\">No data</span>".to_string(),
        value => escape_html(value),
    };
    let action = primary_action(item);
    let key = escape_html(field_str(item, "key_result_id"));
    let period = field_str(item, "period");
    let period_html = if period.is_empty() {
        String::new()
    } else {
        format!(" · {}", escape_html(period))
    };
    let run_button = if field_str(item, "run_id").is_empty() {
        String::new()
    } else {
        format!(
            "<button class=\"btn-run review-run\" type=\"button\" data-review-run=\"{}\">Open run</button>",
            escape_html(field_str(item, "run_id"))
        )
    };
    let task_id = field_str(item, "task_id");
    let task_button = if task_id.is_empty() || action == "open_task" {
        String::new()
    } else {
        format!(
            "<button class=\"btn-run review-task\" type=\"button\" data-review-task=\"{}\">Open task</button>",
            escape_html(task_id)
        )
    };
    let owner = match field_str(item, "owner_name") {
        "" => "Unassigned".to_string(),
        name => escape_html(name),
    };
    format!(
        "<article class=\"review-item\" role=\"listitem\" tabindex=\"{}\" data-review-item=\"{key}\" data-review-action=\"{action}\"><header class=\"review-item-head\"><div class=\"review-item-titles\"><h3 class=\"review-item-title\">{}</h3><p class=\"review-item-objective\">{}{period_html}</p></div><div class=\"review-chips\">{categories}</div></header><dl class=\"review-facts\"><div><dt>Baseline</dt><dd>{}{unit}</dd></div><div><dt>Current</dt><dd>{}{unit}</dd></div><div><dt>Target</dt><dd>{}{unit}</dd></div><div><dt>Trend</dt><dd>{trend}</dd></div><div><dt>Last evidence</dt><dd>{evidence}</dd></div><div><dt>Owner</dt><dd>{owner}</dd></div></dl><div class=\"review-item-actions\"><button class=\"btn-runs review-primary\" type=\"button\" data-review-open=\"{key}\" data-review-do=\"{action}\">{}</button>{run_button}{task_button}</div></article>",
        if index == 0 { "0" } else { "-1" },
        escape_html(field_str(item, "key_result_title")),
        escape_html(field_str(item, "objective_title")),
        escape_html(&number(item.get("baseline"), true)),
        escape_html(&number(item.get("current"), has_data)),
        escape_html(&number(item.get("target"), true)),
        escape_html(next_action_label(&action)),
    )
}

fn option_html(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value=\"{}\"{}>{}</option>",
        escape_html(value),
        if selected { " selected" } else { "" },
        escape_html(label)
    )
}

pub struct WeeklyReview {
    pub items: Vec<Value>,
    pub loaded: bool,
    pub loading: bool,
    pub failed: bool,
    pub filters: Filters,
    pub scroll: i64,
    pub list_html: String,
    pub list_scroll_top: i64,
    pub status_text: String,
    pub status_kind: String,
    pub status_retry: bool,
    pub period_select: FakeSelect,
    pub owner_select: FakeSelect,
    pub team_select: FakeSelect,
    pub fetch_count: usize,
}

impl WeeklyReview {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            loaded: false,
            loading: false,
            failed: false,
            filters: Filters::default(),
            scroll: 0,
            list_html: String::new(),
            list_scroll_top: 0,
            status_text: String::new(),
            status_kind: String::new(),
            status_retry: false,
            period_select: FakeSelect::default(),
            owner_select: FakeSelect::default(),
            team_select: FakeSelect::default(),
            fetch_count: 0,
        }
    }

    fn set_status(&mut self, message: &str, kind: &str, retry: bool) {
        self.status_text = message.to_string();
        self.status_kind = kind.to_string();
        self.status_retry = retry;
    }

    fn fill_filters(&mut self) {
        let mut periods: BTreeMap<String, String> = BTreeMap::new();
        let mut owners: BTreeMap<String, String> = BTreeMap::new();
        let mut teams: BTreeMap<String, String> = BTreeMap::new();
        for item in &self.items {
            let period = field_str(item, "period");
            if !period.is_empty() {
                periods.insert(period.to_string(), period.to_string());
            }
            let owner_id = field_str(item, "owner_id");
            if !owner_id.is_empty() {
                let name = field_str(item, "owner_name");
                let label = if name.is_empty() { owner_id.chars().take(8).collect() } else { name.to_string() };
                owners.insert(owner_id.to_string(), label);
            }
            let team_id = field_str(item, "team_id");
            if !team_id.is_empty() {
                let name = field_str(item, "team_name");
                let label = if name.is_empty() { team_id.chars().take(8).collect() } else { name.to_string() };
                teams.insert(team_id.to_string(), label);
            }
            let dept_id = field_str(item, "department_id");
            if !dept_id.is_empty() {
                let name = field_str(item, "department_name");
                let label = if name.is_empty() { dept_id.chars().take(8).collect() } else { name.to_string() };
                teams.insert(dept_id.to_string(), label);
            }
        }
        let mut period_html = option_html("", "All periods", self.filters.period.is_empty());
        for (id, label) in &periods {
            period_html.push_str(&option_html(id, label, self.filters.period == *id));
        }
        self.period_select.set_html(period_html);
        self.filters.period = self.period_select.value.clone();

        let mut owner_html = option_html("", "All owners", self.filters.owner.is_empty());
        for (id, label) in &owners {
            owner_html.push_str(&option_html(id, label, self.filters.owner == *id));
        }
        self.owner_select.set_html(owner_html);
        self.filters.owner = self.owner_select.value.clone();

        let mut team_html = option_html("", "All teams", self.filters.team.is_empty());
        for (id, label) in &teams {
            team_html.push_str(&option_html(id, label, self.filters.team == *id));
        }
        self.team_select.set_html(team_html);
        self.filters.team = self.team_select.value.clone();
    }

    pub fn visible_items(&self) -> Vec<&Value> {
        self.items
            .iter()
            .filter(|item| {
                if !self.filters.period.is_empty() && field_str(item, "period") != self.filters.period {
                    return false;
                }
                if !self.filters.owner.is_empty() && field_str(item, "owner_id") != self.filters.owner {
                    return false;
                }
                if !self.filters.team.is_empty() {
                    let team_id = field_str(item, "team_id");
                    let dept_id = field_str(item, "department_id");
                    if team_id != self.filters.team && dept_id != self.filters.team {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    pub fn render(&mut self) {
        if !self.loaded {
            self.list_html = "<p class=\"empty-message\">Loading the weekly review…</p>".to_string();
            return;
        }
        let visible: Vec<Value> = self.visible_items().into_iter().cloned().collect();
        if visible.is_empty() {
            let message = if !self.items.is_empty() {
                "No item matches these filters."
            } else {
                "Nothing needs review this week."
            };
            self.list_html = format!("<p class=\"empty-message\">{message}</p>");
            return;
        }
        let mut html = String::new();
        for (index, item) in visible.iter().enumerate() {
            html.push_str(&item_html(item, index));
        }
        self.list_html = html;
        if self.scroll != 0 {
            self.list_scroll_top = self.scroll;
        }
    }

    pub fn load(&mut self, response: Result<Value, u16>, announce: bool) {
        self.fetch_count += 1;
        self.set_status("Loading the weekly review…", "loading", false);
        match response {
            Ok(payload) => {
                let items = match payload.get("items").and_then(Value::as_array) {
                    Some(entries) => entries.clone(),
                    None => {
                        self.fail_load();
                        return;
                    }
                };
                self.items = items;
                self.loaded = true;
                self.failed = false;
                self.fill_filters();
                self.render();
                self.set_status("", "", false);
                if announce {
                    self.set_status("Weekly review updated.", "success", false);
                }
            }
            Err(_) => self.fail_load(),
        }
        self.loading = false;
    }

    fn fail_load(&mut self) {
        self.failed = true;
        if !self.loaded {
            self.list_html =
                "<p class=\"empty-message\">The review could not be loaded.</p>".to_string();
        }
        self.set_status("The review could not be loaded.", "error", true);
    }
}

