use serde_json::Value;
use std::collections::BTreeMap;

use super::forms_forms_controls::{self, Control, OptionsInput, PatchValue};
use super::forms_state::{
    default_state, load_state_value, state_to_json, Banner, FormsState, StatusRegion,
};
use super::forms_templates::template_build_html;

pub struct FormsModel {
    pub article_exists: bool,
    pub article_doc_id: Option<String>,
    pub article_detached: bool,
    pub title_value: Option<String>,
    pub storage: BTreeMap<String, String>,
    pub state: FormsState,
    pub insertions: Vec<(String, String)>,
    pub statuses: Vec<String>,
    pub banner: Option<Banner>,
    pub top_children: Vec<String>,
    pub status_region: Option<StatusRegion>,
}

impl FormsModel {
    pub fn new() -> Self {
        Self {
            article_exists: false,
            article_doc_id: None,
            article_detached: false,
            title_value: None,
            storage: BTreeMap::new(),
            state: default_state(),
            insertions: Vec::new(),
            statuses: Vec::new(),
            banner: None,
            top_children: Vec::new(),
            status_region: None,
        }
    }

    pub fn make_article(&mut self, doc_id: &str) {
        self.article_exists = true;
        self.article_doc_id = Some(doc_id.to_string());
        self.article_detached = false;
        self.top_children = vec!["article".to_string()];
    }

    pub fn remove_article(&mut self) {
        self.article_exists = false;
        self.article_detached = true;
    }

    pub fn doc_id(&self) -> String {
        if self.article_exists {
            if let Some(id) = &self.article_doc_id {
                if !id.is_empty() {
                    return id.clone();
                }
            }
        }
        if let Some(title) = &self.title_value {
            if !title.is_empty() {
                return title.clone();
            }
        }
        "current".to_string()
    }

    pub fn doc_key(&self, name: &str) -> String {
        format!("docs2427:{}:{name}", self.doc_id())
    }

    pub fn write_store(&mut self, name: &str, value: &Value) -> bool {
        let key = self.doc_key(name);
        let raw = match serde_json::to_string(value) {
            Ok(text) => text,
            Err(_) => return false,
        };
        self.storage.insert(key, raw);
        true
    }

    pub fn read_store(&self, name: &str, fallback: Option<Value>) -> Option<Value> {
        let key = self.doc_key(name);
        let raw = match self.storage.get(&key) {
            Some(raw) => raw,
            None => return fallback,
        };
        match serde_json::from_str::<Value>(raw) {
            Ok(Value::Null) => fallback,
            Ok(value) => Some(value),
            Err(_) => fallback,
        }
    }

    pub fn set_raw(&mut self, name: &str, raw: &str) {
        let key = self.doc_key(name);
        self.storage.insert(key, raw.to_string());
    }

    pub fn set_stored_state(&mut self, value: &Value) {
        self.write_store("state", value);
    }

    pub fn persist(&mut self) -> bool {
        let value = state_to_json(&self.state);
        self.write_store("state", &value)
    }

    pub fn load_state(&mut self) -> FormsState {
        let stored = self.read_store("state", None);
        self.state = load_state_value(stored.as_ref());
        self.state.clone()
    }

    pub fn local_note(&self) -> String {
        "Local only — not saved to the server".to_string()
    }

    pub fn preview_note(&self) -> String {
        "Preview only — no real signature or redaction".to_string()
    }

    pub fn apply_template(&mut self, template: &super::forms_templates::Template) -> bool {
        if !self.article_exists {
            return false;
        }
        let html = template_build_html(Some(template));
        self.insertions.push(("beforeend".to_string(), html));
        self.state.selected_template = template.id.to_string();
        self.persist();
        self.statuses
            .push("Template inserted into the document".to_string());
        true
    }

    pub fn insert_control(&mut self, type_id: &str, has_host: bool) -> Option<Control> {
        if !has_host {
            return None;
        }
        let descriptor = forms_controls::create(
            Some(type_id),
            forms_controls::ControlOptions {
                label: Some(forms_controls::type_name(type_id)),
                ..forms_controls::ControlOptions::default()
            },
        );
        let html = format!("<p>{}</p>", forms_controls::render(&descriptor));
        self.insertions.push(("beforeend".to_string(), html));
        self.state.controls = vec![descriptor.clone()];
        self.persist();
        self.statuses
            .push("Control inserted into the document".to_string());
        Some(descriptor)
    }

    pub fn update_control_in_dom(
        &mut self,
        id: &str,
        patch: &BTreeMap<String, PatchValue>,
        host: &mut Vec<BTreeMap<String, String>>,
    ) -> bool {
        let position = host.iter().position(|node| {
            matches!(node.get("data-form-id"), Some(value) if value == id)
        });
        let index = match position {
            Some(index) => index,
            None => return false,
        };
        let mut merged = match forms_controls::parse_from_attributes(&host[index]) {
            Some(control) => control,
            None => return false,
        };
        for (name, value) in patch {
            match (name.as_str(), value) {
                ("label", PatchValue::Text(text)) => merged.label = text.clone(),
                ("value", PatchValue::Text(text)) => merged.value = text.clone(),
                ("options", PatchValue::Options(OptionsInput::List(items))) => {
                    merged.options = items.clone()
                }
                ("options", PatchValue::Options(OptionsInput::Text(text))) => {
                    merged.options = text
                        .split(|ch| ch == ',' || ch == '\n')
                        .map(|part| part.trim().to_string())
                        .filter(|part| !part.is_empty())
                        .collect()
                }
                ("required", PatchValue::Required(flag)) => merged.required = *flag,
                _ => {}
            }
        }
        host[index] = forms_controls::to_attr_map(&merged);
        self.state.controls = forms_controls::sync_from_dom(host);
        self.persist();
        true
    }
}
