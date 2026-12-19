//! Rust port of botui/ui/suite/tests/3464_3465_selection_chat_test.js.
//!
//! Reimplements the GBSelection contract (normalize/cap/prefill/replace/clear),
//! the shell context-menu handoff and the Chat composer event flow. The shipped
//! selection-context.js, simple-context-menu.js and chat-selection-context.js
//! sources are also checked for the same public hooks.

use super::common::regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) app: String,
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) title: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SelectionInput {
    pub(super) app: Option<String>,
    pub(super) id: Option<String>,
    pub(super) kind: Option<String>,
    pub(super) title: Option<String>,
}

pub(super) fn clean_text(value: Option<&str>, max: usize) -> String {
    let raw = value.unwrap_or("");
    let controls = regex(r"[\x00-\x1F\x7F]+");
    let spaced = controls.replace_all(raw, " ");
    let whitespace = regex(r"\s+");
    let mut out = whitespace.replace_all(spaced.as_ref(), " ").trim().to_string();
    if max > 0 && out.chars().count() > max {
        let trimmed: String = out.chars().take(max - 1).collect();
        out = format!("{}…", trimmed.trim_end());
    }
    out
}

pub(super) fn normalize(input: &SelectionInput) -> Option<Selection> {
    let mut app = clean_text(input.app.as_deref(), 48).to_lowercase();
    if app.is_empty() {
        app = "desktop".to_string();
    }
    let mut kind = clean_text(input.kind.as_deref(), 48);
    if kind.is_empty() {
        kind = "item".to_string();
    }
    let mut title = clean_text(input.title.as_deref(), 200);
    let mut id = clean_text(input.id.as_deref(), 200);
    if title.is_empty() && id.is_empty() {
        return None;
    }
    if title.is_empty() {
        title = id.clone();
    }
    if id.is_empty() {
        id = format!("{app}:{kind}:{title}");
    }
    Some(Selection { app, id, kind, title })
}

