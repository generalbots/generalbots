#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objective {
    pub id: String,
    pub title: String,
}

impl Objective {
    pub fn new(id: &str, title: &str) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Filters {
    pub status: String,
    pub owner: String,
    pub period: String,
    pub level: String,
}

#[derive(Clone, Debug)]
pub struct GoalRequest {
    pub url: String,
    pub seq: usize,
}

pub struct GoalsModel {
    pub objectives: Vec<Objective>,
    pub selected: Option<Objective>,
    pub search: String,
    pub filters: Filters,
    pub details_html: String,
    pub details_collapsed: bool,
    pub sidebar_html: String,
    pub grid_html: String,
    pub table_html: String,
    pub events_loaded: usize,
    pub closed_panels: usize,
    pub requests: Vec<GoalRequest>,
    sequence: usize,
}

impl GoalsModel {
    pub fn new() -> Self {
        Self {
            objectives: Vec::new(),
            selected: None,
            search: String::new(),
            filters: Filters {
                status: "all".to_string(),
                owner: "all".to_string(),
                period: String::new(),
                level: "all".to_string(),
            },
            details_html: String::new(),
            details_collapsed: false,
            sidebar_html: String::new(),
            grid_html: String::new(),
            table_html: String::new(),
            events_loaded: 0,
            closed_panels: 0,
            requests: Vec::new(),
            sequence: 0,
        }
    }

    fn normalized_level(&self) -> Option<String> {
        let value = self.filters.level.trim().to_lowercase();
        if value.is_empty() || value == "all" {
            None
        } else {
            Some(value)
        }
    }

    pub fn objectives_query(&self) -> String {
        let mut params: Vec<String> = Vec::new();
        if let Some(level) = self.normalized_level() {
            params.push(format!("level={level}"));
        }
        let period = self.filters.period.trim();
        if !period.is_empty() && period != "all" {
            params.push(format!("period={period}"));
        }
        let status = self.filters.status.trim();
        if !status.is_empty() && status != "all" {
            params.push(format!("status={status}"));
        }
        let owner = self.filters.owner.trim();
        if !owner.is_empty() && owner != "all" {
            params.push(format!("owner_id={owner}"));
        }
        if params.is_empty() {
            "/api/goals/objectives".to_string()
        } else {
            format!("/api/goals/objectives?{}", params.join("&"))
        }
    }

    pub fn load_objectives(&mut self) -> usize {
        self.sequence += 1;
        self.requests.push(GoalRequest {
            url: self.objectives_query(),
            seq: self.sequence,
        });
        self.requests.len() - 1
    }

    pub fn set_period(&mut self, value: &str) -> usize {
        self.filters.period = if value == "all" {
            String::new()
        } else {
            value.to_string()
        };
        self.load_objectives()
    }

    pub fn set_level(&mut self, value: &str) -> usize {
        self.filters.level = value.to_string();
        self.load_objectives()
    }

    pub fn retry_click(&mut self) -> usize {
        self.load_objectives()
    }

    pub fn resolve_request(&mut self, index: usize, outcome: Result<Vec<Objective>, ()>) {
        let request = match self.requests.get(index) {
            Some(value) => value.clone(),
            None => return,
        };
        if request.seq != self.sequence {
            return;
        }
        match outcome {
            Ok(rows) => self.commit_objectives(rows),
            Err(()) => self.render_load_failed(),
        }
    }

    fn reset_selection(&mut self) {
        self.selected = None;
        self.details_html =
            "<p class=\"empty-message\">Select an objective first.</p>".to_string();
        self.details_collapsed = true;
        self.closed_panels += 1;
    }

    fn commit_objectives(&mut self, rows: Vec<Objective>) {
        self.objectives = rows;
        if let Some(selected) = self.selected.clone() {
            let kept = self
                .objectives
                .iter()
                .find(|objective| objective.id == selected.id)
                .cloned();
            match kept {
                Some(objective) => self.selected = Some(objective),
                None => self.reset_selection(),
            }
        }
        self.events_loaded += 1;
        self.render_all();
    }

    fn render_load_failed(&mut self) {
        self.objectives.clear();
        if self.selected.is_some() {
            self.reset_selection();
        }
        let markup = "<p class=\"empty-message\">Objectives could not be loaded. \
            <button class=\"btn-secondary btn-sm\" type=\"button\" data-goals-load-retry>Retry</button></p>";
        self.sidebar_html = markup.to_string();
        self.grid_html = markup.to_string();
        self.table_html = markup.to_string();
    }

    fn visible_objectives(&self) -> Vec<Objective> {
        let query = self.search.trim().to_lowercase();
        if query.is_empty() {
            return self.objectives.clone();
        }
        self.objectives
            .iter()
            .filter(|objective| objective.title.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    fn card_html(&self, objective: &Objective) -> String {
        let selected = match &self.selected {
            Some(current) => current.id == objective.id,
            None => false,
        };
        let class_name = if selected {
            "objective-card selected"
        } else {
            "objective-card"
        };
        format!(
            "<div class=\"{class_name}\" data-id=\"{}\"><h3>{}</h3></div>",
            objective.id, objective.title
        )
    }

    pub fn render_objectives(&mut self) {
        let visible = self.visible_objectives();
        if visible.is_empty() {
            self.sidebar_html = if !self.search.trim().is_empty() {
                "<p class=\"empty-message\">No objective matches that search.</p>".to_string()
            } else {
                "<p class=\"empty-message\">No objectives yet</p>".to_string()
            };
            return;
        }
        let html = visible
            .iter()
            .map(|objective| self.card_html(objective))
            .collect::<Vec<String>>()
            .join("");
        self.sidebar_html = html;
    }

    fn render_dashboard_cards(&mut self) {
        let visible = self.visible_objectives();
        if visible.is_empty() {
            self.grid_html =
                "<p class=\"empty-message\">No objectives yet</p>".to_string();
            return;
        }
        let html = visible
            .iter()
            .map(|objective| self.card_html(objective))
            .collect::<Vec<String>>()
            .join("");
        self.grid_html = html;
    }

    fn render_list_table(&mut self) {
        let visible = self.visible_objectives();
        if visible.is_empty() {
            self.table_html =
                "<p class=\"empty-message\">No objectives yet</p>".to_string();
            return;
        }
        self.table_html = visible
            .iter()
            .map(|objective| format!("<tr><td>{}</td></tr>", objective.title))
            .collect::<Vec<String>>()
            .join("");
    }

    fn render_all(&mut self) {
        self.render_objectives();
        self.render_dashboard_cards();
        self.render_list_table();
    }

    pub fn retry_buttons(&self) -> usize {
        [&self.sidebar_html, &self.grid_html, &self.table_html]
            .iter()
            .filter(|surface| surface.contains("data-goals-load-retry"))
            .count()
    }

    pub fn selected_cards(&self) -> usize {
        self.sidebar_html.matches("objective-card selected").count()
            + self.grid_html.matches("objective-card selected").count()
    }
}
