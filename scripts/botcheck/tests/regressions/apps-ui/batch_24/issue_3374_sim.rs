use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub(super) struct Item {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) objective: String,
    pub(super) period: String,
    pub(super) owner_id: String,
    pub(super) owner_name: String,
    pub(super) team_id: Option<String>,
    pub(super) team_name: Option<String>,
    pub(super) department_id: Option<String>,
    pub(super) department_name: Option<String>,
    pub(super) unit: String,
    pub(super) categories: Vec<String>,
    pub(super) next_action: String,
    pub(super) run_id: Option<String>,
    pub(super) task_id: Option<String>,
    pub(super) has_data: bool,
}

fn item(id: &str, title: &str, objective: &str) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        objective: objective.into(),
        period: "q4-2026".into(),
        owner_id: "owner-1".into(),
        owner_name: "Ada".into(),
        team_id: Some("team-1".into()),
        team_name: Some("Growth".into()),
        department_id: None,
        department_name: None,
        unit: "x".into(),
        categories: vec!["overdue_check_in".into()],
        next_action: "check_in".into(),
        run_id: None,
        task_id: None,
        has_data: true,
    }
}

fn items() -> Vec<Item> {
    vec![
        Item {
            categories: vec!["overdue_check_in".into(), "pending_approval".into()],
            next_action: "review_outcome".into(),
            run_id: Some("run-101".into()),
            ..item("kr-101", "Pipeline coverage", "Win enterprise")
        },
        Item {
            owner_id: "owner-2".into(),
            owner_name: "Grace".into(),
            team_id: None,
            team_name: None,
            department_id: Some("dept-9".into()),
            department_name: Some("Support".into()),
            unit: "cases".into(),
            categories: vec!["pending_task".into()],
            task_id: Some("task-102".into()),
            ..item("kr-102", "Escalations", "Keep customers")
        },
        Item {
            period: "q1-2027".into(),
            unit: "min".into(),
            categories: vec!["off_track".into(), "failed_automation".into()],
            next_action: "fix_run".into(),
            run_id: Some("run-103".into()),
            has_data: false,
            ..item("kr-103", "Build time", "Ship faster")
        },
        Item {
            categories: vec!["pending_task".into()],
            next_action: "open_task".into(),
            task_id: Some("task-104".into()),
            ..item("kr-104", "Handoff", "Win enterprise")
        },
        Item {
            owner_id: "owner-2".into(),
            owner_name: "Grace".into(),
            team_id: None,
            team_name: None,
            department_id: Some("dept-9".into()),
            department_name: Some("Support".into()),
            categories: vec!["off_track".into()],
            next_action: "review".into(),
            ..item("kr-105", "Retention", "Keep customers")
        },
    ]
}

fn primary_action(entry: &Item) -> &str {
    match entry.next_action.as_str() {
        "review_outcome" | "fix_run" | "open_task" | "check_in" | "review" => {
            entry.next_action.as_str()
        }
        _ => "check_in",
    }
}

fn action_label(action: &str) -> &'static str {
    match action {
        "review_outcome" => "Review outcome",
        "fix_run" => "Fix run",
        "open_task" => "Open task",
        "check_in" => "Check in",
        "review" => "Open result",
        _ => "Open",
    }
}

fn option_html(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value=\"{value}\"{}>{label}</option>",
        if selected { " selected" } else { "" }
    )
}

fn item_html(entry: &Item, index: usize) -> String {
    let action = primary_action(entry);
    let key = &entry.id;
    let run = match &entry.run_id {
        Some(run) => format!(
            "<button class=\"btn-run review-run\" type=\"button\" data-review-run=\"{run}\">Open run</button>"
        ),
        None => String::new(),
    };
    let task = match &entry.task_id {
        Some(task) if action != "open_task" => format!(
            "<button class=\"btn-run review-task\" type=\"button\" data-review-task=\"{task}\">Open task</button>"
        ),
        _ => String::new(),
    };
    format!(
        "<article class=\"review-item\" role=\"listitem\" tabindex=\"{}\" data-review-item=\"{key}\" data-review-action=\"{action}\">\
<h3 class=\"review-item-title\">{}</h3><p class=\"review-item-objective\">{} · {}</p>\
<button class=\"btn-runs review-primary\" type=\"button\" data-review-open=\"{key}\" data-review-do=\"{action}\">{}</button>{run}{task}</article>",
        if index == 0 { "0" } else { "-1" },
        entry.title,
        entry.objective,
        entry.period,
        action_label(action)
    )
}