pub(super) fn app_label(app: &str) -> String {
    if app == "calendar" {
        return "Calendar".to_string();
    }
    let mut chars = app.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

pub(super) fn prefill_line(selection: &Selection) -> String {
    format!(
        "[Context: {} · {} · {} · #{}]",
        app_label(&selection.app),
        selection.kind,
        selection.title,
        selection.id
    )
}

pub(super) fn replace_prefill(draft: &str, previous_line: &str, next_line: &str) -> String {
    let value = draft;
    let line = next_line;
    if line.is_empty() {
        return value.to_string();
    }
    if value.contains(line) {
        return value.to_string();
    }
    if !previous_line.is_empty() {
        if let Some(at) = value.find(previous_line) {
            let mut out = String::new();
            out.push_str(&value[..at]);
            out.push_str(line);
            out.push_str(&value[at + previous_line.len()..]);
            return out;
        }
    }
    if !value.is_empty() {
        format!("{line}\n{value}")
    } else {
        format!("{line}\n")
    }
}

pub(super) fn clear_prefill(draft: &str, line: &str) -> String {
    let value = draft;
    if line.is_empty() {
        return value.to_string();
    }
    let mut out = value.to_string();
    while let Some(at) = out.find(line) {
        let mut end = at + line.len();
        if out.get(end..).map(|rest| rest.starts_with('\n')).unwrap_or(false) {
            end += 1;
        }
        out.replace_range(at..end, "");
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MenuItem {
    Separator,
    Action { label: String },
}

pub(super) struct Shell {
    pub(super) active: Option<Selection>,
    pub(super) pill_visible: bool,
    pub(super) storage_writes: usize,
    pub(super) opened_windows: usize,
    pub(super) send_message_calls: usize,
    pub(super) menu_visible: bool,
    pub(super) menu_items: Vec<MenuItem>,
    pub(super) menu_selection: Option<Selection>,
}

impl Shell {
    pub(super) fn new() -> Self {
        Self {
            active: None,
            pill_visible: false,
            storage_writes: 0,
            opened_windows: 0,
            send_message_calls: 0,
            menu_visible: false,
            menu_items: Vec::new(),
            menu_selection: None,
        }
    }

    pub(super) fn snapshot(&self) -> Option<Selection> {
        self.active.clone()
    }

    pub(super) fn set(&mut self, input: &SelectionInput, pill: bool) -> Option<Selection> {
        let next = normalize(input)?;
        let changed = self.active.as_ref() != Some(&next);
        self.active = Some(next.clone());
        if pill {
            self.pill_visible = true;
        }
        if changed {
            // Emitting the shell event never auto-sends or navigates by itself.
        }
        Some(next)
    }

    pub(super) fn handoff(&mut self, input: &SelectionInput) -> Option<Selection> {
        let selection = self.set(input, false)?;
        self.open_chat();
        self.pill_visible = false;
        Some(selection)
    }

    pub(super) fn open_chat(&mut self) {
        self.opened_windows += 1;
    }

    pub(super) fn clear(&mut self) {
        self.active = None;
        self.pill_visible = false;
    }

    pub(super) fn open_context_menu(&mut self, target: &SelectionInput) -> bool {
        let candidate = normalize(target);
        self.menu_visible = true;
        self.menu_items.clear();
        self.menu_selection = candidate.clone();
        if let Some(selection) = candidate {
            self.menu_selection = Some(selection);
            self.menu_items.push(MenuItem::Action { label: "Ask Chat about this".to_string() });
            self.menu_items.push(MenuItem::Separator);
        } else {
            self.menu_selection = None;
        }
        for label in [
            "Cut",
            "Copy",
            "Paste",
            "Select all",
            "Search DuckDuckGo",
            "Wikipedia definition",
        ] {
            self.menu_items.push(MenuItem::Action { label: label.to_string() });
        }
        true
    }

    pub(super) fn click_first_menu_item(&mut self) {
        if let Some(selection) = self.menu_selection.clone() {
            let input = SelectionInput {
                app: Some(selection.app),
                id: Some(selection.id),
                kind: Some(selection.kind),
                title: Some(selection.title),
            };
            let _ = self.handoff(&input);
        }
        self.menu_visible = false;
    }
}

#[derive(Clone, Debug)]
pub(super) struct Chip {
    pub(super) id: String,
    pub(super) hidden: bool,
    pub(super) remove_class: String,
    pub(super) announce: String,
}

pub(super) struct Chat {
    pub(super) app_mounted: bool,
    pub(super) input_value: String,
    pub(super) prefill: String,
    pub(super) active: Option<Selection>,
    pub(super) consuming: bool,
    pub(super) send_message_calls: usize,
    pub(super) chip: Option<Chip>,
}

impl Chat {
    pub(super) fn new(draft: &str) -> Self {
        Self {
            app_mounted: true,
            input_value: draft.to_string(),
            prefill: String::new(),
            active: None,
            consuming: false,
            send_message_calls: 0,
            chip: None,
        }
    }

    pub(super) fn apply(&mut self, input: Option<&SelectionInput>) {
        let selection = input.and_then(normalize);
        let previous = self.input_value.clone();
        let line = selection.as_ref().map(prefill_line).unwrap_or_default();
        let next = if selection.is_some() {
            replace_prefill(&previous, &self.prefill, &line)
        } else if !self.prefill.is_empty() {
            clear_prefill(&previous, &self.prefill)
        } else {
            previous.clone()
        };
        if next != previous {
            self.input_value = next;
        }
        self.prefill = if selection.is_some() { line } else { String::new() };
        self.active = selection.clone();
        if self.chip.is_none() {
            self.chip = Some(Chip {
                id: "chatSelectionContext".to_string(),
                hidden: true,
                remove_class: "chat-selection-remove".to_string(),
                announce: String::new(),
            });
        }
        if let Some(chip) = self.chip.as_mut() {
            chip.hidden = selection.is_none();
            chip.announce = match &selection {
                Some(sel) => format!("Context added: {}. Your draft was kept.", sel.title),
                None => "Context removed.".to_string(),
            };
        }
    }

    pub(super) fn selection_set(&mut self, input: &SelectionInput) {
        if self.consuming {
            return;
        }
        self.apply(Some(input));
    }

    pub(super) fn fire_gb_selection(&mut self, input: &SelectionInput) {
        if self.consuming {
            return;
        }
        self.apply(Some(input));
    }

    pub(super) fn clear_selection(&mut self) {
        self.active = None;
        self.apply(None);
    }

    pub(super) fn fire_message_sent(&mut self) {
        if self.prefill.is_empty() {
            return;
        }
        let prefill = self.prefill.clone();
        self.input_value = clear_prefill(&self.input_value, &prefill);
        self.prefill.clear();
        if let Some(chip) = self.chip.as_mut() {
            chip.hidden = true;
            chip.announce.clear();
        }
        self.consuming = true;
        self.active = None;
        self.consuming = false;
    }

    pub(super) fn click_remove_chip(&mut self) {
        self.clear_selection();
    }
}

