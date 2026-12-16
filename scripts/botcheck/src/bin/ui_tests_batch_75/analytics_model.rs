pub const DEFAULT_RANGE: &str = "24h";

pub fn valid_range(range: &str) -> bool {
    matches!(range, "1h" | "6h" | "24h" | "7d" | "30d" | "90d")
}

pub fn range_label(range: &str) -> &'static str {
    match range {
        "1h" => "Last Hour",
        "6h" => "Last 6 Hours",
        "24h" => "Last 24 Hours",
        "7d" => "Last 7 Days",
        "30d" => "Last 30 Days",
        "90d" => "Last 90 days",
        _ => "Last 24 Hours",
    }
}

#[derive(Clone)]
pub struct PanelState {
    pub chart_type: String,
    pub xhr: Option<usize>,
    pub displayed: Option<String>,
    pub failed: bool,
    pub text: String,
    pub status_text: String,
    pub retry_hidden: bool,
    pub aria_busy: bool,
}

#[derive(Clone)]
pub struct Dashboard {
    pub id: String,
    pub select_value: String,
    pub panels: Vec<PanelState>,
    pub mounted: bool,
}

#[derive(Clone)]
pub struct PendingRequest {
    pub dash: usize,
    pub panel: usize,
    pub xhr: usize,
    pub range: String,
    pub chart_type: String,
}

#[derive(Clone, Default)]
pub struct HistoryEntry {
    pub ranges: Vec<(usize, String)>,
}

pub struct AnalyticsModel {
    pub dashboards: Vec<Dashboard>,
    pub requests: Vec<PendingRequest>,
    pub history: Vec<HistoryEntry>,
    next_xhr: usize,
}

impl AnalyticsModel {
    pub fn new() -> Self {
        let make_panel = |chart_type: &str| PanelState {
            chart_type: chart_type.to_string(),
            xhr: None,
            displayed: None,
            failed: false,
            text: String::new(),
            status_text: String::new(),
            retry_hidden: true,
            aria_busy: false,
        };
        let make_dashboard = |id: &str| Dashboard {
            id: id.to_string(),
            select_value: DEFAULT_RANGE.to_string(),
            panels: vec![make_panel("line"), make_panel("area")],
            mounted: false,
        };
        Self {
            dashboards: vec![make_dashboard("analytics"), make_dashboard("analytics-2")],
            requests: Vec::new(),
            history: Vec::new(),
            next_xhr: 1,
        }
    }

    pub fn load_scripts(&mut self) {
        self.mount();
    }

    pub fn mount(&mut self) {
        for dash in 0..self.dashboards.len() {
            if self.dashboards[dash].mounted {
                continue;
            }
            self.dashboards[dash].mounted = true;
            self.refresh_dashboard(dash);
        }
    }

    fn range_of(&self, dash: usize) -> String {
        let value = self.dashboards[dash].select_value.as_str();
        if valid_range(value) {
            value.to_string()
        } else {
            DEFAULT_RANGE.to_string()
        }
    }

    fn trigger(&mut self, dash: usize, panel: usize) {
        let xhr = self.next_xhr;
        self.next_xhr += 1;
        let range = self.range_of(dash);
        let chart_type = self.dashboards[dash].panels[panel].chart_type.clone();
        self.requests.push(PendingRequest {
            dash,
            panel,
            xhr,
            range,
            chart_type,
        });
        let state = &mut self.dashboards[dash].panels[panel];
        state.xhr = Some(xhr);
        state.aria_busy = true;
    }

    fn refresh_dashboard(&mut self, dash: usize) {
        let count = self.dashboards[dash].panels.len();
        for panel in 0..count {
            self.trigger(dash, panel);
        }
    }

    pub fn refresh_click(&mut self, dash: usize) {
        self.refresh_dashboard(dash);
    }

    pub fn retry_click(&mut self, dash: usize, panel: usize) {
        self.trigger(dash, panel);
    }

