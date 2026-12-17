use super::slides_model::{
    active_slide, normalize_deck, stale_reason, Canvas, SlideElement, SlideSnapshot,
};
use super::support::{has_ftl_key, read, require_absent, require_text, ui_catalog, LOCALES};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Form {
    id: usize,
    snapshot: Option<SlideSnapshot>,
    data_slide_index: Option<i64>,
    prompt: String,
    notes: String,
}

#[derive(Clone, Debug)]
struct Request {
    parameters: BTreeMap<String, Value>,
    snapshot: SlideSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Proposal {
    slide_index: i64,
    presentation_id: String,
    notes: String,
}

struct SlidesEditor {
    deck_id: String,
    canvas: Canvas,
    forms: Vec<Form>,
    result_text: String,
    result_data_ai_result: Option<String>,
    result_data_state: Option<String>,
    proposal: Option<Proposal>,
}

impl SlidesEditor {
    fn new() -> Self {
        Self {
            deck_id: "deck1".to_string(),
            canvas: Canvas::default(),
            forms: Vec::new(),
            result_text: String::new(),
            result_data_ai_result: None,
            result_data_state: None,
            proposal: None,
        }
    }

    fn set_slide(&mut self, index: i64, element_id: &str, title: &str) {
        self.canvas = Canvas {
            index,
            elements: vec![
                SlideElement {
                    id: format!("{element_id}-title"),
                    kind: "title".to_string(),
                    text: title.to_string(),
                },
                SlideElement {
                    id: format!("{element_id}-body"),
                    kind: "text".to_string(),
                    text: format!("Body for {title}"),
                },
                SlideElement {
                    id: format!("{element_id}-chart"),
                    kind: "chart".to_string(),
                    text: "Q1 Sales 42".to_string(),
                },
            ],
        };
    }

    fn open_dialog(&mut self) -> usize {
        let snapshot = match active_slide(&self.canvas, &normalize_deck(&self.deck_id)) {
            Some(snapshot) => snapshot,
            None => { assert!(false, "no active slide"); unreachable!() },
        };
        let id = self.forms.len();
        self.forms.push(Form {
            id,
            data_slide_index: Some(snapshot.index),
            snapshot: Some(snapshot),
            prompt: "Explain Alpha".to_string(),
            notes: "private note".to_string(),
        });
        self.result_text.clear();
        self.result_data_ai_result = None;
        self.result_data_state = None;
        self.proposal = None;
        id
    }

    fn form_data_slide_index(&self, form_id: usize) -> Option<i64> {
        self.forms
            .iter()
            .find(|form| form.id == form_id)
            .and_then(|form| form.data_slide_index)
    }

    fn form_notes(&self, form_id: usize) -> String {
        self.forms
            .iter()
            .find(|form| form.id == form_id)
            .map(|form| form.notes.clone())
            .unwrap_or_default()
    }

    fn submit(&mut self, form_id: usize, overrides: &[(&str, Value)]) -> Request {
        let form = match self.forms.iter().find(|form| form.id == form_id) {
            Some(form) => form.clone(),
            None => { assert!(false, "missing form {form_id}"); unreachable!() },
        };
        let mut parameters: BTreeMap<String, Value> = BTreeMap::new();
        parameters.insert("presentation_id".to_string(), json!("deck1"));
        parameters.insert("prompt".to_string(), json!("Explain Alpha"));
        parameters.insert("current_slide".to_string(), json!(2));
        for (key, value) in overrides {
            parameters.insert((*key).to_string(), value.clone());
        }
        let snapshot = match form.snapshot.clone() {
            Some(snapshot) => snapshot,
            None => match active_slide(&self.canvas, &normalize_deck(&self.deck_id)) {
                Some(snapshot) => snapshot,
                None => { assert!(false, "no active slide for direct form"); unreachable!() },
            },
        };
        if let Some(message) = stale_reason(&self.deck_id, &self.canvas, &snapshot) {
            self.result_text = message;
            self.result_data_state = Some("error".to_string());
            self.proposal = None;
            return Request {
                parameters,
                snapshot,
            };
        }
        if !snapshot.deck_id.is_empty() {
            parameters.insert("presentation_id".to_string(), json!(snapshot.deck_id.clone()));
        }
        parameters.insert("slide_index".to_string(), json!(snapshot.index));
        if snapshot.title.is_empty() {
            parameters.remove("slide_title");
        } else {
            parameters.insert("slide_title".to_string(), json!(snapshot.title.clone()));
        }
        if snapshot.content.is_empty() {
            parameters.remove("slide_content");
        } else {
            parameters.insert("slide_content".to_string(), json!(snapshot.content.clone()));
        }
        parameters.remove("current_slide");
        parameters.remove("slide");
        parameters.remove("slide_text");
        Request {
            parameters,
            snapshot,
        }
    }

