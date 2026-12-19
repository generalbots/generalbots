use super::support::{require_text, suite};

#[derive(Clone)]
struct SelectionRef {
    text: String,
    scope: String,
    note: String,
}

struct RewriteModel {
    value: String,
    selection_start: usize,
    selection_end: usize,
    scroll_top: usize,
    scope: String,
    note: String,
    panel_hidden: bool,
    button_disabled: bool,
    excerpt_box: String,
    chat_context: String,
    chat_updates: Vec<String>,
    chat_attached: bool,
    reference: Option<SelectionRef>,
    saved_range: Option<(usize, usize, usize)>,
}

impl RewriteModel {
    fn new() -> Self {
        Self {
            value: String::new(),
            selection_start: 0,
            selection_end: 0,
            scroll_top: 0,
            scope: "user-a".to_string(),
            note: "note".to_string(),
            panel_hidden: true,
            button_disabled: true,
            excerpt_box: String::new(),
            chat_context: String::new(),
            chat_updates: Vec::new(),
            chat_attached: false,
            reference: None,
            saved_range: None,
        }
    }
    fn selection_excerpt(&self) -> String {
        if self.selection_end <= self.selection_start {
            return String::new();
        }
        let start = self.selection_start.min(self.value.len());
        let end = self.selection_end.min(self.value.len());
        if start >= end {
            return String::new();
        }
        match self.value.get(start..end) {
            Some(text) => text.to_string(),
            None => String::new(),
        }
    }
    fn context_line(text: &str) -> String {
        let preview = if text.chars().count() > 400 {
            let truncated: String = text.chars().take(400).collect();
            format!("{truncated}…")
        } else {
            text.to_string()
        };
        format!("Selection: {preview}")
    }
    fn open(&mut self) {
        let text = self.selection_excerpt();
        if text.is_empty() {
            return;
        }
        self.saved_range = Some((self.selection_start, self.selection_end, self.scroll_top));
        self.reference = Some(SelectionRef {
            text: text.clone(),
            scope: self.scope.clone(),
            note: self.note.clone(),
        });
        let context = Self::context_line(&text);
        self.excerpt_box = context.clone();
        self.panel_hidden = false;
        if !self.chat_attached {
            self.chat_attached = true;
            self.chat_context = context;
        } else {
            self.chat_context = context;
        }
    }
    fn allowed(&self) -> bool {
        match &self.reference {
            None => false,
            Some(reference) => {
                self.scope == reference.scope
                    && self.note == reference.note
                    && self.selection_excerpt() == reference.text
            }
        }
    }
    fn update_selection(&mut self) {
        self.button_disabled = self.selection_excerpt().is_empty();
        if !self.chat_attached {
            return;
        }
        let reference = match &self.reference {
            Some(value) => value.clone(),
            None => return,
        };
        let same = self.selection_excerpt() == reference.text;
        let context = if same {
            Self::context_line(&reference.text)
        } else {
            String::new()
        };
        self.chat_updates.push(context.clone());
        self.chat_context = context;
        self.excerpt_box = if same {
            Self::context_line(&reference.text)
        } else {
            "This selection is no longer available. Choose it again to ask about it.".to_string()
        };
    }
    fn close(&mut self, restore: bool) {
        self.panel_hidden = true;
        self.reference = None;
        if restore {
            if let Some(range) = self.saved_range {
                let length = self.value.len();
                self.selection_start = range.0.min(length);
                self.selection_end = range.1.min(length);
                self.scroll_top = range.2.min(length);
            }
        }
        self.saved_range = None;
    }
}

#[test]
fn notepad_3540_rewrite_shares_only_reviewed_excerpt_through_handoff() {
    let mut model = RewriteModel::new();
    model.value = "hello world".to_string();
    model.selection_start = 0;
    model.selection_end = 5;
    model.scroll_top = 3;
    model.open();
    assert!(model.chat_attached, "the shared handoff must receive a recheck callback");
    assert_eq!(
        model.chat_context, "Selection: hello",
        "only the reviewed excerpt should be shared"
    );
    assert!(!model.panel_hidden, "the chip and editable question should be visible");
    assert!(model.allowed(), "the unchanged selection should still be allowed");
    model.selection_end = 11;
    model.selection_start = 6;
    model.update_selection();
    assert!(
        !model.allowed(),
        "changing the selection must invalidate the reviewed excerpt"
    );
    let last_update = match model.chat_updates.last() {
        Some(value) => value.clone(),
        None => String::new(),
    };
    assert_eq!(
        last_update,
        "",
        "the chip should drop the context when the selection changes"
    );
    model.selection_start = 0;
    model.selection_end = 5;
    model.scope = "user-b".to_string();
    assert!(
        !model.allowed(),
        "a scope change must invalidate the reviewed excerpt"
    );
    model.scope = "user-a".to_string();
    model.close(true);
    assert_eq!(
        (
            model.selection_start,
            model.selection_end,
            model.scroll_top
        ),
        (0, 5, 3),
        "closing the Chat panel should return the caret and scroll"
    );
    let src = suite("notepad/modules/25_rewrite.js");
    require_text(&src, "function chatAllowed()", "recheck callback");
    require_text(&src, "if (scopeOf() !== ref.scope || noteOf() !== ref.note) return { allowed: false };", "scope guard");
    require_text(&src, "if (selectionExcerpt() !== ref.text) return { allowed: false };", "selection guard");
    require_text(&src, "context: contextLine(text),", "reviewed excerpt context");
}
