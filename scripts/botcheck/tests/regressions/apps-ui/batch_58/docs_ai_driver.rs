use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};

const MODULE: &str = "docs/modules/02_save.js";

#[derive(Clone, Debug)]
struct Article {
    doc_id: String,
    text: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct Request {
    url: String,
    body: Value,
}

struct DocsAiEnv {
    active: Article,
    selection_text: String,
    selection_in_article: bool,
    doc_view_id: Option<String>,
    requests: Vec<Request>,
}

fn normalize(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

impl DocsAiEnv {
    fn new(doc_id: &str, text: &str, selection: &str) -> Self {
        Self {
            active: Article {
                doc_id: doc_id.to_string(),
                text: text.to_string(),
                revision: "7".to_string(),
            },
            selection_text: selection.to_string(),
            selection_in_article: !selection.is_empty() && text.contains(selection),
            doc_view_id: None,
            requests: Vec::new(),
        }
    }

    fn switch_to(&mut self, doc_id: &str, text: &str, selection: &str) {
        self.active = Article {
            doc_id: doc_id.to_string(),
            text: text.to_string(),
            revision: "7".to_string(),
        };
        self.selection_text = selection.to_string();
        self.selection_in_article = !selection.is_empty() && text.contains(selection);
    }

    fn resolve_doc_id(&self) -> String {
        let mut id = self.active.doc_id.trim().to_string();
        if id.is_empty() || id == "current" {
            if let Some(view) = &self.doc_view_id {
                if !view.trim().is_empty() && view != "current" {
                    id = view.clone();
                }
            }
        }
        if id == "current" {
            return String::new();
        }
        id
    }

    fn request(&mut self, action: &str, legacy_id: &str, prompt: &str) -> String {
        let _ = legacy_id;
        let doc_id = self.resolve_doc_id();
        let empty_message = "This document is still empty. Add or select text first.";
        if doc_id.is_empty() {
            return empty_message.to_string();
        }
        let selection_text = normalize(&self.selection_text);
        let selection = if self.selection_in_article
            && !selection_text.is_empty()
            && !selection_text.trim().is_empty()
        {
            let source_text = normalize(&self.active.text);
            let start = source_text.find(&selection_text).unwrap_or(0);
            let characters = selection_text.chars().count();
            Some((selection_text.clone(), start, start + characters, characters))
        } else {
            None
        };
        let document_text = normalize(&self.active.text);
        let text = selection
            .as_ref()
            .map(|(value, _, _, _)| value.clone())
            .unwrap_or_else(|| document_text.clone());
        if text.trim().is_empty() {
            return empty_message.to_string();
        }
        let custom = normalize(prompt).trim().to_string();
        let default_instruction = match action {
            "summarize" => "Summarize the selected passage concisely, preserving the key facts.",
            "expand" => {
                "Expand the selected passage with additional relevant detail and examples, keeping its meaning."
            }
            "improve" => {
                "Improve the selected passage: fix grammar, spelling, clarity and flow while preserving its meaning."
            }
            "simplify" => "Rewrite the selected passage more simply and concisely, using everyday words.",
            _ => action,
        };
        let instruction = if custom.is_empty() {
            default_instruction.to_string()
        } else {
            custom
        };
        let revision = self.active.revision.clone();
        let scope = if selection.is_some() {
            "selection"
        } else {
            "document"
        };
        let mut source = json!({
            "document_id": doc_id.clone(),
            "revision": revision.clone(),
            "scope": scope,
            "characters": text.chars().count()
        });
        if let Some((_, start, end, characters)) = &selection {
            source["selection"] = json!({
                "start": start,
                "end": end,
                "characters": characters
            });
        }
        let mut body = json!({
            "id": doc_id.clone(),
            "doc_id": doc_id.clone(),
            "document_id": doc_id.clone(),
            "revision": revision,
            "action": action,
            "command": instruction.clone(),
            "prompt": instruction,
            "text": text.clone(),
            "selected_text": text,
            "scope": scope,
            "source": source
        });
        if let Some((_, start, end, characters)) = &selection {
            body["selection"] = json!({
                "start": start,
                "end": end,
                "characters": characters
            });
        }
        self.requests.push(Request {
            url: "/api/docs/ai".to_string(),
            body,
        });
        "model result".to_string()
    }

    fn summarize(&mut self, id: &str) -> String {
        self.request("summarize", id, "")
    }

    fn expand(&mut self, id: &str, prompt: &str) -> String {
        self.request("expand", id, prompt)
    }

    fn improve(&mut self, id: &str) -> String {
        self.request("improve", id, "")
    }

    fn simplify(&mut self, id: &str) -> String {
        self.request("simplify", id, "")
    }
}

#[test]
fn docs_ai_each_action_sends_instruction_and_selection() {
    for action in ["summarize", "improve", "simplify"] {
        let mut env = DocsAiEnv::new("d1", "Alfa 42", "Alfa 42");
        let result = match action {
            "summarize" => env.summarize("d1"),
            "improve" => env.improve("d1"),
            _ => env.simplify("d1"),
        };
        assert_eq!(result, "model result", "{action} returns model text");
        assert_eq!(env.requests.len(), 1, "{action} sends exactly one request");
        let request = &env.requests[0];
        let body = &request.body;
        assert_eq!(request.url, "/api/docs/ai", "{action} uses AI endpoint");
        assert_eq!(body["action"], action, "{action} keeps its action");
        assert_eq!(body["selected_text"], "Alfa 42", "{action} sends selection");
        assert_eq!(body["text"], "Alfa 42", "{action} sends text for server guard");
        let prompt = body["prompt"].as_str().unwrap_or("");
        let pattern = match action {
            "summarize" => r"(?i)summari[sz]e",
            "improve" => r"(?i)improve",
            _ => r"(?i)simplif|simply",
        };
        assert!(
            super::support::matches(prompt, pattern),
            "{action} sends a real instruction: {prompt}"
        );
        assert_eq!(body["prompt"], body["command"], "{action} uses one instruction");
        for key in ["id", "doc_id", "document_id"] {
            assert_eq!(body[key], "d1", "{action} scopes {key} to live document");
        }
        assert_eq!(body["revision"], "7", "{action} carries revision");
        assert_eq!(body["scope"], "selection", "{action} labels selection scope");
        assert_eq!(body["source"]["document_id"], "d1", "{action} records source doc");
        assert_eq!(
            body["source"]["selection"]["start"].as_i64(),
            Some(0),
            "{action} records source range"
        );
    }
}

#[test]
fn docs_ai_no_selection_uses_current_unsaved_body() {
    let mut env = DocsAiEnv::new("d1", "Alfa 42", "");
    env.active.text = "Beta 99 just typed".to_string();
    let result = env.expand("d1", "Add two examples");
    assert_eq!(result, "model result", "expand returns model text");
    assert_eq!(env.requests.len(), 1, "expand sends exactly one request");
    let body = &env.requests[0].body;
    assert_eq!(body["text"], "Beta 99 just typed", "expand sends unsaved body text");
    assert_eq!(body["selected_text"], "Beta 99 just typed", "body is fallback source");
    assert_eq!(body["scope"], "document", "no selection is document scope");
    assert_eq!(body["prompt"], "Add two examples", "caller instruction replaces default");
}

#[test]
fn docs_ai_switching_documents_drops_old_id_and_text() {
    let mut env = DocsAiEnv::new("d1", "Alfa 42", "Alfa 42");
    env.switch_to("d2", "Gamma 7", "Gamma 7");
    env.summarize("d1");
    assert_eq!(env.requests.len(), 1, "switched document sends one request");
    let body = &env.requests[0].body;
    for key in ["id", "doc_id", "document_id"] {
        assert_eq!(body[key], "d2", "stale caller id forwarded as {key}");
    }
    assert_eq!(body["selected_text"], "Gamma 7", "new selection sent instead of old passage");
    let serialized = body.to_string();
    assert!(!serialized.contains("d1"), "previous id appears in request");
    assert!(!serialized.contains("Alfa 42"), "previous document text appears in request");
}

#[test]
fn docs_ai_current_placeholder_resolves_to_live_view() {
    let mut env = DocsAiEnv::new("current", "Epsilon 5", "");
    env.doc_view_id = Some("d3".to_string());
    env.summarize("current");
    let body = &env.requests[0].body;
    for key in ["id", "doc_id", "document_id"] {
        assert_eq!(body[key], "d3", "'current' resolves {key}");
    }
    assert!(!body.to_string().contains("current"), "placeholder id forwarded");
}

#[test]
fn docs_ai_foreign_selection_falls_back_to_document() {
    let mut env = DocsAiEnv::new("d1", "Delta 3", "");
    env.selection_text = "outside".to_string();
    env.selection_in_article = false;
    env.improve("d1");
    let body = &env.requests[0].body;
    assert_eq!(body["text"], "Delta 3", "foreign selection falls back to document");
    assert_eq!(body["scope"], "document", "foreign selection not labelled as range");
}

#[test]
fn docs_ai_empty_document_reports_missing_input_without_request() {
    let mut env = DocsAiEnv::new("d1", "   ", "");
    let result = env.summarize("d1");
    assert!(env.requests.is_empty(), "empty document sends no request");
    assert!(
        super::support::matches(&result, r"(?i)empty"),
        "empty document message: {result}"
    );
    assert!(
        !super::support::matches(&result, r"(?i)configure an llm|unavailable"),
        "missing input reported as provider failure"
    );
}

#[test]
fn docs_ai_driver_source_builds_grounded_scoped_request() {
    let source = suite(MODULE);
    require_text(&source, "var DocumentAIDriver = {", "driver export");
    require_text(&source, "\"/api/docs/ai\"", "AI endpoint");
    require_text(&source, "docsAiInstructions", "default instruction table");
    require_text(&source, "selected_text: text", "selected_text field");
    require_text(&source, "scope: scope", "scope field");
    require_text(&source, "source: source", "source field");
    require_text(&source, "id: docId", "live id field");
    require_text(&source, "doc_id: docId", "live doc_id field");
    require_text(&source, "document_id: docId", "live document_id field");
    require_text(&source, "selection.start !== undefined", "selection range attached");
    require_text(
        &source,
        "This document is still empty. Add or select text first.",
        "empty document message",
    );
    require_match(&source, r#"getElementById\(\"doc-view\"\)"#, "live doc-view resolution");
    require_match(
        &source,
        r"if \(!article \|\| !docId\) return Promise\.resolve\(docsAiEmptyMessage\(\)\);",
        "missing article/doc id guard",
    );
}