    fn respond(&mut self, request: &Request, payload: &Value) -> String {
        if let Some(message) = stale_reason(&self.deck_id, &self.canvas, &request.snapshot) {
            self.result_text = message.clone();
            self.result_data_ai_result = Some("stale".to_string());
            self.result_data_state = Some("error".to_string());
            self.proposal = None;
            return message;
        }
        let response_text = payload
            .get("response")
            .and_then(Value::as_str)
            .or_else(|| payload.get("result").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        self.result_text = response_text;
        self.result_data_ai_result = Some("1".to_string());
        let action = payload.get("action").and_then(Value::as_str);
        let notes = payload
            .get("data")
            .and_then(|data| data.get("notes"))
            .and_then(Value::as_str)
            .filter(|notes| !notes.trim().is_empty());
        self.proposal = if action == Some("slides.slide.notes") && notes.is_some() {
            Some(Proposal {
                slide_index: request.snapshot.index,
                presentation_id: request.snapshot.deck_id.clone(),
                notes: notes.unwrap_or("").to_string(),
            })
        } else {
            None
        };
        self.result_text.clone()
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[test]
fn slides_request_sources_use_slide_index_and_locale_keys() {
    let module = read("botui/ui/suite/slides/modules/04b_ai_request.js");
    let shell = read("botui/ui/suite/slides/slides.html");
    let form_source = read("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
    let modal_source = read("botserver/crates/botslides/src/ui_fragments/modals.rs");
    require_text(&module, "parameters.slide_index = snapshot.index;", "builder emits contract field slide_index");
    require_text(&module, "delete parameters.current_slide;", "builder removes shell alias");
    require_text(&module, "delete parameters.slide;", "builder removes slide alias");
    require_text(&module, "delete parameters.slide_text;", "builder removes slide_text alias");
    require_text(&module, "staleMessage()", "stale message helper");
    require_absent(&module, r"localStorage|sessionStorage", "builder stores no slide context");
    require_text(&shell, "/suite/slides/modules/04b_ai_request.js", "shell loads request builder");
    require_text(&form_source, "slide_index(&payload)", "AI form binds slide index at open");
    require_text(&form_source, "data-slide-index", "AI form carries bound index for stale check");
    require_text(&modal_source, "super::slide_index(&payload)", "AI modal forwards slide index");
    let result_module = read("botui/ui/suite/slides/modules/04b_ai_result.js");
    require_text(&result_module, "card.setAttribute(\"data-slide-index\", String(proposal.slideIndex));", "notes proposal binds slide");
    require_text(&result_module, "card.setAttribute(\"data-presentation-id\", proposal.deckId);", "notes proposal binds deck");
    require_text(&result_module, "data.action !== \"slides.slide.notes\"", "notes proposal only for notes action");
    let events = read("botui/ui/suite/slides/modules/04_events.js");
    require_text(&events, "window.SlidesAI.rejectResult(snapshot, target)", "events rejects stale result");
    for locale in LOCALES {
        let catalog = ui_catalog(locale);
        assert!(
            has_ftl_key(&catalog, "slides-ai-stale-slide"),
            "{locale} carries slides-ai-stale-slide"
        );
    }
}

#[test]
fn dialog_binds_slide_and_emits_contract_fields() {
    let mut editor = SlidesEditor::new();
    editor.set_slide(2, "alpha", "Alpha");
    let form = editor.open_dialog();
    let data_index = editor.form_data_slide_index(form);
    assert_eq!(data_index, Some(2), "the form exposes the bound index");
    assert_eq!(editor.forms[form].prompt, "Explain Alpha", "the form starts from the live prompt");
    let snapshot = match editor.forms[form].snapshot.clone() {
        Some(snapshot) => snapshot,
        None => { assert!(false, "snapshot not bound"); unreachable!() },
    };
    assert_eq!(snapshot.index, 2, "opening binds slide index 2");

    let request = editor.submit(form, &[]);
    assert!(!editor.result_data_state.as_deref().map_or(false, |state| state == "error"), "a live dialog is allowed to submit");
    assert_eq!(request.parameters.get("slide_index"), Some(&json!(2)), "request carries slide_index 2");
    assert!(!request.parameters.contains_key("current_slide"), "request no longer carries current_slide");
    assert!(!request.parameters.contains_key("slide"), "request no longer carries the slide alias");
    assert_eq!(request.parameters.get("presentation_id").map(value_text), Some("deck1".to_string()), "request keeps bound deck id");
    assert_eq!(request.parameters.get("prompt").map(value_text), Some("Explain Alpha".to_string()), "the live prompt is preserved");
    assert_eq!(request.parameters.get("slide_title").map(value_text), Some("Alpha".to_string()), "request carries active slide title");
    let content = request.parameters.get("slide_content").map(value_text).unwrap_or_default();
    assert!(content.contains("Alpha") && content.contains("Body for Alpha"), "request carries slide title and body: {content}");
    assert!(content.contains("Q1 Sales 42"), "request carries chart labels: {content}");
    assert!(!content.contains("private note"), "speaker notes stay out of the snapshot until opted in");
    assert!(!content.contains(&editor.form_notes(form)), "form notes are not copied into content");

    let payload = json!({
        "response": "Generated notes",
        "action": "slides.slide.notes",
        "data": { "notes": "Suggested speaker notes" }
    });
    editor.respond(&request, &payload);
    let proposal = match editor.proposal.clone() {
        Some(proposal) => proposal,
        None => { assert!(false, "notes proposal missing"); unreachable!() },
    };
    assert_eq!(proposal.slide_index, 2, "the notes proposal is bound to the requested slide");
    assert_eq!(proposal.presentation_id, "deck1", "the notes proposal is bound to the requested deck");
}

#[test]
fn stale_slide_and_reorder_are_refused_and_reopen_binds_new_deck() {
    let mut editor = SlidesEditor::new();
    editor.set_slide(2, "alpha", "Alpha");
    let form = editor.open_dialog();
    let request = editor.submit(form, &[]);
    editor.set_slide(0, "beta", "Beta");
    let payload = json!({
        "response": "Generated answer for Alpha",
        "action": "slides.slide.notes",
        "data": { "notes": "Suggested speaker notes" }
    });
    let rejected = editor.respond(&request, &payload);
    assert!(
        rejected.to_lowercase().contains("changed") || rejected.to_lowercase().contains("mudou"),
        "a result after switching slides is rejected: {rejected}"
    );
    assert!(!rejected.contains("Generated answer for Alpha"), "the stale answer is not rendered");
    assert_eq!(editor.result_data_ai_result.as_deref(), Some("stale"), "the rejected result is marked stale");
    assert!(editor.proposal.is_none(), "no proposal is offered for the wrong slide");

    editor.set_slide(2, "alpha", "Alpha");
    let form = editor.open_dialog();
    if let Some(element) = editor
        .canvas
        .elements
        .iter_mut()
        .find(|element| element.kind == "title")
    {
        element.text = "Alpha revised".to_string();
    }
    let edited = editor.submit(form, &[]);
    assert_eq!(edited.parameters.get("slide_index"), Some(&json!(2)), "the edited slide still carries index 2");
    assert!(editor.result_data_state.as_deref() != Some("error"), "an unsaved text edit is not stale");

    editor.set_slide(2, "gamma", "Gamma");
    let reordered = editor.submit(form, &[]);
    assert!(editor.result_data_state.as_deref() == Some("error"), "a reordered slide at the same index is refused");
    assert!(!reordered.parameters.contains_key("slide_index"), "a refused request emits no slide_index");
    assert!(editor.result_text.to_lowercase().contains("changed"), "the panel explains the stale selection");

    editor.set_slide(2, "alpha", "Alpha");
    let form = editor.open_dialog();
    editor.set_slide(0, "beta", "Beta");
    let navigated = editor.submit(form, &[]);
    assert!(editor.result_data_state.as_deref() == Some("error"), "a slide navigation is refused before transport");
    assert!(!navigated.parameters.contains_key("slide_index"), "the navigated request emits no stale index");

    editor.set_slide(2, "alpha", "Alpha");
    let form = editor.open_dialog();
    editor.deck_id = "deck2".to_string();
    let switched = editor.submit(form, &[]);
    assert!(editor.result_data_state.as_deref() == Some("error"), "a deck switch is refused before transport");
    assert!(!switched.parameters.contains_key("slide_index"), "the switched request emits no stale index");

    let form = editor.open_dialog();
    let reopened = editor.submit(
        form,
        &[
            ("presentation_id", json!("deck2")),
            ("current_slide", json!(2)),
        ],
    );
    assert!(editor.result_data_state.as_deref() != Some("error"), "the reopened dialog submits against the new deck");
    assert_eq!(reopened.parameters.get("presentation_id").map(value_text), Some("deck2".to_string()), "the reopened request carries the live deck id");
    assert_eq!(reopened.parameters.get("slide_index"), Some(&json!(2)), "the reopened request carries slide_index 2");

    editor.set_slide(0, "beta", "Beta");
    let direct_id = editor.forms.len();
    editor.forms.push(Form {
        id: direct_id,
        snapshot: None,
        data_slide_index: None,
        prompt: "Explain Beta".to_string(),
        notes: String::new(),
    });
    let direct = editor.submit(
        direct_id,
        &[
            ("presentation_id", json!("deck2")),
            ("current_slide", json!(0)),
        ],
    );
    assert!(editor.result_data_state.as_deref() != Some("error"), "a form opened outside the modal still submits");
    assert_eq!(direct.parameters.get("slide_index"), Some(&json!(0)), "the fallback binds the live slide index");
}
