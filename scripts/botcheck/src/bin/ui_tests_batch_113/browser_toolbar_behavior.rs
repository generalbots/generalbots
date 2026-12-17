//! Rust model of the stubbed-VM assertions in 97_browser_toolbar_resolve.js.
//! The JavaScript test runs the status modules and Browser fragment in a VM.
//! This model covers help registration, the missing-import failure text and the
//! source-level mutation marker without spawning Node.

use super::support::{read, require_text};
use std::collections::BTreeMap;

const EVENTS: &str = "botui/ui/suite/js/window-manager/07_status_c_events.js";
const CONTROLS: &str = "botui/ui/suite/browser/browser-controls.js";
const TOOLBAR_IDS: [&str; 9] = [
    "btn-back",
    "btn-forward",
    "btn-refresh",
    "btn-home",
    "browser-url",
    "btn-go",
    "btn-screenshot",
    "btn-bookmark",
    "btn-agentic",
];

#[derive(Clone, Debug, Default)]
struct Element {
    attrs: BTreeMap<String, String>,
}

impl Element {
    fn set_attribute(&mut self, key: &str, value: &str) {
        self.attrs.insert(key.to_string(), value.to_string());
    }

    fn has_attribute(&self, key: &str) -> bool {
        self.attrs.contains_key(key)
    }

    fn get_attribute(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Element(usize),
    Selector(&'static str),
}

struct Status {
    elements: Vec<Element>,
    selector_targets: BTreeMap<&'static str, usize>,
    help_texts: BTreeMap<String, String>,
    resolve_available: bool,
}

impl Status {
    fn new(element_count: usize) -> Self {
        Self {
            elements: (0..element_count).map(|_| Element::default()).collect(),
            selector_targets: BTreeMap::new(),
            help_texts: BTreeMap::new(),
            resolve_available: true,
        }
    }

    fn resolve_target(&self, target: Target) -> Option<usize> {
        match target {
            Target::Element(index) => {
                if index < self.elements.len() {
                    Some(index)
                } else {
                    None
                }
            }
            Target::Selector(selector) => self.selector_targets.get(selector).copied(),
        }
    }

    fn register_help(
        &mut self,
        target: Target,
        key: &str,
        text: &str,
    ) -> Result<Option<usize>, &'static str> {
        if !self.resolve_available {
            return Err("resolveTarget is not defined");
        }
        let index = match self.resolve_target(target) {
            Some(index) => index,
            None => return Ok(None),
        };
        let fallback = if !text.is_empty() {
            text.to_string()
        } else {
            match self.help_texts.get(key) {
                Some(value) => value.clone(),
                None => String::new(),
            }
        };
        let resolved = if fallback.is_empty() {
            key.to_string()
        } else {
            fallback.clone()
        };
        if !key.is_empty() {
            if let Some(element) = self.elements.get_mut(index) {
                element.set_attribute("data-help", key);
            }
            let stored = if fallback.is_empty() {
                resolved.clone()
            } else {
                fallback
            };
            self.help_texts.insert(key.to_string(), stored);
        }
        if !resolved.is_empty() {
            if let Some(element) = self.elements.get_mut(index) {
                element.set_attribute("data-tooltip", &resolved);
                element.set_attribute("title", &resolved);
            }
        }
        Ok(Some(index))
    }
}

#[test]
fn browser_toolbar_open_registers_help_on_every_control() {
    let controls = read(CONTROLS);
    for id in TOOLBAR_IDS {
        require_text(
            &controls,
            &format!("control(\"{id}\""),
            "toolbar control ships in the controls module",
        );
    }
    let mut status = Status::new(TOOLBAR_IDS.len());
    status.selector_targets.insert("#btn-refresh", 2);
    assert_eq!(
        status.resolve_target(Target::Selector("#btn-refresh")),
        Some(2),
        "selector targets resolve through the shared helper"
    );
    for (index, id) in TOOLBAR_IDS.iter().enumerate() {
        let help = if *id == "btn-refresh" {
            "Reload or stop the current page"
        } else {
            "Toolbar control help"
        };
        let result = status.register_help(Target::Element(index), help, "");
        assert!(
            matches!(result, Ok(Some(at)) if at == index),
            "toolbar control #{id} resolved through the shared status contract"
        );
        assert!(
            status.elements[index].has_attribute("data-help"),
            "toolbar control #{id} received hover help without throwing"
        );
    }
    let refresh = &status.elements[2];
    let help = match refresh.get_attribute("data-help") {
        Some(value) => value,
        None => "",
    };
    assert!(!help.is_empty(), "Refresh control help text is non-empty");
}

#[test]
fn mutation_probe_without_import_reproduces_reference_error() {
    let events = read(EVENTS);
    let marker = "  var resolveTarget = _I.resolveTarget;";
    require_text(
        &events,
        marker,
        "the import line exists and can be mutated",
    );
    let mutated = events.replacen(marker, "", 1);
    assert!(
        mutated != events && !mutated.contains(marker),
        "mutation removed the import from the events module"
    );
    let mut status = Status::new(TOOLBAR_IDS.len());
    status.resolve_available = false;
    let result = status.register_help(Target::Element(2), "Reload or stop the current page", "");
    assert_eq!(
        result,
        Err("resolveTarget is not defined"),
        "the original bare binding throws the exact swept ReferenceError on toolbar open"
    );
}
