//! Pane/tab/dialog simulation for the docs-nav port (#2485).

pub const TABS: [&str; 5] = ["headings", "pages", "results", "comments", "bookmarks"];

#[derive(Clone, Debug, PartialEq)]
pub struct HeadingSource {
    pub tag: String,
    pub id: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HeadingRow {
    pub index: usize,
    pub target: String,
    pub level: usize,
    pub style: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Pane {
    pub built: bool,
    pub tabs: Vec<String>,
    pub active: String,
    pub hidden: Vec<bool>,
    pub tr_keys: Vec<String>,
    pub headings: Vec<HeadingRow>,
    pub page_offsets: Vec<usize>,
    pub results_html: Vec<String>,
    pub query: String,
}

impl Pane {
    pub fn new() -> Self {
        Pane {
            built: false,
            tabs: Vec::new(),
            active: "headings".to_string(),
            hidden: Vec::new(),
            tr_keys: Vec::new(),
            headings: Vec::new(),
            page_offsets: Vec::new(),
            results_html: Vec::new(),
            query: String::new(),
        }
    }

    pub fn build(&mut self) {
        if self.built {
            return;
        }
        self.built = true;
        self.tabs = TABS.iter().map(|name| name.to_string()).collect();
        self.hidden = vec![false, true, true, true, true];
        for key in [
            "docs-nav-headings",
            "docs-nav-pages",
            "docs-nav-results",
            "docs-nav-comments",
            "docs-nav-bookmarks",
        ] {
            self.tr_keys.push(key.to_string());
        }
    }

    pub fn refresh(
        &mut self,
        headings: &[HeadingSource],
        page_h: usize,
        scroll_height: usize,
    ) {
        self.build();
        self.headings.clear();
        for (index, heading) in headings.iter().enumerate() {
            let level = match super::docs_nav_core::heading_level(&heading.tag) {
                Some(value) => value,
                None => 1,
            };
            let target = match &heading.id {
                Some(value) if !value.is_empty() => value.clone(),
                _ => format!("sec-{index}"),
            };
            let padding = (level - 1) * 12 + 8;
            self.headings.push(HeadingRow {
                index,
                target,
                level,
                style: format!("padding-left:{padding}px"),
                text: heading.text.clone(),
            });
        }
        let page = if page_h == 0 { 1123 } else { page_h };
        let height = if scroll_height == 0 { page } else { scroll_height };
        let pages = ((height + page - 1) / page).max(1);
        self.page_offsets = (0..pages).map(|index| index * page).collect();
    }

    pub fn activate(&mut self, index: usize) {
        self.build();
        if index >= TABS.len() {
            return;
        }
        self.active = TABS[index].to_string();
        for (at, hidden) in self.hidden.iter_mut().enumerate() {
            *hidden = at != index;
        }
    }

    pub fn set_query(&mut self, query: &str, matches: &[(Option<String>, String)]) {
        self.query = query.to_string();
        self.build();
        self.activate(2);
        self.results_html.clear();
        for (scope, text) in matches {
            let label = match scope {
                Some(value) => format!("[{value}] {text}"),
                None => text.clone(),
            };
            self.results_html.push(format!(
                "<div class=\"gb-nav-row\" data-nav-jump=\"1\">{}</div>",
                super::docs_nav_core::escape_html(&label)
            ));
        }
    }

    pub fn jump_heading_text(&self, row_index: usize) -> Option<String> {
        self.headings.get(row_index).map(|row| row.text.clone())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogResult {
    Text(String),
    Flag(bool),
    Null,
}

#[derive(Clone, Debug)]
pub struct DialogModel {
    pub open: bool,
    pub is_prompt: bool,
    pub modal: bool,
    pub input_value: String,
    pub focusables: Vec<String>,
    pub active_focus: String,
    pub restore_focus: String,
    pub host_children: usize,
    pub resolved: Option<DialogResult>,
}

impl DialogModel {
    pub fn prompt(prefill: &str, restore: &str) -> Self {
        DialogModel {
            open: true,
            is_prompt: true,
            modal: true,
            input_value: prefill.to_string(),
            focusables: vec![
                "gb-ask-input".to_string(),
                "gb-ask-cancel".to_string(),
                "gb-ask-ok".to_string(),
            ],
            active_focus: "gb-ask-input".to_string(),
            restore_focus: restore.to_string(),
            host_children: 1,
            resolved: None,
        }
    }

    pub fn confirm(restore: &str) -> Self {
        DialogModel {
            open: true,
            is_prompt: false,
            modal: true,
            input_value: String::new(),
            focusables: vec!["gb-ask-cancel".to_string(), "gb-ask-ok".to_string()],
            active_focus: "gb-ask-cancel".to_string(),
            restore_focus: restore.to_string(),
            host_children: 1,
            resolved: None,
        }
    }

    pub fn key_tab(&mut self, shift: bool) {
        if !self.open || self.focusables.is_empty() {
            return;
        }
        let mut index = 0usize;
        for (at, item) in self.focusables.iter().enumerate() {
            if item == &self.active_focus {
                index = at;
                break;
            }
        }
        let len = self.focusables.len();
        let next = if shift { (index + len - 1) % len } else { (index + 1) % len };
        self.active_focus = self.focusables[next].clone();
    }

    pub fn click_ok(&mut self) {
        let result = if self.is_prompt {
            DialogResult::Text(self.input_value.clone())
        } else {
            DialogResult::Flag(true)
        };
        self.resolve(result);
    }

    pub fn click_cancel(&mut self) {
        let result = if self.is_prompt {
            DialogResult::Null
        } else {
            DialogResult::Flag(false)
        };
        self.resolve(result);
    }

    pub fn key_escape(&mut self) {
        if !self.open {
            return;
        }
        let result = if self.is_prompt {
            DialogResult::Null
        } else {
            DialogResult::Flag(false)
        };
        self.resolve(result);
    }

    fn resolve(&mut self, value: DialogResult) {
        self.resolved = Some(value);
        self.open = false;
        self.host_children = 0;
        self.active_focus = self.restore_focus.clone();
    }
}
