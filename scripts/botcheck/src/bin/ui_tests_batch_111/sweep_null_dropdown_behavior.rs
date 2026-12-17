//! Rust model of the stubbed-VM assertions in 86_sweep_null_dropdown_resolve.js.

#[derive(Clone, Debug)]
struct Attendant {
    dropdown_exists: bool,
    removed_show: usize,
    status_anchor_selector_checked: bool,
}

impl Attendant {
    fn new(dropdown_exists: bool) -> Self {
        Self {
            dropdown_exists,
            removed_show: 0,
            status_anchor_selector_checked: false,
        }
    }

    fn click(&mut self, inside_status_anchor: bool) {
        self.status_anchor_selector_checked = true;
        if inside_status_anchor {
            return;
        }
        if self.dropdown_exists {
            self.removed_show += 1;
        }
    }
}

#[test]
fn outside_click_with_absent_dropdown_touches_nothing() {
    let mut attendant = Attendant::new(false);
    attendant.click(false);
    assert!(attendant.status_anchor_selector_checked);
    assert_eq!(attendant.removed_show, 0);
}

#[test]
fn outside_click_with_present_dropdown_hides_it() {
    let mut attendant = Attendant::new(true);
    attendant.click(false);
    assert_eq!(attendant.removed_show, 1);
}

#[test]
fn inside_anchor_click_leaves_dropdown_untouched() {
    let mut attendant = Attendant::new(true);
    attendant.click(true);
    assert_eq!(attendant.removed_show, 0);
}

#[derive(Clone, Debug)]
struct Element {
    attributes: Vec<(String, String)>,
}

impl Element {
    fn new() -> Self {
        Self {
            attributes: Vec::new(),
        }
    }

    fn set_attribute(&mut self, key: &str, value: &str) {
        self.attributes.push((key.to_string(), value.to_string()));
    }

    fn get_attribute(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Default)]
struct Status {
    selector_targets: Vec<(String, usize)>,
    elements: Vec<Element>,
    help_texts: Vec<(String, String)>,
}

impl Status {
    fn resolve_target(&self, target: Target) -> Option<usize> {
        match target {
            Target::Element(index) => Some(index),
            Target::Selector(selector) => self
                .selector_targets
                .iter()
                .find(|(key, _)| key.as_str() == selector)
                .map(|(_, index)| *index),
        }
    }

    fn register_help(&mut self, target: Target, key: &str, text: &str) -> Option<usize> {
        let index = self.resolve_target(target)?;
        if let Some(element) = self.elements.get_mut(index) {
            element.set_attribute("data-help", key);
            element.set_attribute("data-tooltip", text);
            element.set_attribute("title", text);
        }
        self.help_texts.push((key.to_string(), text.to_string()));
        Some(index)
    }

    fn bridge_register_help(&mut self, target: Target, key: &str, text: &str) -> Option<usize> {
        self.register_help(target, key, text)
    }
}

#[derive(Clone, Copy)]
enum Target<'a> {
    Element(usize),
    Selector(&'a str),
}

#[test]
fn register_help_resolves_element_targets() {
    let mut status = Status::default();
    status.elements.push(Element::new());
    let returned = status.register_help(Target::Element(0), "browser-url-help", "Enter a URL");
    assert_eq!(returned, Some(0));
    let element = &status.elements[0];
    assert_eq!(element.get_attribute("data-help"), Some("browser-url-help"));
    assert_eq!(element.get_attribute("data-tooltip"), Some("Enter a URL"));
    assert!(status
        .help_texts
        .iter()
        .any(|(key, text)| key.as_str() == "browser-url-help" && text.as_str() == "Enter a URL"));
}

#[test]
fn register_help_resolves_selectors_and_tolerates_unmatched() {
    let mut status = Status::default();
    status.elements.push(Element::new());
    status.selector_targets.push(("#toolbar".to_string(), 0));
    let returned = status.register_help(Target::Selector("#toolbar"), "toolbar-help", "Toolbar tip");
    assert_eq!(returned, Some(0));
    assert_eq!(status.elements[0].get_attribute("title"), Some("Toolbar tip"));
    assert_eq!(
        status.register_help(Target::Selector("#missing"), "absent-help", "No target"),
        None
    );
}

#[test]
fn window_manager_bridge_uses_same_resolve_target_path() {
    let mut status = Status::default();
    status.elements.push(Element::new());
    let returned = status.bridge_register_help(Target::Element(0), "bridge-help", "Bridge tip");
    assert_eq!(returned, Some(0));
    assert_eq!(status.elements[0].get_attribute("data-tooltip"), Some("Bridge tip"));
}
