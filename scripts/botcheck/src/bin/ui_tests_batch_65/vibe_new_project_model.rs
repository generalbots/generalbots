use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const KINDS: [&str; 3] = ["bot", "website", "apps"];
pub const KIND_NAMES: [&str; 3] = ["Bot", "Website", "Apps"];
pub const TIERS: [&str; 3] = ["small", "medium", "large"];
pub const SOURCE_IDS: [&str; 3] = ["internal", "github", "import"];

fn frameworks_for(kind: &str) -> Vec<&'static str> {
    match kind {
        "website" => vec!["htmx"],
        "apps" => vec!["node", "python", "rust"],
        _ => Vec::new(),
    }
}

fn project_type(kind: &str) -> &'static str {
    match kind {
        "bot" => "bot",
        "website" => "website",
        _ => "apps",
    }
}

fn display_runtime(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => {
            let mut text = first.to_uppercase().collect::<String>();
            text.push_str(chars.as_str());
            text
        }
        None => String::new(),
    }
}

#[derive(Clone, Debug)]
pub struct NewProjectCall {
    pub url: String,
    pub body: Value,
}

pub struct NewProjectModel {
    pub kind_index: usize,
    pub tier_index: usize,
    pub source_index: usize,
    pub name: String,
    pub desc: String,
    pub clone_url: String,
    pub frameworks: BTreeMap<String, String>,
    pub framework: String,
    pub framework_notice: String,
    pub scroll_y: i64,
    pub active_element: Option<String>,
    pub calls: Vec<NewProjectCall>,
    pub creating: bool,
}

impl NewProjectModel {
    pub fn new() -> Self {
        Self {
            kind_index: 0,
            tier_index: 0,
            source_index: 0,
            name: String::new(),
            desc: String::new(),
            clone_url: String::new(),
            frameworks: BTreeMap::new(),
            framework: String::new(),
            framework_notice: String::new(),
            scroll_y: 0,
            active_element: None,
            calls: Vec::new(),
            creating: false,
        }
    }

