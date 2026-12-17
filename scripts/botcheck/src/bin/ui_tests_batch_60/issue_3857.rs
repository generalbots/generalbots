use super::support::{require_locale_key, require_text, suite};
use std::collections::BTreeMap;

const DRAFT_KEY: &str = "gb-chat-draft:bot:default";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sender {
    Bot,
    User,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    EditButton,
    Editor,
    None,
}

#[derive(Clone, Debug)]
struct MessageEditModel {
    sender: Sender,
    message_text: String,
    original_content: Option<String>,
    composer: String,
    storage: BTreeMap<String, String>,
    focus: Focus,
    host_hidden: bool,
    editor_open: bool,
    editor_value: String,
    edit_state: bool,
    edited_answer: bool,
    original_message_text: String,
    host_was_hidden: bool,
    had_dataset: bool,
    status_visible: bool,
    status_role: String,
}

impl MessageEditModel {
    fn setup(sender: Sender, text: &str, draft: &str) -> Self {
        let mut storage = BTreeMap::new();
        if !draft.is_empty() {
            storage.insert(DRAFT_KEY.to_string(), draft.to_string());
        }
        let mut model = Self {
            sender,
            message_text: text.to_string(),
            original_content: Some(text.to_string()),
            composer: draft.to_string(),
            storage,
            focus: Focus::None,
            host_hidden: false,
            editor_open: false,
            editor_value: String::new(),
            edit_state: false,
            edited_answer: false,
            original_message_text: text.to_string(),
            host_was_hidden: false,
            had_dataset: true,
            status_visible: false,
            status_role: String::new(),
        };
        model.save_draft();
        model
    }

    fn save_draft(&mut self) {
        if !self.composer.trim().is_empty() {
            self.storage
                .insert(DRAFT_KEY.to_string(), self.composer.clone());
        } else {
            self.storage.remove(DRAFT_KEY);
        }
    }

    fn click_edit(&mut self) -> bool {
        if self.edit_state {
            self.focus = Focus::Editor;
            return true;
        }
        let original = match &self.original_content {
            Some(value) if !value.trim().is_empty() => value.clone(),
            _ if !self.message_text.trim().is_empty() => self.message_text.clone(),
            _ => return false,
        };
        self.host_was_hidden = self.host_hidden;
        self.had_dataset = self.original_content.is_some();
        self.original_message_text = self.message_text.clone();
        self.original_content = Some(original.clone());
        self.editor_value = original;
        self.editor_open = true;
        self.edit_state = true;
        self.host_hidden = true;
        self.status_visible = false;
        self.focus = Focus::Editor;
        true
    }

    fn save(&mut self) {
        if self.editor_value.trim().is_empty() {
            self.focus = Focus::Editor;
            return;
        }
        let value = self.editor_value.clone();
        self.editor_open = false;
        self.edit_state = false;
        self.original_content = Some(value.clone());
        self.host_hidden = self.host_was_hidden;
        self.message_text = value;
        self.edited_answer = self.sender == Sender::Bot;
        self.status_visible = true;
        self.status_role = "status".to_string();
        self.focus = Focus::EditButton;
    }

    fn undo(&mut self) {
        if !self.status_visible {
            return;
        }
        self.message_text = self.original_message_text.clone();
        if self.had_dataset {
            self.original_content = Some(self.original_message_text.clone());
        } else {
            self.original_content = None;
        }
        self.edited_answer = false;
        self.status_visible = false;
        self.status_role.clear();
        self.focus = Focus::EditButton;
    }

    fn escape(&mut self) -> bool {
        if !self.editor_open {
            return false;
        }
        self.editor_open = false;
        self.edit_state = false;
        self.host_hidden = self.host_was_hidden;
        self.focus = Focus::EditButton;
        true
    }

    fn draft(&self) -> Option<&str> {
        self.storage.get(DRAFT_KEY).map(String::as_str)
    }
}

#[test]
fn chat_page_loads_the_editor_and_locale_strings_exist() {
    let html = suite("partials/chat.html");
    let helper_at = html
        .find("50_message_a_helpers.js")
        .unwrap_or_else(|| { assert!(false, "chat page loads the action bar helpers"); unreachable!() });
    let editor_at = html
        .find("/suite/chat/messages/51_message_edit.js")
        .unwrap_or_else(|| { assert!(false, "chat page loads the in-place editor module"); unreachable!() });
    assert!(
        helper_at < editor_at,
        "editor must load after the action bar helpers"
    );

    for key in [
        "chat-edit-answer",
        "chat-edit-save",
        "chat-edit-cancel",
        "chat-edit-saved",
        "chat-edit-undo",
    ] {
        require_locale_key("botlib/locales/{locale}/ui-chat.ftl", key);
    }
}

