use super::palette_model::{chat_prompt_text, default_catalog, rank, RankOptions};
use super::support::{require_file, require_text, suite};

const ACTION_TEXT: &str = "Execute POST /api/sheet/recalculate and summarize the result.";

fn shipped_contracts() {
    require_file("botui/ui/suite/js/command-palette-chat.js");
    let chat = suite("js/command-palette-chat.js");
    require_text(&chat, "var PREVIEW_ID = \"gb-palette-draft\";", "preview id");
    require_text(&chat, "gb-palette-draft-preview", "proposed prompt preview");
    require_text(&chat, "data-draft-action=\"keep\"", "Keep writing action");
    require_text(&chat, "data-draft-action=\"insert\"", "Insert at cursor action");
    require_text(&chat, "data-draft-action=\"replace\"", "Replace draft action");
    require_text(
        &chat,
        "if (input.value.length) {",
        "existing drafts open a preview",
    );
    require_text(
        &chat,
        "offerPreview(input, text, tr);",
        "existing drafting path opens preview",
    );
    require_text(&chat, "stage(input, text);", "empty composer takes one-shot handoff");
    require_text(
        &chat,
        "snapshot.input.value = snapshot.value.slice(0, snapshot.start) +",
        "insert at cursor splices the prompt without deleting selection",
    );
    require_text(
        &chat,
        "if (action === \"replace\") {\n      snapshot.input.value = text;",
        "only Replace writes the whole draft",
    );
    require_text(
        &chat,
        "if (!currentComposer(snapshot) || snapshot.input.value !== snapshot.value) {",
        "composer is rechecked before an asynchronous choice",
    );
    require_text(
        &chat,
        "The Chat draft changed, so the prompt was not inserted.",
        "stale preview explains the changed draft",
    );
    require_text(
        &chat,
        "emitInput(snapshot.input);",
        "input event is emitted only when applying a choice",
    );
    require_text(
        &chat,
        "function emitInput(input)",
        "input event helper exists",
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Composer,
    Preview,
}

struct Preview {
    prompt: String,
    snapshot_value: String,
    snapshot_start: usize,
    snapshot_end: usize,
    hint: String,
    has_keep: bool,
    has_insert: bool,
    has_replace: bool,
}

struct DraftUi {
    value: String,
    selection_start: usize,
    selection_end: usize,
    focus: Focus,
    input_events: usize,
    preview: Option<Preview>,
}

impl DraftUi {
    fn new() -> Self {
        Self {
            value: String::new(),
            selection_start: 0,
            selection_end: 0,
            focus: Focus::Composer,
            input_events: 0,
            preview: None,
        }
    }

    fn set_draft(&mut self, value: &str, start: usize, end: usize) {
        self.value = value.to_string();
        self.selection_start = start;
        self.selection_end = end;
        self.focus = Focus::Composer;
    }

    fn emit_input(&mut self) {
        self.input_events += 1;
    }

    fn stage(&mut self, text: &str) {
        self.value = text.to_string();
        self.emit_input();
        self.focus = Focus::Composer;
    }

    fn run_action(&mut self, query: &str) {
        let apps = default_catalog();
        let rows = rank(&RankOptions {
            query,
            apps: &apps,
            focused: "",
            app_filter: "",
            local_commands: &[],
        });
        if rows.is_empty() {
            return;
        }
        let Some(command) = rows[0].command.as_ref() else {
            return;
        };
        let text = chat_prompt_text(command);
        if self.value.is_empty() {
            self.stage(&text);
            return;
        }
        self.preview = Some(Preview {
            prompt: text,
            snapshot_value: self.value.clone(),
            snapshot_start: self.selection_start,
            snapshot_end: self.selection_end,
            hint: "Your unsent Chat draft is kept. Choose what to do with this prompt.".into(),
            has_keep: true,
            has_insert: true,
            has_replace: true,
        });
        self.focus = Focus::Preview;
    }

    fn click_action(&mut self, action: &str) {
        let Some(preview) = self.preview.as_ref() else {
            return;
        };
        let snapshot_value = preview.snapshot_value.clone();
        let snapshot_start = preview.snapshot_start;
        let snapshot_end = preview.snapshot_end;
        let prompt = preview.prompt.clone();
        if action == "keep" {
            self.selection_start = snapshot_start;
            self.selection_end = snapshot_end;
            self.focus = Focus::Composer;
            self.preview = None;
            return;
        }
        if action != "insert" && action != "replace" {
            return;
        }
        if self.value != snapshot_value {
            if let Some(current) = self.preview.as_mut() {
                current.hint =
                    "The Chat draft changed, so the prompt was not inserted.".to_string();
            }
            return;
        }
        let caret = if action == "replace" {
            self.value = prompt.clone();
            prompt.len()
        } else {
            let prefix = &snapshot_value[..snapshot_start];
            let suffix = &snapshot_value[snapshot_start..];
            self.value = format!("{prefix}{prompt}{suffix}");
            snapshot_start + prompt.len()
        };
        self.emit_input();
        self.selection_start = caret;
        self.selection_end = caret;
        self.focus = Focus::Composer;
        self.preview = None;
    }
}

#[test]
fn issue_3783_existing_draft_opens_preview_and_keep_writing_preserves_it() {
    shipped_contracts();
    let mut ui = DraftUi::new();
    let original = "keep draft\nsegunda linha";
    ui.set_draft(original, 5, 10);
    ui.run_action("Recalculate");

    assert!(ui.preview.is_some(), "existing draft opens the prompt preview");
    assert_eq!(ui.value, original, "the draft is untouched before a decision");
    assert_eq!(ui.input_events, 0, "no input event is emitted before a decision");
    assert!(ui.focus != Focus::Composer, "focus moves to the preview, not the draft");
    let preview = match ui.preview.as_ref() {
        Some(value) => value,
        None => { assert!(false, "expected preview"); loop {} },
    };
    assert_eq!(preview.prompt, ACTION_TEXT, "the preview names the exact prompt");
    assert!(
        preview.prompt.contains(ACTION_TEXT),
        "the proposed prompt is shown separately"
    );
    assert!(preview.has_keep, "Keep writing is offered");
    assert!(preview.has_insert && preview.has_replace, "all draft actions render");

    ui.click_action("keep");
    assert_eq!(ui.value, original, "Keep writing preserves the draft");
    assert_eq!(ui.input_events, 0, "Keep writing emits no input event");
    assert_eq!(ui.focus, Focus::Composer, "Keep writing returns focus to the composer");
    assert_eq!(
        (ui.selection_start, ui.selection_end),
        (5, 10),
        "Keep writing restores the selection"
    );
    assert!(ui.preview.is_none(), "Keep writing closes the preview");
    assert!(
        !ui.value.contains("Execute POST"),
        "Keep writing never stages the prompt over the draft"
    );
}

#[test]
fn issue_3783_insert_at_cursor_keeps_selected_text_and_replaces_explicitly() {
    shipped_contracts();
    let mut insert = DraftUi::new();
    insert.set_draft("alpha beta", 6, 10);
    insert.run_action("Recalculate");
    assert!(insert.preview.is_some(), "preview opens before an explicit insert");
    insert.click_action("insert");
    assert_ne!(insert.value, "alpha beta", "Insert at cursor stages the approved prompt");
    assert!(
        insert.value.contains(ACTION_TEXT),
        "the inserted prompt is the selected command"
    );
    assert!(
        insert.value.starts_with("alpha "),
        "the text before the cursor is preserved"
    );
    assert!(
        insert.value.ends_with("beta"),
        "the selected text is preserved on insert"
    );
    assert_eq!(insert.input_events, 1, "Insert at cursor emits exactly one input event");
    assert!(insert.preview.is_none(), "Insert at cursor closes the preview");
    assert_eq!(insert.focus, Focus::Composer, "Insert at cursor focuses the composer");
    assert_eq!(
        insert.selection_start,
        6 + ACTION_TEXT.len(),
        "the caret follows the inserted prompt"
    );

    let mut replace = DraftUi::new();
    replace.set_draft("keep draft", 0, 10);
    replace.run_action("Recalculate");
    assert!(replace.preview.is_some(), "preview opens before an explicit replace");
    replace.click_action("replace");
    assert_eq!(replace.value, ACTION_TEXT, "Replace draft replaces only when chosen");
    assert_eq!(replace.input_events, 1, "Replace draft emits exactly one input event");
    assert!(replace.preview.is_none(), "Replace draft closes the preview");
}

#[test]
fn issue_3783_blank_composer_and_stale_choice_are_safe() {
    shipped_contracts();
    let mut blank = DraftUi::new();
    blank.set_draft("", 0, 0);
    blank.run_action("Recalculate");
    assert!(blank.preview.is_none(), "an empty composer needs no preview");
    assert_eq!(blank.value, ACTION_TEXT, "an empty composer receives the prompt");
    assert_eq!(blank.input_events, 1, "normal handoff emits exactly one input event");
    assert_eq!(blank.focus, Focus::Composer, "normal handoff focuses the composer");

    let mut stale = DraftUi::new();
    stale.set_draft("draft one", 0, 9);
    stale.run_action("Recalculate");
    assert!(stale.preview.is_some(), "preview opens for the stale-choice check");
    stale.value = "draft two".to_string();
    stale.click_action("insert");
    assert_eq!(stale.value, "draft two", "a changed composer is never overwritten");
    assert_eq!(stale.input_events, 0, "a stale choice emits no input event");
    assert!(stale.preview.is_some(), "a stale choice leaves the preview visible");
    let hint = stale
        .preview
        .as_ref()
        .map(|preview| preview.hint.as_str())
        .unwrap_or("");
    assert!(
        hint.contains("changed"),
        "the preview explains that the draft changed"
    );
}
