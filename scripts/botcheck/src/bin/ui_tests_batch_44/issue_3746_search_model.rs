use super::support::{encode_component, query_string};
use std::collections::BTreeMap;

pub(super) const THREE_CHIP_CURSOR: &str =
    "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";
const STORE_KEY: &str = "gb-mail-search-state";

#[derive(Clone, Debug, Default)]
pub(super) struct SearchState {
    text: String,
    from: String,
    folder: String,
    unread: bool,
    attachment: bool,
    date_from: String,
    date_to: String,
    account: String,
}

impl SearchState {
    fn normalized(mut self) -> Self {
        self.text = self.text.trim().to_string();
        self.from = self.from.trim().to_string();
        if self.folder.is_empty() {
            self.folder = "inbox".to_string();
        }
        self
    }

    fn has_criteria(&self) -> bool {
        !self.text.is_empty()
            || !self.from.is_empty()
            || self.unread
            || self.attachment
            || !self.date_from.is_empty()
            || !self.date_to.is_empty()
            || (!self.folder.is_empty()
                && self.folder != "inbox"
                && self.folder != "unified"
                && self.folder != "all")
    }

    fn params(&self) -> BTreeMap<String, String> {
        let mut params = BTreeMap::new();
        if !self.text.is_empty() {
            params.insert("q".to_string(), self.text.clone());
        }
        if !self.from.is_empty() {
            params.insert("from".to_string(), self.from.clone());
        }
        if !self.folder.is_empty() {
            params.insert("folder".to_string(), self.folder.clone());
        }
        if !self.account.is_empty() {
            params.insert("account".to_string(), self.account.clone());
        }
        if self.unread {
            params.insert("unread_only".to_string(), "true".to_string());
        }
        if self.attachment {
            params.insert("has_attachment".to_string(), "true".to_string());
        }
        if !self.date_from.is_empty() {
            params.insert("date_from".to_string(), self.date_from.clone());
        }
        if !self.date_to.is_empty() {
            params.insert("date_to".to_string(), self.date_to.clone());
        }
        params.insert("limit".to_string(), "50".to_string());
        params
    }
}

#[derive(Clone, Debug)]
pub(super) struct Call {
    pub(super) method: String,
    pub(super) url: String,
    pub(super) target: Option<String>,
    pub(super) swap: Option<String>,
}

pub(super) struct SearchUi {
    state: SearchState,
    current_folder: String,
    pub(super) input_text: String,
    pub(super) input_from: String,
    pub(super) input_unread: bool,
    pub(super) input_attachment: bool,
    pub(super) input_date: String,
    input_account: String,
    pub(super) chips: Vec<String>,
    pub(super) chips_hidden: bool,
    pub(super) category_chips: Vec<String>,
    pub(super) category_hidden: bool,
    category_filter: Vec<String>,
    filters_hidden: bool,
    aria_expanded: bool,
    pub(super) memory: BTreeMap<String, SearchState>,
    pub(super) calls: Vec<Call>,
    pub(super) results_rows: usize,
    pub(super) sentinel_present: bool,
}

impl SearchUi {
    pub(super) fn boot() -> Self {
        Self {
            state: SearchState::default().normalized(),
            current_folder: "inbox".to_string(),
            input_text: String::new(),
            input_from: String::new(),
            input_unread: false,
            input_attachment: false,
            input_date: String::new(),
            input_account: String::new(),
            chips: Vec::new(),
            chips_hidden: true,
            category_chips: Vec::new(),
            category_hidden: true,
            category_filter: Vec::new(),
            filters_hidden: true,
            aria_expanded: false,
            memory: BTreeMap::new(),
            calls: Vec::new(),
            results_rows: 0,
            sentinel_present: false,
        }
    }

    pub(super) fn fill(&mut self) {
        self.input_text = "invoice".to_string();
        self.input_from = "ana@example.invalid".to_string();
        self.input_unread = true;
        self.input_attachment = true;
        self.input_date = "2024-01-15".to_string();
        self.input_account = "11111111-1111-1111-1111-111111111111".to_string();
    }

    fn read_state(&self, query: &str) -> SearchState {
        SearchState {
            text: query.to_string(),
            from: self.input_from.clone(),
            folder: self.current_folder.clone(),
            unread: self.input_unread,
            attachment: self.input_attachment,
            date_from: self.input_date.clone(),
            date_to: String::new(),
            account: self.input_account.clone(),
        }
        .normalized()
    }

    fn apply_controls(&mut self, state: &SearchState) {
        self.input_text = state.text.clone();
        self.input_from = state.from.clone();
        self.input_unread = state.unread;
        self.input_attachment = state.attachment;
        self.input_date = state.date_from.clone();
        if !state.account.is_empty() {
            self.input_account = state.account.clone();
        }
    }

    fn render_chips(&mut self) {
        if !self.state.has_criteria() {
            self.chips.clear();
            self.chips_hidden = true;
            return;
        }
        self.chips_hidden = false;
        let mut labels = Vec::new();
        if !self.state.text.is_empty() {
            labels.push(format!("{} \u{00d7}", self.state.text));
        }
        if !self.state.from.is_empty() {
            labels.push(format!("From: {} \u{00d7}", self.state.from));
        }
        if !self.state.folder.is_empty() {
            labels.push(format!("Folder: {} \u{00d7}", self.state.folder));
        }
        if self.state.unread {
            labels.push("Unread \u{00d7}".to_string());
        }
        if self.state.attachment {
            labels.push("Has attachment \u{00d7}".to_string());
        }
        if !self.state.date_from.is_empty() {
            labels.push(format!("Since {} \u{00d7}", self.state.date_from));
        }
        if !self.state.date_to.is_empty() {
            labels.push(format!("Since \u{2264} {} \u{00d7}", self.state.date_to));
        }
        labels.push("Clear filter".to_string());
        self.chips = labels;
    }