    pub fn kind_id(&self) -> &'static str {
        match KINDS.get(self.kind_index) {
            Some(kind) => kind,
            None => "bot",
        }
    }

    pub fn source_id(&self) -> &'static str {
        match SOURCE_IDS.get(self.source_index) {
            Some(source) => source,
            None => "internal",
        }
    }

    pub fn open(&mut self) {
        self.render(None);
    }

    pub fn framework_list(&self) -> Vec<&'static str> {
        frameworks_for(self.kind_id())
    }

    pub fn framework_selector_exists(&self) -> bool {
        !self.framework_list().is_empty()
    }

    pub fn has_framework_label(&self) -> bool {
        self.framework_selector_exists()
    }

    fn sync_framework(&mut self) {
        let list = frameworks_for(self.kind_id());
        if list.is_empty() {
            self.framework.clear();
            return;
        }
        let kind = self.kind_id().to_string();
        let remembered = match self.frameworks.get(&kind) {
            Some(value) => Some(value.clone()),
            None => None,
        };
        if let Some(value) = remembered {
            if list.contains(&value.as_str()) {
                self.framework = value;
            } else if !list.contains(&self.framework.as_str()) {
                self.framework = list[0].to_string();
            }
        } else if !list.contains(&self.framework.as_str()) {
            self.framework = list[0].to_string();
        }
        self.frameworks.insert(kind, self.framework.clone());
    }

    pub fn runtime_label(&self) -> String {
        if !self.framework_list().is_empty() {
            self.framework.clone()
        } else if self.kind_id() == "bot" {
            "BASIC".to_string()
        } else {
            self.kind_id().to_string()
        }
    }

    pub fn runtime_summary(&self) -> String {
        format!("Selected runtime: {}", self.runtime_label())
    }

    fn render(&mut self, focus_selector: Option<String>) {
        self.sync_framework();
        self.active_element = focus_selector;
    }

    pub fn select_kind(&mut self, index: usize) {
        if index >= KINDS.len() {
            return;
        }
        let prev_kind = self.kind_id();
        let prev_name = match KIND_NAMES.get(self.kind_index) {
            Some(name) => *name,
            None => "",
        };
        let prev_list = frameworks_for(prev_kind);
        let prev_runtime = self.framework.clone();
        self.kind_index = index;
        let next_kind = self.kind_id();
        let next_name = match KIND_NAMES.get(index) {
            Some(name) => *name,
            None => "",
        };
        let next_list = frameworks_for(next_kind);
        self.framework_notice.clear();
        if !prev_list.is_empty()
            && !prev_runtime.is_empty()
            && !next_list.contains(&prev_runtime.as_str())
        {
            let remembered = match self.frameworks.get(next_kind) {
                Some(value) => Some(value.clone()),
                None => None,
            };
            let next_runtime = match remembered {
                Some(value) => value,
                None => match next_list.first() {
                    Some(value) => (*value).to_string(),
                    None => String::new(),
                },
            };
            let shown = display_runtime(&prev_runtime);
            self.framework_notice = format!(
                "{shown} is not available for {next_name}; runtime set to {next_runtime}. Returning to {prev_name} restores {shown}."
            );
        }
        self.render(Some(format!(".vibe-np-kind[data-kind=\"{index}\"]")));
    }

    pub fn select_framework(&mut self, value: &str) {
        self.framework = value.to_string();
        let kind = self.kind_id().to_string();
        self.frameworks.insert(kind, value.to_string());
    }

    pub fn selected_framework(&self) -> &str {
        &self.framework
    }

    pub fn set_source(&mut self, value: &str) {
        if let Some(index) = SOURCE_IDS.iter().position(|source| *source == value) {
            self.source_index = index;
            self.render(Some(format!(
                "input[name=\"vnp-source\"][value=\"{value}\"]"
            )));
        }
    }

    pub fn set_tier(&mut self, value: &str) {
        if let Some(index) = TIERS.iter().position(|tier| *tier == value) {
            self.tier_index = index;
            self.render(Some(format!(
                "input[name=\"vnp-tier\"][value=\"{value}\"]"
            )));
        }
    }

    pub fn radio_exists(&self, name: &str, value: &str) -> bool {
        match name {
            "vnp-source" => SOURCE_IDS.contains(&value),
            "vnp-tier" => TIERS.contains(&value),
            _ => false,
        }
    }

    pub fn clone_field_visible(&self) -> bool {
        let source = self.source_id();
        source == "import" || source == "github"
    }

    pub fn set_name(&mut self, value: &str) {
        self.name = value.to_string();
    }

    pub fn set_desc(&mut self, value: &str) {
        self.desc = value.to_string();
    }

    pub fn set_clone_url(&mut self, value: &str) {
        if self.clone_field_visible() {
            self.clone_url = value.to_string();
        }
    }

    pub fn click_create(&mut self) {
        if self.creating {
            return;
        }
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.name = name.clone();
        self.sync_framework();
        let list = self.framework_list();
        if !list.is_empty() && !list.contains(&self.framework.as_str()) {
            return;
        }
        let source = self.source_id().to_string();
        let mut clone_url = String::new();
        if source == "github" || source == "import" {
            clone_url = self.clone_url.trim().to_string();
            if clone_url.is_empty() {
                return;
            }
        }
        self.creating = true;
        let framework_value = if list.is_empty() {
            Value::Null
        } else {
            Value::String(self.framework.clone())
        };
        let source_control = if source == "internal" {
            "git".to_string()
        } else {
            source.clone()
        };
        let clone_value = if clone_url.is_empty() {
            Value::Null
        } else {
            Value::String(clone_url)
        };
        let description = self.desc.trim();
        let desc_value = if description.is_empty() {
            Value::Null
        } else {
            Value::String(description.to_string())
        };
        let tier = match TIERS.get(self.tier_index) {
            Some(tier) => *tier,
            None => "small",
        };
        let body = json!({
            "name": name,
            "project_type": project_type(self.kind_id()),
            "environment": "development",
            "framework": framework_value,
            "source_control": source_control,
            "clone_url": clone_value,
            "description": desc_value,
            "payload": { "env_tier": tier, "creator": "vibe-new" }
        });
        self.calls.push(NewProjectCall {
            url: "/api/vibe/projects".to_string(),
            body,
        });
        self.creating = false;
    }
}