#[test]
fn edit_action_delegates_to_editor_without_touching_the_composer() {
    let helper = suite("chat/messages/50_message_a_helpers.js");
    let start = helper
        .find("makeBtn(\"edit\"")
        .unwrap_or_else(|| { assert!(false, "edit action exists in the action bar"); unreachable!() });
    let end = helper[start..]
        .find("makeBtn(\"regenerate\"")
        .map(|offset| start + offset)
        .unwrap_or_else(|| { assert!(false, "regenerate action follows edit"); unreachable!() });
    let block = &helper[start..end];
    require_text(
        block,
        "GBChatMessageEdit.open",
        "Edit delegates to the message editor",
    );
    assert!(
        !regex::Regex::new(r"input\.value\s*=")
            .unwrap_or_else(|error| { assert!(false, "regex: {error:?}"); unreachable!() })
            .is_match(block),
        "Edit must not assign #messageInput.value"
    );
    assert!(
        !regex::Regex::new(r#"dispatchEvent\(new Event\("input""#)
            .unwrap_or_else(|error| { assert!(false, "regex: {error:?}"); unreachable!() })
            .is_match(block),
        "Edit must not dispatch input"
    );

    let editor = suite("chat/messages/51_message_edit.js");
    for needle in [
        "gb-message-editor-input",
        "gb-message-editor-save",
        "gb-message-edit-status",
        "gb-message-edit-undo",
        "gb-edited-answer",
        "chat-edit-saved",
        "chat-edit-undo",
    ] {
        require_text(&editor, needle, "in-place editor source contract");
    }
}

#[test]
fn bot_answer_edit_keeps_composer_draft_and_restores_on_escape() {
    let mut bot = MessageEditModel::setup(Sender::Bot, "Resumo.", "Rascunho 42");

    assert!(bot.click_edit(), "Edit opens a local buffer");
    assert_eq!(bot.composer, "Rascunho 42", "clicking Edit keeps the typed question");
    bot.save_draft();
    assert_eq!(bot.draft(), Some("Rascunho 42"), "clicking Edit keeps the saved draft");
    assert_eq!(bot.editor_value, "Resumo.", "editor opens with the original text");
    assert_eq!(bot.focus, Focus::Editor, "editor takes focus");
    assert!(bot.host_hidden, "original answer is hidden while editing");
    assert_eq!(
        bot.original_content.as_deref(),
        Some("Resumo."),
        "dataset keeps the original content"
    );

    bot.editor_value = "Não salvar".to_string();
    assert!(bot.escape(), "Escape handles the buffer");
    assert!(!bot.editor_open, "Escape closes the editor");
    assert_eq!(bot.message_text, "Resumo.");
    assert_eq!(bot.original_content.as_deref(), Some("Resumo."));
    assert_eq!(bot.composer, "Rascunho 42");
    assert_eq!(bot.draft(), Some("Rascunho 42"));
    assert_eq!(bot.focus, Focus::EditButton);
}

#[test]
fn bot_answer_save_replaces_only_the_message_and_undo_restores_it() {
    let mut bot = MessageEditModel::setup(Sender::Bot, "Resumo.", "Rascunho 42");
    assert!(bot.click_edit());
    bot.editor_value = "Resumo revisado.".to_string();
    bot.save();

    assert_eq!(
        bot.original_content.as_deref(),
        Some("Resumo revisado."),
        "Save updates dataset.originalContent"
    );
    assert_eq!(bot.message_text, "Resumo revisado.", "visible answer updated");
    assert!(!bot.editor_open, "editor closes after Save");
    assert!(!bot.host_hidden, "original host is visible again");
    assert_eq!(bot.focus, Focus::EditButton, "focus returns to Edit");
    assert_eq!(bot.composer, "Rascunho 42");
    bot.save_draft();
    assert_eq!(bot.draft(), Some("Rascunho 42"));

    assert!(bot.status_visible, "Save offers an edit status row");
    assert_eq!(bot.status_role, "status");
    bot.undo();
    assert_eq!(bot.original_content.as_deref(), Some("Resumo."));
    assert_eq!(bot.message_text, "Resumo.");
    assert!(!bot.edited_answer, "Undo removes the edited answer marker");
    assert!(!bot.status_visible, "Undo removes the status row");
    assert_eq!(bot.composer, "Rascunho 42");
    assert_eq!(bot.draft(), Some("Rascunho 42"));
}

#[test]
fn empty_composer_still_edits_in_place() {
    let mut empty = MessageEditModel::setup(Sender::Bot, "Outra resposta.", "");
    assert!(empty.click_edit());
    assert_eq!(empty.composer, "", "composer must stay empty");
    assert_eq!(empty.editor_value, "Outra resposta.");
    assert_eq!(empty.draft(), None);
}

#[test]
fn user_message_edit_updates_only_that_message() {
    let mut user = MessageEditModel::setup(Sender::User, "Pergunta antiga", "Pergunta nova");
    assert!(user.click_edit());
    assert_eq!(user.composer, "Pergunta nova");
    assert_eq!(user.editor_value, "Pergunta antiga");
    user.editor_value = "Pergunta editada".to_string();
    user.save();
    assert_eq!(user.message_text, "Pergunta editada");
    assert_eq!(user.original_content.as_deref(), Some("Pergunta editada"));
    assert_eq!(user.composer, "Pergunta nova");
    user.save_draft();
    assert_eq!(user.draft(), Some("Pergunta nova"));
    assert_eq!(user.focus, Focus::EditButton);
}