    pub(super) fn chip_text(&self) -> String {
        self.chips.join(" | ")
    }

    fn perform_search(&mut self, cursor: Option<&str>) {
        let mut params = self.state.params();
        if let Some(value) = cursor {
            if !value.is_empty() {
                params.insert("cursor".to_string(), value.to_string());
            }
        }
        let url = format!("/api/ui/email/search-all?{}", query_string(&params));
        self.calls.push(Call {
            method: "GET".to_string(),
            url,
            target: Some("#mail-list".to_string()),
            swap: Some("innerHTML".to_string()),
        });
    }

    fn load_unified_inbox(&mut self) {
        self.calls.push(Call {
            method: "GET".to_string(),
            url: "/api/ui/email/unified-list".to_string(),
            target: Some("#mail-list".to_string()),
            swap: Some("innerHTML".to_string()),
        });
    }

    fn commit(&mut self, next: SearchState) {
        self.state = next.normalized();
        let current = self.state.clone();
        self.apply_controls(&current);
        if self.state.has_criteria() {
            self.memory.insert(STORE_KEY.to_string(), self.state.clone());
        }
        self.render_chips();
        if !self.state.has_criteria() {
            self.memory.remove(STORE_KEY);
            self.load_unified_inbox();
            return;
        }
        self.perform_search(None);
    }

    pub(super) fn search(&mut self, query: &str) {
        let next = self.read_state(query);
        self.state = next;
        if !self.state.has_criteria() {
            self.memory.remove(STORE_KEY);
            self.render_chips();
            self.load_unified_inbox();
            return;
        }
        self.memory.insert(STORE_KEY.to_string(), self.state.clone());
        self.render_chips();
        self.perform_search(None);
    }

    pub(super) fn toggle_filters(&mut self) {
        let should_show = self.filters_hidden;
        self.filters_hidden = !should_show;
        self.aria_expanded = should_show;
    }

    pub(super) fn panel_state(&self) -> (bool, bool) {
        (self.filters_hidden, self.aria_expanded)
    }

    pub(super) fn clear_calls(&mut self) {
        self.calls.clear();
    }

    pub(super) fn reload_controls(&mut self) {
        self.input_text.clear();
        self.input_from.clear();
        self.input_unread = false;
        self.input_attachment = false;
        self.input_date.clear();
        self.input_account.clear();
        self.chips.clear();
        self.chips_hidden = true;
        self.calls.clear();
        self.state = SearchState::default().normalized();
    }

    pub(super) fn restore(&mut self) -> bool {
        let stored = self.memory.get(STORE_KEY).cloned();
        match stored {
            Some(state) if state.has_criteria() => {
                self.state = state;
                let current = self.state.clone();
                self.apply_controls(&current);
                self.render_chips();
                self.perform_search(None);
                true
            }
            _ => {
                self.memory.remove(STORE_KEY);
                false
            }
        }
    }

    pub(super) fn append_page_one(&mut self, count: usize) {
        self.results_rows = count;
        self.sentinel_present = true;
    }

    pub(super) fn load_more(&mut self, cursor: &str) -> bool {
        if cursor.is_empty() {
            return false;
        }
        let state = if self.state.has_criteria() {
            self.state.clone()
        } else {
            self.read_state("")
        };
        if !state.has_criteria() {
            return false;
        }
        self.state = state;
        let mut params = self.state.params();
        params.insert("cursor".to_string(), cursor.to_string());
        let url = format!("/api/ui/email/search-all?{}", query_string(&params));
        self.calls.push(Call {
            method: "GET".to_string(),
            url,
            target: Some("#mail-list .search-results".to_string()),
            swap: Some("beforeend".to_string()),
        });
        self.sentinel_present = false;
        self.results_rows += 1;
        true
    }

    pub(super) fn remove_chip(&mut self, prefix: &str) {
        let mut next = self.state.clone();
        if prefix == "Has attachment" {
            next.attachment = false;
        } else if prefix == "Folder:" {
            next.folder = "inbox".to_string();
        } else if prefix == "From:" {
            next.from.clear();
        } else if prefix == "Unread" {
            next.unread = false;
        } else if prefix == "Since" {
            next.date_from.clear();
        } else {
            next.text.clear();
        }
        self.commit(next);
    }

    pub(super) fn set_categories(&mut self, names: &[&str]) {
        self.category_filter = names.iter().map(|name| name.to_string()).collect();
        if self.category_filter.is_empty() {
            self.category_chips.clear();
            self.category_hidden = true;
        } else {
            self.category_hidden = false;
            self.category_chips = vec![
                format!("Category filter: {}", self.category_filter.join(", ")),
                "Clear filter".to_string(),
            ];
        }
        let mut url = format!(
            "/api/ui/email/list?folder={}",
            encode_component(&self.current_folder)
        );
        if !self.category_filter.is_empty() {
            url.push_str(&format!(
                "&label={}",
                encode_component(&self.category_filter.join(","))
            ));
        }
        self.calls.push(Call {
            method: "GET".to_string(),
            url,
            target: Some("#mail-list".to_string()),
            swap: Some("innerHTML".to_string()),
        });
    }
}
