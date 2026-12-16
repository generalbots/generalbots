use serde_json::{json, Value};
use std::collections::BTreeSet;


const TOTAL: usize = 1000;
const PAGE: usize = 200;

#[derive(Clone, Debug)]
struct FilterRequest {
    method: String,
    url: String,
    body: Value,
}

struct FilterMenu {
    values: Vec<String>,
    selected: BTreeSet<String>,
    page: usize,
    query: String,
    open: bool,
    apply_disabled: bool,
    status: String,
    count_text: String,
    count_selected: usize,
    count_total: usize,
    fail_next: bool,
    requests: Vec<FilterRequest>,
}

fn value_at(index: usize) -> String {
    format!("SKU-{index:04}")
}

fn value_list(indices: std::ops::RangeInclusive<usize>) -> Vec<String> {
    indices.map(value_at).collect()
}

fn format_count(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

impl FilterMenu {
    fn open(values: Vec<String>, current: Option<&[String]>) -> Self {
        let mut selected = BTreeSet::new();
        match current {
            Some(wanted) => {
                let wanted_set: BTreeSet<&str> =
                    wanted.iter().map(String::as_str).collect();
                for value in &values {
                    if wanted_set.contains(value.as_str()) {
                        selected.insert(value.clone());
                    }
                }
            }
            None => {
                for value in &values {
                    selected.insert(value.clone());
                }
            }
        }
        let mut menu = Self {
            values,
            selected,
            page: 0,
            query: String::new(),
            open: true,
            apply_disabled: false,
            status: String::new(),
            count_text: String::new(),
            count_selected: 0,
            count_total: 0,
            fail_next: false,
            requests: Vec::new(),
        };
        menu.update_count();
        menu
    }

    fn update_count(&mut self) {
        self.count_total = self.values.len();
        self.count_selected = self.selected.len();
        self.count_text = if self.count_total > 0 && self.count_selected == self.count_total {
            format!(
                "All {} values selected",
                format_count(self.count_total)
            )
        } else {
            format!(
                "{} of {} selected",
                format_count(self.count_selected),
                format_count(self.count_total)
            )
        };
        self.apply_disabled = self.count_selected == 0;
        if self.count_selected == 0 {
            self.status = "Select at least one value to apply.".to_string();
        } else if !self.status.starts_with("Could not") {
            self.status.clear();
        }
    }

    fn filtered(&self) -> Vec<String> {
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return self.values.clone();
        }
        self.values
            .iter()
            .filter(|value| value.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    fn pages(&self) -> usize {
        let len = self.filtered().len();
        ((len + PAGE - 1) / PAGE).max(1)
    }

    fn visible_page(&mut self) -> Vec<String> {
        let filtered = self.filtered();
        let pages = ((filtered.len() + PAGE - 1) / PAGE).max(1);
        if self.page > pages - 1 {
            self.page = pages - 1;
        }
        filtered
            .into_iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .collect()
    }

    fn page_label(&self) -> String {
        format!("Page {} of {}", self.page + 1, self.pages())
    }

    fn previous_disabled(&self) -> bool {
        self.page == 0
    }

    fn next_disabled(&self) -> bool {
        self.page >= self.pages() - 1
    }

    fn previous(&mut self) {
        if self.page > 0 {
            self.page -= 1;
        }
    }

    fn next(&mut self) {
        self.visible_page();
        let pages = self.pages();
        if self.page < pages - 1 {
            self.page += 1;
        }
    }

    fn search(&mut self, query: &str) {
        self.query = query.to_string();
        self.page = 0;
    }

    fn checked(&self, value: &str) -> bool {
        self.selected.contains(value)
    }

    fn set_checked(&mut self, value: &str, checked: bool) {
        if checked {
            self.selected.insert(value.to_string());
        } else {
            self.selected.remove(value);
        }
        self.update_count();
    }

    fn clear_visible(&mut self) {
        let visible = self.visible_page();
        for value in visible {
            self.selected.remove(&value);
        }
        self.update_count();
    }

    fn select_none(&mut self) {
        self.selected.clear();
        self.update_count();
    }

    fn select_all(&mut self) {
        for value in &self.values {
            self.selected.insert(value.clone());
        }
        self.update_count();
    }

    fn select_visible(&mut self) {
        let visible = self.visible_page();
        self.selected.clear();
        for value in visible {
            self.selected.insert(value);
        }
        self.update_count();
    }

    fn apply(&mut self) {
        let chosen: Vec<String> = self
            .values
            .iter()
            .filter(|value| self.selected.contains(*value))
            .cloned()
            .collect();
        if chosen.is_empty() {
            return;
        }
        self.apply_disabled = true;
        self.status = "Applying...".to_string();
        let body = json!({
            "col": 0,
            "filter_type": "list",
            "values": chosen,
        });
        self.requests.push(FilterRequest {
            method: "POST".to_string(),
            url: "/api/sheet/filter".to_string(),
            body,
        });
        if self.fail_next {
            self.apply_disabled = false;
            self.status = "Could not save the filter. Your selection was kept.".to_string();
            return;
        }
        self.open = false;
    }

    fn clear(&mut self) {
        self.requests.push(FilterRequest {
            method: "POST".to_string(),
            url: "/api/sheet/filter/clear".to_string(),
            body: json!({"col": 0}),
        });
        self.open = false;
    }

    fn pointer_down(&mut self, inside: bool) {
        if !inside {
            self.open = false;
        }
    }
}

fn apply_sends_explicit_values(payload: &FilterRequest) -> Vec<String> {
    assert_eq!(payload.method, "POST");
    assert_eq!(payload.url, "/api/sheet/filter");
    assert_eq!(
        payload.body.get("filter_type").and_then(Value::as_str),
        Some("list")
    );
    match payload.body.get("values").and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(ToString::to_string))
            .collect(),
        None => Vec::new(),
    }
}
