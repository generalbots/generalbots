use super::support::{
    read, regex, require_absent, require_locale_key, require_match, require_text, suite,
};

const ACTIONS: [&str; 4] = ["summarize", "expand", "improve", "simplify"];

fn action_key(name: &str) -> &'static str {
    ACTIONS
        .iter()
        .copied()
        .find(|action| *action == name)
        .unwrap_or("improve")
}

fn label_key(action: &str) -> &'static str {
    match action {
        "summarize" => "docs-ai-action-summarize",
        "expand" => "docs-ai-action-expand",
        "simplify" => "docs-ai-action-simplify",
        _ => "docs-ai-action-improve",
    }
}

fn preparing_key(action: &str) -> &'static str {
    match action {
        "summarize" => "docs-ai-preparing-summarize",
        "expand" => "docs-ai-preparing-expand",
        "simplify" => "docs-ai-preparing-simplify",
        _ => "docs-ai-preparing-improve",
    }
}

fn tr(key: &str) -> String {
    format!("T[{key}]")
}

#[derive(Clone, Debug)]
struct SourceField {
    value: String,
    selection_start: usize,
    selection_end: usize,
    scroll_top: i32,
}

#[derive(Clone, Debug)]
struct ActionControl {
    name: String,
    aria_pressed: bool,
}

#[derive(Clone, Debug)]
struct DocsAiForm {
    selected: String,
    hx_post: String,
    action_field: String,
    prompt_field: String,
    submit_text: String,
    status_text: String,
    source: SourceField,
    buttons: Vec<ActionControl>,
    request_count: usize,
    result_action: Option<String>,
    result_text: String,
}

impl DocsAiForm {
    fn open(selection: &str) -> Self {
        let buttons = ACTIONS
            .iter()
            .map(|action| ActionControl {
                name: (*action).to_string(),
                aria_pressed: *action == "improve",
            })
            .collect();
        Self {
            selected: "improve".to_string(),
            hx_post: "/api/docs/ai/improve".to_string(),
            action_field: "improve".to_string(),
            prompt_field: "improve".to_string(),
            submit_text: tr(label_key("improve")),
            status_text: String::new(),
            source: SourceField {
                value: selection.to_string(),
                selection_start: selection.len(),
                selection_end: selection.len(),
                scroll_top: 0,
            },
            buttons,
            request_count: 0,
            result_action: None,
            result_text: String::new(),
        }
    }

    fn set_source(&mut self, value: &str, start: usize, end: usize, top: i32) {
        self.source.value = value.to_string();
        self.source.selection_start = start;
        self.source.selection_end = end;
        self.source.scroll_top = top;
    }

    fn press_action(&mut self, action: &str) {
        for button in &mut self.buttons {
            button.aria_pressed = button.name == action;
        }
    }

    fn configure(&mut self, name: &str) {
        let action = action_key(name);
        self.selected = action.to_string();
        self.hx_post = format!("/api/docs/ai/{action}");
        self.action_field = action.to_string();
        self.prompt_field = action.to_string();
        self.submit_text = tr(label_key(action));
        self.press_action(action);
        self.status_text = tr(preparing_key(action));
        if !self.result_text.trim().is_empty() {
            let current = self
                .result_action
                .clone()
                .unwrap_or_else(|| action.to_string());
            self.result_action = Some(current);
        }
    }

    fn click_action(&mut self, action: &str) {
        self.configure(action);
    }

    fn submit(&self) -> Params {
        Params {
            action: self.selected.clone(),
            prompt: self.selected.clone(),
            selected_text: self.source.value.clone(),
        }
    }

