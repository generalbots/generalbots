use super::support::{require_text, suite};

#[derive(Clone, Debug)]
struct Panel {
    id: String,
    name: String,
    question: String,
    context: String,
    visible: bool,
    disabled: bool,
    status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Focus {
    None,
    Body,
    OtherEditor,
    Question(String),
}

struct EntityChatModel {
    panels: Vec<Panel>,
    chat_input: String,
    focus: Focus,
    last_panel: Option<String>,
}

impl EntityChatModel {
    fn build(order: &[&str]) -> Self {
        let panels = order
            .iter()
            .map(|id| {
                let name = match *id {
                    "a" => "Docs",
                    "b" => "Slides",
                    other => other,
                };
                Panel {
                    id: (*id).to_string(),
                    name: name.to_string(),
                    question: format!("Question {name}"),
                    context: format!("{name} selection"),
                    visible: true,
                    disabled: false,
                    status: String::new(),
                }
            })
            .collect();
        Self {
            panels,
            chat_input: String::new(),
            focus: Focus::None,
            last_panel: None,
        }
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.panels.iter().position(|panel| panel.id == id)
    }

    fn focus_question(&mut self, id: &str) {
        self.focus = Focus::Question(id.to_string());
        self.last_panel = Some(id.to_string());
    }

    fn focus_body(&mut self) {
        self.focus = Focus::Body;
    }

    fn focus_other_editor(&mut self) {
        self.focus = Focus::OtherEditor;
    }

    fn point_to_nothing(&mut self) {
        self.focus = Focus::None;
    }

    fn active_value(&self) -> Option<&str> {
        match &self.focus {
            Focus::Question(id) => self
                .index_of(id)
                .map(|index| self.panels[index].question.as_str()),
            _ => None,
        }
    }

    fn hide_panel(&mut self, id: &str) {
        if let Some(index) = self.index_of(id) {
            self.panels[index].visible = false;
        }
    }

    fn remove_chip(&mut self, id: &str) {
        if let Some(index) = self.index_of(id) {
            self.panels[index].disabled = true;
            self.panels[index].status =
                "Context removed — this message will not reference the record.".to_string();
        }
        self.focus_question(id);
    }

    fn set_chat_input(&mut self, value: &str) {
        self.chat_input = value.to_string();
    }

    fn insert_draft(&mut self, text: &str) {
        let previous = self.chat_input.clone();
        if previous.is_empty() {
            self.chat_input = text.to_string();
        } else if previous.contains(text) {
            return;
        } else {
            self.chat_input = format!("{}\n{}", previous.trim_end(), text);
        }
    }

    fn click_ask(&mut self, id: &str) {
        let index = match self.index_of(id) {
            Some(index) => index,
            None => return,
        };
        if self.panels[index].disabled {
            return;
        }
        let draft = self.panels[index].question.trim().to_string();
        if draft.is_empty() {
            self.panels[index].status = "Write a question first.".to_string();
            self.focus_question(id);
            return;
        }
        let name = self.panels[index].name.clone();
        let context = self.panels[index].context.clone();
        let text = if context.is_empty() {
            format!("@app:{name} {draft}")
        } else {
            format!("@app:{name} {draft}\nContext: {context}")
        };
        self.insert_draft(&text);
        self.panels[index].status =
            "Added to Chat as a draft. Nothing is sent from here.".to_string();
    }

    fn press_alt_c(&mut self) -> bool {
        if self.focus == Focus::OtherEditor {
            return false;
        }
        let own = match &self.focus {
            Focus::Question(id) => Some(id.clone()),
            _ => None,
        };
        let mut candidates = Vec::new();
        if let Some(id) = own {
            candidates.push(id);
        }
        if let Some(id) = self.last_panel.clone() {
            candidates.push(id);
        }
        candidates.extend(self.panels.iter().map(|panel| panel.id.clone()));
        let chosen = candidates.into_iter().find(|id| {
            self.index_of(id)
                .map(|index| self.panels[index].visible)
                .unwrap_or(false)
        });
        let id = match chosen {
            Some(id) => id,
            None => return false,
        };
        let index = match self.index_of(&id) {
            Some(index) => index,
            None => return false,
        };
        if self.panels[index].disabled || !self.panels[index].visible {
            return false;
        }
        self.click_ask(&id);
        true
    }