#[derive(Clone)]
pub(super) struct Row {
    pub(super) id: String,
    pub(super) tab_index: i32,
    pub(super) focused: bool,
}

pub(super) struct ReviewSim {
    pub(super) items: Vec<Item>,
    pub(super) loaded: bool,
    pub(super) failed: bool,
    pub(super) filters: [String; 3],
    pub(super) scroll: i32,
    pub(super) scroll_top: i32,
    pub(super) list_html: String,
    pub(super) status_text: String,
    pub(super) status_retry: bool,
    pub(super) retry_text: String,
    pub(super) period_html: String,
    pub(super) team_html: String,
    pub(super) period_bound: bool,
    pub(super) rows: Vec<Row>,
    pub(super) fetches: usize,
    pub(super) fetch_fail: bool,
    pub(super) current_view: String,
    pub(super) has_outcome: bool,
    pub(super) has_runs: bool,
    pub(super) has_checkin: bool,
    pub(super) has_link: bool,
    pub(super) outcome: Option<String>,
    pub(super) run: Option<(String, String)>,
    pub(super) check_in: Option<String>,
    pub(super) link: Option<(String, String)>,
}

impl ReviewSim {
    pub(super) fn new(fail: bool) -> Self {
        Self {
            items: Vec::new(),
            loaded: false,
            failed: false,
            filters: [String::new(), String::new(), String::new()],
            scroll: 0,
            scroll_top: 0,
            list_html: String::new(),
            status_text: String::new(),
            status_retry: false,
            retry_text: String::new(),
            period_html: String::new(),
            team_html: String::new(),
            period_bound: true,
            rows: Vec::new(),
            fetches: 0,
            fetch_fail: fail,
            current_view: "review".into(),
            has_outcome: false,
            has_runs: false,
            has_checkin: false,
            has_link: false,
            outcome: None,
            run: None,
            check_in: None,
            link: None,
        }
    }

