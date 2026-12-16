use super::support::{require_match, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct Style {
    font_weight: String,
    font_style: String,
    font_size: String,
}

impl Style {
    fn value(&self, key: &str) -> String {
        match key {
            "font_weight" => self.font_weight.clone(),
            "font_style" => self.font_style.clone(),
            "font_size" => self.font_size.clone(),
            _ => String::new(),
        }
    }

    fn set(&mut self, key: &str, value: &str) {
        match key {
            "font_weight" => self.font_weight = value.to_string(),
            "font_style" => self.font_style = value.to_string(),
            "font_size" => self.font_size = value.to_string(),
            _ => {}
        }
    }

    fn inline_style(&self) -> String {
        let mut parts = Vec::new();
        if !self.font_weight.is_empty() {
            parts.push(format!("font-weight:{}", self.font_weight));
        }
        if !self.font_style.is_empty() {
            parts.push(format!("font-style:{}", self.font_style));
        }
        if !self.font_size.is_empty() {
            parts.push(format!("font-size:{}", self.font_size));
        }
        parts.join(";")
    }
}

#[derive(Clone, Debug)]
struct Element {
    id: &'static str,
    style: Style,
}

#[derive(Clone, Debug)]
struct Request {
    style: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
struct UndoEntry {
    id: String,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
}

struct FormatWorld {
    elements: Vec<Element>,
    selected_id: Option<String>,
    caret_owner: Option<String>,
    bold_pressed: bool,
    italic_pressed: bool,
    requests: Vec<Request>,
    undo_entries: Vec<UndoEntry>,
    activity_edit: usize,
    activity_snapshot: usize,
}

fn is_active(value: &str, key: &str) -> bool {
    let text = value.to_lowercase();
    if key == "font_style" {
        return text == "italic" || text == "oblique";
    }
    if text == "bold" || text == "bolder" {
        return true;
    }
    match text.parse::<i32>() {
        Ok(weight) => weight >= 600,
        Err(_) => false,
    }
}

impl FormatWorld {
    fn new() -> Self {
        Self {
            elements: vec![
                Element {
                    id: "el_1",
                    style: Style::default(),
                },
                Element {
                    id: "el_2",
                    style: Style::default(),
                },
            ],
            selected_id: None,
            caret_owner: None,
            bold_pressed: false,
            italic_pressed: false,
            requests: Vec::new(),
            undo_entries: Vec::new(),
            activity_edit: 0,
            activity_snapshot: 0,
        }
    }

    fn element_index(&self, id: &str) -> Option<usize> {
        self.elements.iter().position(|element| element.id == id)
    }

    fn element(&self, id: &str) -> Option<&Element> {
        self.element_index(id).map(|index| &self.elements[index])
    }

    fn element_mut(&mut self, id: &str) -> Option<&mut Element> {
        match self.element_index(id) {
            Some(index) => Some(&mut self.elements[index]),
            None => None,
        }
    }

    fn target_id(&self) -> Option<String> {
        self.selected_id
            .clone()
            .or_else(|| self.caret_owner.clone())
    }

    fn current_value(&self, id: &str, key: &str) -> String {
        match self.element(id) {
            Some(element) => element.style.value(key),
            None => String::new(),
        }
    }

    fn sync_toolbar(&mut self) {
        let target = self.target_id();
        self.bold_pressed = target
            .as_deref()
            .map(|id| is_active(&self.current_value(id, "font_weight"), "font_weight"))
            .unwrap_or(false);
        self.italic_pressed = target
            .as_deref()
            .map(|id| is_active(&self.current_value(id, "font_style"), "font_style"))
            .unwrap_or(false);
    }

    fn select_element(&mut self, id: &str) {
        self.selected_id = Some(id.to_string());
        self.sync_toolbar();
    }

    fn deselect_all(&mut self) {
        self.selected_id = None;
        self.sync_toolbar();
    }

    fn set_caret_owner(&mut self, id: &str) {
        self.caret_owner = Some(id.to_string());
    }

    fn persist(&mut self, style: Vec<(String, String)>) {
        let Some(target) = self.target_id() else {
            return;
        };
        let mut before = BTreeMap::new();
        for (key, _) in &style {
            let current = match self.element(&target).map(|element| element.style.value(key)) {
                Some(value) if !value.is_empty() => value,
                _ if key == "font_weight" => "normal".to_string(),
                _ if key == "font_style" => "normal".to_string(),
                _ => String::new(),
            };
            before.insert(key.clone(), current);
        }
        if let Some(element) = self.element_mut(&target) {
            for (key, value) in &style {
                element.style.set(key, value);
            }
        }
        let mut after = BTreeMap::new();
        for (key, value) in &style {
            after.insert(key.clone(), value.clone());
        }
        self.undo_entries.push(UndoEntry {
            id: target.clone(),
            before,
            after,
        });
        self.requests.push(Request { style });
        self.activity_edit += 1;
        self.activity_snapshot += 1;
    }

    fn toggle(&mut self, key: &str, on: &str) {
        let Some(target) = self.target_id() else {
            self.sync_toolbar();
            return;
        };
        let active = is_active(&self.current_value(&target, key), key);
        let value = if active { "normal" } else { on };
        self.persist(vec![(key.to_string(), value.to_string())]);
        self.sync_toolbar();
    }

    fn click_bold(&mut self) {
        self.toggle("font_weight", "bold");
    }

    fn click_italic(&mut self) {
        self.toggle("font_style", "italic");
    }

    fn keydown(&mut self, key: &str) -> bool {
        match key {
            "b" => {
                self.click_bold();
                true
            }
            "i" => {
                self.click_italic();
                true
            }
            _ => false,
        }
    }

    fn set_font_weight(&mut self, id: &str, value: &str) {
        if let Some(element) = self.element_mut(id) {
            element.style.font_weight = value.to_string();
        }
    }

    fn inline_style(&self, id: &str) -> String {
        match self.element(id) {
            Some(element) => element.style.inline_style(),
            None => String::new(),
        }
    }

    fn last_request(&self) -> Option<&Request> {
        self.requests.last()
    }
}

fn assert_one_request(world: &FormatWorld, key: &str, value: &str, label: &str) {
    let Some(request) = world.last_request() else {
        assert!(false, "{label}: no request");
        return;
    };
    assert_eq!(
        request.style.len(),
        1,
        "{label}: one style key, got {:?}",
        request.style
    );
    assert_eq!(request.style[0].0, key, "{label}: one style key");
    assert_eq!(request.style[0].1, value, "{label}: value {value}");
}

#[test]
fn slides_format_toggle_3877() {
    let toolbar = suite("slides/modules/08_toolbar.js");
    require_text(
        &toolbar,
        "key: \"font_weight\", on: \"bold\"",
        "Bold toggle spec",
    );
    require_text(
        &toolbar,
        "key: \"font_style\", on: \"italic\"",
        "Italic toggle spec",
    );
    require_text(
        &toolbar,
        "button._gbSlToggleBound = true;",
        "toggle buttons mark themselves as bound",
    );
    require_text(
        &toolbar,
        "if (button._gbSlToggleBound) return; // #3878 — one click, one entry",
        "generic style binding skips toggle buttons",
    );
    require_text(
        &toolbar,
        "window.GBSlidesToolbar = { sync: syncToolbar };",
        "toolbar sync is exported",
    );
    let canvas = suite("slides/modules/03_canvas.js");
    require_text(
        &canvas,
        "function slidesSyncFormatToolbar()",
        "selection sync helper exists",
    );
    require_text(
        &canvas,
        "slidesSyncFormatToolbar();",
        "selection changes sync the toolbar",
    );
    require_text(
        &canvas,
        "el.style.outline = \"none\";",
        "deselect clears element outlines",
    );

    let mut world = FormatWorld::new();

    // 1. Mouse on a selection: one click, one write, one undo entry, bold mark.
    world.select_element("el_1");
    assert!(!world.bold_pressed, "selection starts unpressed");
    assert_eq!(world.requests.len(), 0, "selecting an element writes nothing");
    world.click_bold();
    assert_eq!(world.requests.len(), 1, "Bold on sends exactly one request");
    assert_one_request(&world, "font_weight", "bold", "Bold on");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_weight.as_str()),
        Some("bold"),
        "Bold on marks the element"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-weight:\s*bold",
        "resulting markup carries font-weight:bold",
    );
    assert!(world.bold_pressed, "Bold on reports pressed");
    assert!(!world.italic_pressed, "Italic stays unpressed");
    assert_eq!(
        world.undo_entries.len(),
        1,
        "Bold on records one undo entry"
    );
    assert_eq!(
        world.undo_entries[0]
            .before
            .get("font_weight")
            .map(String::as_str),
        Some("normal")
    );
    assert_eq!(
        world.undo_entries[0]
            .after
            .get("font_weight")
            .map(String::as_str),
        Some("bold"),
        "undo entry holds the real before/after"
    );

    // 2. Keyboard off: one Ctrl+B, one write, weight returns to normal.
    assert!(world.keydown("b"), "Ctrl+B is handled");
    assert_eq!(world.requests.len(), 2, "Bold off sends exactly one request");
    assert_one_request(&world, "font_weight", "normal", "Bold off");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_weight.as_str()),
        Some("normal"),
        "Bold off restores normal weight"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-weight:\s*normal",
        "resulting markup carries font-weight:normal",
    );
    assert!(!world.bold_pressed, "Bold off reports unpressed");
    assert_eq!(
        world.undo_entries.len(),
        2,
        "Bold off records one undo entry"
    );
    assert_eq!(
        world.undo_entries[1]
            .before
            .get("font_weight")
            .map(String::as_str),
        Some("bold")
    );
    assert_eq!(
        world.undo_entries[1]
            .after
            .get("font_weight")
            .map(String::as_str),
        Some("normal"),
        "off entry goes bold -> normal"
    );
    assert!(
        world.activity_edit == 2 && world.activity_snapshot == 2,
        "one activity record per click"
    );

    // 3. Pressed state follows the element, not the last click.
    world.set_font_weight("el_2", "bold");
    world.select_element("el_2");
    assert!(world.bold_pressed, "a bold element selects as pressed");
    world.select_element("el_1");
    assert!(!world.bold_pressed, "a cleared element selects as unpressed");
    world.deselect_all();
    assert!(
        !world.bold_pressed && !world.italic_pressed,
        "deselecting clears both pressed states"
    );

    // 4. Collapsed caret inside the text box: one click, one write, per toggle.
    world.set_caret_owner("el_1");
    let before_caret = world.requests.len();
    world.click_italic();
    assert_eq!(
        world.requests.len(),
        before_caret + 1,
        "caret: Italic on sends one request"
    );
    assert_one_request(&world, "font_style", "italic", "caret Italic on");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_style.as_str()),
        Some("italic"),
        "caret: Italic marks the element owning the caret"
    );
    assert!(world.italic_pressed, "caret: Italic reports pressed");
    world.click_italic();
    assert_eq!(
        world.requests.len(),
        before_caret + 2,
        "caret: Italic off sends one request"
    );
    assert_one_request(&world, "font_style", "normal", "caret Italic off");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_style.as_str()),
        Some("normal"),
        "caret: Italic off restores normal style"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-style:\s*normal",
        "caret: resulting markup carries font-style:normal",
    );
    assert!(!world.italic_pressed, "caret: Italic off reports unpressed");
    assert_eq!(
        world.undo_entries.len(),
        4,
        "caret: one undo entry per activation"
    );
    assert!(!world.bold_pressed, "caret: Bold stays unpressed");
    assert_eq!(
        world.element("el_2").map(|el| el.style.font_weight.as_str()),
        Some("bold"),
        "caret: other elements are untouched"
    );

    // No update ever carried both the on and the off value.
    for (index, request) in world.requests.iter().enumerate() {
        assert_eq!(
            request.style.len(),
            1,
            "request {index} is a single coherent change"
        );
    }
}