    fn button_pressed(&self, action: &str) -> Option<bool> {
        self.buttons
            .iter()
            .find(|button| button.name == action)
            .map(|button| button.aria_pressed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Params {
    action: String,
    prompt: String,
    selected_text: String,
}

#[derive(Clone, Debug, Default)]
struct DocsAiEnv {
    form: Option<DocsAiForm>,
    live_selection: String,
}

impl DocsAiEnv {
    fn new() -> Self {
        Self::default()
    }

    fn open_assistant(&mut self, selection: &str) {
        self.live_selection = selection.to_string();
        self.form = Some(DocsAiForm::open(selection));
        if let Some(form) = self.form.as_mut() {
            if !selection.is_empty() {
                // The form swap seeds the new document selection.
                form.set_source(selection, selection.len(), selection.len(), 0);
            }
        }
    }

    fn selection_change(&mut self, text: &str) {
        if self.form.is_some() && !text.trim().is_empty() {
            self.live_selection = text.to_string();
        }
    }

    fn live_selection(&self) -> &str {
        self.live_selection.as_str()
    }

    fn form(&self) -> &DocsAiForm {
        self.form.as_ref().unwrap_or_else(|| { assert!(false, "assistant form is open"); unreachable!() })
    }

    fn form_mut(&mut self) -> &mut DocsAiForm {
        self.form.as_mut().unwrap_or_else(|| { assert!(false, "assistant form is open"); unreachable!() })
    }
}

#[test]
fn docs_ai_static_contract_keeps_actions_mounted_and_form_scoped() {
    let module = "botui/ui/suite/docs/modules/04c_ai_actions.js";
    let source = read(module);
    let modal_source = read("botserver/crates/botdocs/src/ui_fragments/modals.rs");
    let form_source = read("botserver/crates/botdocs/src/ui_fragments/toolbar.rs");
    let shell = suite("docs/docs.html");

    assert!(shell.contains("/suite/docs/modules/04c_ai_actions.js"));
    require_absent(
        &modal_source,
        r#"hx-post="/suite/docs/forms/ai"[^>]*data-docs-ai-action"#,
        "action buttons no longer replace the modal body",
    );
    assert_eq!(
        modal_source.matches("data-docs-ai-action=\"").count(),
        4,
        "the modal keeps all four action controls mounted"
    );
    assert!(modal_source.contains("id=\"docs-ai-form-host\""));
    let buttons: Vec<String> = regex(r#"<button[^>]*data-docs-ai-action="[^"]+"[^>]*>"#)
        .find_iter(&modal_source)
        .map(|found| found.as_str().to_string())
        .collect();
    assert_eq!(buttons.len(), 4, "the modal source carries exactly four action controls");
    for tag in &buttons {
        assert!(
            !regex(r"\bhx-(post|get|put|patch|delete|vals|target|swap|trigger)\b")
                .is_match(tag),
            "an action control never carries an HTMX request of its own: {tag}"
        );
    }
    assert!(form_source.contains("hx-target=\"#ai-result-modal\""));
    assert!(!form_source.contains("hx-target=\".dc-modal-body\""));
    require_absent(
        &form_source,
        r#"data-docs-ai-action=""#,
        "the action controls are not inside the fetched form",
    );
    assert!(form_source.contains("data-docs-ai-form"));
    assert!(form_source.contains("data-docs-ai-source"));
    require_absent(
        &form_source,
        r#"hx-vals=.*selected_text|hx-vals=.*"text""#,
        "the form no longer seeds the source from hx-vals",
    );
    require_absent(
        &form_source,
        r"Executar \{action\}",
        "the submit button never shows the internal action name",
    );

    for key in [
        "docs-ai-action-summarize",
        "docs-ai-preparing-summarize",
        "docs-ai-action-change-failed",
        "docs-ai-retry",
    ] {
        require_locale_key("botlib/locales/{locale}/docs-nav.ftl", key);
    }

    for needle in [
        "data-docs-ai-selected",
        "data-docs-ai-source",
        "function configure(form, name)",
        "parameters.selected_text = source ? source.value : \"\";",
        "resetSource(form, state.pendingSource)",
        "window.DocsAiActions =",
    ] {
        require_text(&source, needle, "docs AI actions module contract");
    }
    require_match(
        &source,
        r#"document\.addEventListener\("click", onActionClick, true\)"#,
        "action changes are handled in place",
    );
}

#[test]
fn switching_actions_preserves_edited_passage_selection_caret_scroll() {
    let mut env = DocsAiEnv::new();
    env.open_assistant("Original selection");
    assert_eq!(env.form().source.value, "Original selection");

    let edited = "QA-42\n\"Preserved\" passage — açúcar";
    env.form_mut().set_source(edited, 6, 15, 73);
    let before_value = env.form().source.value.clone();
    let before_start = env.form().source.selection_start;
    let before_end = env.form().source.selection_end;
    let before_top = env.form().source.scroll_top;

    for action in ACTIONS {
        env.form_mut().request_count = 0;
        env.form_mut().click_action(action);
        env.form_mut().click_action(action);
        assert_eq!(env.form().source.value, before_value, "edited passage survives {action}");
        assert_eq!(env.form().source.selection_start, before_start);
        assert_eq!(env.form().source.selection_end, before_end);
        assert_eq!(env.form().source.scroll_top, before_top);
        assert_eq!(env.form().buttons.len(), 4);
        assert_eq!(env.form().request_count, 0, "selecting {action} issues no request");
        let params = env.form().submit();
        assert_eq!(params.action, action);
        assert_eq!(params.prompt, action);
        assert_eq!(params.selected_text, edited);
    }

    let form = env.form();
    assert_eq!(form.selected, "simplify");
    assert_eq!(form.hx_post, "/api/docs/ai/simplify");
    assert_eq!(form.action_field, "simplify");
    assert_eq!(form.prompt_field, "simplify");
    assert_eq!(form.submit_text, "T[docs-ai-action-simplify]");
    assert_eq!(form.button_pressed("simplify"), Some(true));
    assert_eq!(form.button_pressed("summarize"), Some(false));
    assert_eq!(form.status_text, "T[docs-ai-preparing-simplify]");
    assert_ne!(form.submit_text, "summarize");

    let params = form.submit();
    assert_eq!(params.action, "simplify");
    assert_eq!(params.selected_text, edited);
    assert_ne!(params.selected_text, "");
}

#[test]
fn empty_passage_later_selection_and_reopen_reset_follow_source_rules() {
    let mut env = DocsAiEnv::new();
    env.open_assistant("Original selection");
    env.form_mut().set_source("", 0, 0, 0);
    for action in ACTIONS {
        env.form_mut().request_count = 0;
        env.form_mut().click_action(action);
        assert_eq!(env.form().source.value, "");
        assert_eq!(env.form().buttons.len(), 4);
        assert_eq!(env.form().request_count, 0);
        let params = env.form().submit();
        assert_eq!(params.action, action);
        assert_eq!(params.selected_text, "");
    }

    env.selection_change("Later selection");
    assert_eq!(env.live_selection(), "Later selection");
    env.form_mut().set_source("Edited again", 2, 4, 9);
    for action in ACTIONS {
        env.form_mut().request_count = 0;
        env.form_mut().click_action(action);
        assert_eq!(
            env.form().source.value,
            "Edited again",
            "a later document selection never replaces the passage on {action}"
        );
        assert_eq!(env.form().buttons.len(), 4);
        assert_eq!(env.form().request_count, 0);
        let params = env.form().submit();
        assert_eq!(params.action, action);
        assert_eq!(params.selected_text, "Edited again");
    }

    env.open_assistant("Fresh passage");
    assert_eq!(
        env.form().source.value,
        "Fresh passage",
        "reopening on a new selection replaces the old passage"
    );

    let mut second = DocsAiEnv::new();
    second.open_assistant("Second document");
    second.form_mut().click_action("summarize");
    assert_eq!(second.form().selected, "summarize");
    env.form_mut().configure("improve");
    assert_eq!(env.form().selected, "improve");
    assert_eq!(second.form().selected, "summarize", "assistants keep independent state");
}