    fn visible(&self) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|entry| {
                if !self.filters[0].is_empty() && entry.period != self.filters[0] {
                    return false;
                }
                if !self.filters[1].is_empty() && entry.owner_id != self.filters[1] {
                    return false;
                }
                if !self.filters[2].is_empty() {
                    let team_match = entry.team_id.as_deref() == Some(self.filters[2].as_str());
                    let dept_match =
                        entry.department_id.as_deref() == Some(self.filters[2].as_str());
                    if !team_match && !dept_match {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    fn fill_filters(&mut self) {
        let mut periods = BTreeSet::new();
        let mut owners = BTreeMap::new();
        let mut teams = BTreeMap::new();
        for entry in &self.items {
            if !entry.period.is_empty() {
                periods.insert(entry.period.clone());
            }
            if !entry.owner_id.is_empty() {
                owners.insert(entry.owner_id.clone(), entry.owner_name.clone());
            }
            if let Some(team_id) = &entry.team_id {
                if let Some(name) = &entry.team_name {
                    teams.insert(team_id.clone(), name.clone());
                }
            }
            if let Some(dept_id) = &entry.department_id {
                if let Some(name) = &entry.department_name {
                    teams.insert(dept_id.clone(), name.clone());
                }
            }
        }
        self.period_html = option_html("", "All periods", self.filters[0].is_empty())
            + &periods
                .iter()
                .map(|p| option_html(p, p, self.filters[0] == *p))
                .collect::<String>();
        self.team_html = option_html("", "All teams", self.filters[2].is_empty())
            + &teams
                .iter()
                .map(|(id, name)| option_html(id, name, self.filters[2] == *id))
                .collect::<String>();
        if !periods.contains(&self.filters[0]) && !self.filters[0].is_empty() {
            self.filters[0].clear();
        }
        if !owners.contains_key(&self.filters[1]) && !self.filters[1].is_empty() {
            self.filters[1].clear();
        }
        if !teams.contains_key(&self.filters[2]) && !self.filters[2].is_empty() {
            self.filters[2].clear();
        }
    }

    pub(super) fn render(&mut self) {
        if !self.loaded {
            self.list_html =
                "<p class=\"empty-message\">Loading the weekly review…</p>".into();
            self.rows.clear();
            return;
        }
        let visible = self.visible().into_iter().cloned().collect::<Vec<_>>();
        if visible.is_empty() {
            if self.items.is_empty() {
                self.list_html =
                    "<p class=\"empty-message\">Nothing needs review this week.</p>".into();
            } else {
                self.list_html =
                    "<p class=\"empty-message\">No item matches these filters.</p>".into();
            }
            self.rows.clear();
            return;
        }
        self.list_html = visible
            .iter()
            .enumerate()
            .map(|(index, entry)| item_html(entry, index))
            .collect::<String>();
        self.rows = visible
            .iter()
            .enumerate()
            .map(|(index, entry)| Row {
                id: entry.id.clone(),
                tab_index: if index == 0 { 0 } else { -1 },
                focused: false,
            })
            .collect();
        if self.scroll != 0 {
            self.scroll_top = self.scroll;
        }
    }

    pub(super) fn load(&mut self, announce: bool) {
        self.fetches += 1;
        if self.fetch_fail {
            self.failed = true;
            if !self.loaded {
                self.list_html = "<p class=\"empty-message\">The review could not be loaded.</p>"
                    .into();
            }
            self.status_text = "The review could not be loaded.".into();
            self.status_retry = true;
            self.retry_text = "Retry".into();
            return;
        }
        self.items = items();
        self.loaded = true;
        self.failed = false;
        self.fill_filters();
        self.render();
        self.status_text = if announce {
            "Weekly review updated.".into()
        } else {
            String::new()
        };
        self.status_retry = false;
    }

    pub(super) fn set_filter(&mut self, index: usize, value: &str) {
        self.filters[index] = value.into();
        self.render();
    }

    fn save_scroll(&mut self) {
        self.scroll = self.scroll_top;
    }

    pub(super) fn open_item(&mut self, id: &str) {
        let entry = self.items.iter().find(|entry| entry.id == id).cloned();
        let Some(entry) = entry else { return };
        self.save_scroll();
        match primary_action(&entry) {
            "review_outcome" if self.has_outcome => {
                self.outcome = Some(entry.id.clone());
            }
            "fix_run" if self.has_runs => {
                self.run = Some((entry.id.clone(), entry.title.clone()));
            }
            "open_task" if self.has_link => {
                self.link = Some((
                    "tasks".into(),
                    entry.task_id.clone().unwrap_or_default(),
                ));
            }
            _ => {
                if self.has_checkin {
                    self.check_in = Some(entry.id.clone());
                }
            }
        }
    }

    pub(super) fn click_run(&mut self, run_id: &str) {
        if let Some(entry) = self
            .items
            .iter()
            .find(|entry| entry.run_id.as_deref() == Some(run_id))
            .cloned()
        {
            if self.has_runs {
                self.run = Some((entry.id.clone(), entry.title.clone()));
            }
        }
    }

    pub(super) fn click_task(&mut self, task_id: &str) {
        if self.has_link {
            self.link = Some(("tasks".into(), task_id.into()));
        }
    }

    pub(super) fn keydown(&mut self, row_index: usize, key: &str, interactive: bool) -> bool {
        let Some(row) = self.rows.get(row_index).cloned() else {
            return false;
        };
        if interactive && (key == "Enter" || key == " ") {
            return false;
        }
        if key == "ArrowDown" || key == "ArrowUp" {
            let next = if key == "ArrowDown" {
                (row_index + 1).min(self.rows.len() - 1)
            } else {
                row_index.saturating_sub(1)
            };
            for r in &mut self.rows {
                r.tab_index = -1;
                r.focused = false;
            }
            self.rows[next].tab_index = 0;
            self.rows[next].focused = true;
            return true;
        }
        if key == "Enter" || key == " " {
            self.open_item(&row.id);
            return true;
        }
        false
    }

    pub(super) fn on_saved(&mut self) {
        if self.current_view != "review" {
            return;
        }
        self.save_scroll();
        self.load(true);
    }
}

pub(super) fn stub_actions(sim: &mut ReviewSim) {
    sim.has_outcome = true;
    sim.has_runs = true;
    sim.has_checkin = true;
    sim.has_link = true;
}
