//! DOM node stub mirror for the animation engine tests.

use std::collections::BTreeMap;

pub struct Node {
    pub dataset: BTreeMap<String, String>,
    pub attrs: BTreeMap<String, String>,
    pub style: BTreeMap<String, String>,
    pub paragraphs: Vec<Option<String>>,
    pub ignore_style_attr: bool,
    pub opacity_override: Option<String>,
    pub fail_opacity_set: bool,
}

impl Node {
    pub fn new_div(id: &str) -> Self {
        let mut dataset = BTreeMap::new();
        dataset.insert("id".to_string(), id.to_string());
        let mut attrs = BTreeMap::new();
        attrs.insert("style".to_string(), String::new());
        Node {
            dataset,
            attrs,
            style: BTreeMap::new(),
            paragraphs: Vec::new(),
            ignore_style_attr: false,
            opacity_override: None,
            fail_opacity_set: false,
        }
    }

    pub fn set_attribute(&mut self, key: &str, value: &str) {
        if key == "style" && self.ignore_style_attr {
            return;
        }
        self.attrs.insert(key.to_string(), value.to_string());
        if key == "style" {
            self.style.clear();
            for pair in value.split(';') {
                if let Some(at) = pair.find(':') {
                    let prop = pair[..at].trim();
                    let val = pair[at + 1..].trim();
                    if !prop.is_empty() {
                        self.style.insert(prop.to_string(), val.to_string());
                    }
                }
            }
        }
    }

    pub fn get_attribute(&self, key: &str) -> Option<String> {
        self.attrs.get(key).cloned()
    }

    pub fn style_get(&self, key: &str) -> Option<String> {
        if key == "opacity" {
            if let Some(value) = &self.opacity_override {
                return Some(value.clone());
            }
        }
        self.style.get(key).cloned()
    }

    pub fn style_set(&mut self, key: &str, value: &str) -> bool {
        if key == "opacity" && self.fail_opacity_set {
            return false;
        }
        self.style.insert(key.to_string(), value.to_string());
        true
    }
}