    pub fn request_now(&mut self, dash: usize, panel: usize) -> PendingRequest {
        self.trigger(dash, panel);
        match self.requests.last() {
            Some(request) => request.clone(),
            None => PendingRequest {
                dash,
                panel,
                xhr: 0,
                range: DEFAULT_RANGE.to_string(),
                chart_type: String::new(),
            },
        }
    }

    fn response_matches(&self, request: &PendingRequest) -> bool {
        let panel = &self.dashboards[request.dash].panels[request.panel];
        panel.xhr == Some(request.xhr)
            && self.range_of(request.dash) == request.range
            && panel.chart_type == request.chart_type
    }

    fn paint(&mut self, dash: usize, panel: usize) {
        let state = &mut self.dashboards[dash].panels[panel];
        let period = match &state.displayed {
            Some(range) => Some(range_label(range)),
            None => None,
        };
        let message = if state.failed {
            match period {
                Some(label) => format!("Refresh failed. Showing {label} data."),
                None => "The chart could not be loaded.".to_string(),
            }
        } else {
            match period {
                Some(label) => format!("Showing {label} data."),
                None => String::new(),
            }
        };
        state.status_text = message;
        state.retry_hidden = !state.failed;
    }

    pub fn finish(&mut self, request_index: usize, fixture: &str, failed: bool) {
        let request = match self.requests.get(request_index) {
            Some(value) => value.clone(),
            None => return,
        };
        let matched = self.response_matches(&request);
        if !failed && matched {
            let dash = request.dash;
            let panel = request.panel;
            self.dashboards[dash].panels[panel].text = fixture.to_string();
            self.dashboards[dash].panels[panel].displayed = Some(request.range.clone());
            self.dashboards[dash].panels[panel].failed = false;
            self.paint(dash, panel);
        }
        if matched {
            let dash = request.dash;
            let panel = request.panel;
            self.dashboards[dash].panels[panel].aria_busy = false;
            if failed {
                self.dashboards[dash].panels[panel].failed = true;
                self.paint(dash, panel);
            }
        }
    }

    pub fn change_select(&mut self, dash: usize, value: &str) {
        let normalized = if valid_range(value) {
            value.to_string()
        } else {
            DEFAULT_RANGE.to_string()
        };
        self.dashboards[dash].select_value = normalized.clone();
        self.refresh_dashboard(dash);
        let mut entry = match self.history.last() {
            Some(previous) => previous.clone(),
            None => HistoryEntry::default(),
        };
        match entry.ranges.iter_mut().find(|(index, _)| *index == dash) {
            Some(slot) => slot.1 = normalized,
            None => entry.ranges.push((dash, normalized)),
        }
        self.history.push(entry);
    }

    pub fn emit_change(&mut self, dash: usize, value: &str) {
        self.change_select(dash, value);
    }

    pub fn popstate(&mut self, history_index: usize) {
        let entry = match self.history.get(history_index) {
            Some(value) => value.clone(),
            None => return,
        };
        for dash in 0..self.dashboards.len() {
            let filter = match entry.ranges.iter().find(|(index, _)| *index == dash) {
                Some((_, range)) => range.clone(),
                None => DEFAULT_RANGE.to_string(),
            };
            if self.dashboards[dash].select_value != filter {
                self.dashboards[dash].select_value = filter;
                self.refresh_dashboard(dash);
            }
        }
    }

    pub fn panel_text(&self, dash: usize, panel: usize) -> &str {
        &self.dashboards[dash].panels[panel].text
    }

    pub fn status_text(&self, dash: usize, panel: usize) -> &str {
        &self.dashboards[dash].panels[panel].status_text
    }

    pub fn retry_hidden(&self, dash: usize, panel: usize) -> bool {
        self.dashboards[dash].panels[panel].retry_hidden
    }

    pub fn select_value(&self, dash: usize) -> &str {
        &self.dashboards[dash].select_value
    }
}