    fn status(&self, id: &str) -> &str {
        self.index_of(id)
            .map(|index| self.panels[index].status.as_str())
            .unwrap_or("")
    }
}

#[test]
fn entity_chat_alt_c_source_uses_focus_then_last_then_visible_order() {
    let source = suite("js/entity-chat.js");
    for needle in [
        "let lastPanel = null;",
        "if (!event.altKey || String(event.key).toLowerCase() !== \"c\") return;",
        "const panel = [own, lastPanel, ...document.querySelectorAll(\".gb-entity-chat-panel\")]",
        "if (!ask || ask.disabled || ask.offsetParent === null) return;",
        "event.preventDefault(); ask.click();",
        "entity-chat-context-removed",
        "entity-chat-handed-off",
    ] {
        require_text(&source, needle, "entity-chat keyboard handoff contract");
    }
    require_text(
        &source,
        "document.addEventListener(\"focus\", event => { const panel = event.target?.closest?.(\".gb-entity-chat-panel\"); if (panel) lastPanel = panel; }, true);",
        "focus history tracks the owning panel",
    );
}

#[test]
fn alt_c_follows_focus_and_only_the_owner_reports_success() {
    let mut fx = EntityChatModel::build(&["a", "b"]);
    fx.focus_question("b");
    assert_eq!(fx.active_value(), Some("Question Slides"));
    assert!(fx.press_alt_c(), "the shortcut is claimed");
    assert!(fx.chat_input.contains("@app:Slides Question Slides"));
    assert!(!fx.chat_input.contains("@app:Docs"));
    assert!(fx.chat_input.contains("Context: Slides selection"));
    assert!(!fx.chat_input.contains("Context: Docs selection"));
    assert!(fx.status("b").to_lowercase().contains("draft"));
    assert_eq!(fx.status("a"), "");

    let mut reverse = EntityChatModel::build(&["b", "a"]);
    reverse.focus_question("a");
    assert!(reverse.press_alt_c());
    assert!(reverse.chat_input.contains("@app:Docs Question Docs"));
    assert!(!reverse.chat_input.contains("@app:Slides"));
    assert!(reverse.chat_input.contains("Context: Docs selection"));
}

#[test]
fn alt_c_falls_back_to_last_focused_then_first_visible_and_skips_hidden() {
    let mut last = EntityChatModel::build(&["a", "b"]);
    last.focus_question("b");
    last.focus_body();
    assert_eq!(last.focus, Focus::Body);
    assert!(last.press_alt_c());
    assert!(last.chat_input.contains("@app:Slides Question Slides"));
    assert!(!last.chat_input.contains("@app:Docs"));

    let mut first = EntityChatModel::build(&["a", "b"]);
    first.point_to_nothing();
    assert!(first.press_alt_c());
    assert!(first.chat_input.contains("@app:Docs Question Docs"));
    assert!(!first.chat_input.contains("@app:Slides"));

    let mut hidden = EntityChatModel::build(&["a", "b"]);
    hidden.hide_panel("a");
    hidden.point_to_nothing();
    assert!(hidden.press_alt_c());
    assert!(hidden.chat_input.contains("@app:Slides Question Slides"));
    assert!(!hidden.chat_input.contains("@app:Docs"));
}

#[test]
fn alt_c_never_falls_through_a_disabled_panel_or_hijacks_an_editor() {
    let mut disabled = EntityChatModel::build(&["a", "b"]);
    disabled.remove_chip("b");
    assert!(disabled.panels[disabled.index_of("b").unwrap_or_else(|| { assert!(false, "b"); unreachable!() })].disabled);
    disabled.focus_question("b");
    assert!(!disabled.press_alt_c(), "nothing was handed to Chat");
    assert_eq!(disabled.chat_input, "");
    assert_eq!(disabled.status("a"), "");
    assert!(disabled.status("b").to_lowercase().contains("removed"));

    let mut editor = EntityChatModel::build(&["a", "b"]);
    editor.focus_other_editor();
    assert!(!editor.press_alt_c(), "the shortcut is not claimed");
    assert_eq!(editor.chat_input, "");
    assert_eq!(editor.status("a"), "");
    assert_eq!(editor.status("b"), "");
}

#[test]
fn alt_c_matches_direct_action_and_keeps_existing_draft() {
    let mut shortcut = EntityChatModel::build(&["a", "b"]);
    shortcut.focus_question("b");
    shortcut.press_alt_c();
    let via_key = shortcut.chat_input.clone();

    let mut direct = EntityChatModel::build(&["a", "b"]);
    direct.click_ask("b");
    assert_eq!(via_key, direct.chat_input);
    assert!(!via_key.contains("Intro"));

    let mut existing = EntityChatModel::build(&["a", "b"]);
    existing.set_chat_input("Intro chat");
    existing.focus_question("b");
    existing.press_alt_c();
    assert!(existing.chat_input.contains("Intro chat"));
    assert!(existing.chat_input.contains("Question Slides"));
    assert!(!existing.chat_input.contains("Question Docs"));
}
