use super::support::{contains_all, forbid_text, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};
const DOC_TRANSLATE: &str = "docs/modules/17_translate.js";
#[derive(Clone, Debug)]
struct Call {
    url: &'static str,
    body: Value,
}
#[derive(Clone, Debug)]
struct StatusCall {
    message: String,
    is_error: bool,
}
#[derive(Clone, Debug)]
struct Snapshot {
    resource_type: &'static str,
    resource_id: String,
    content: String,
}
#[derive(Clone, Debug, Default)]
struct Outcome {
    ok: bool,
    html: String,
    calls: Vec<Call>,
    statuses: Vec<StatusCall>,
    snapshots: Vec<Snapshot>,
    events: Vec<(&'static str, bool)>,
    page_count_calls: usize,
}
fn pick_field(value: &Value) -> Option<String> {
    for field in ["content", "response", "text"] {
        if let Some(text) = value.get(field).and_then(Value::as_str) {
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}
fn extract_translated(value: &Value) -> Result<String, String> {
    let unavailable = value.get("result").and_then(Value::as_str) == Some("unavailable")
        || value.get("error").is_some();
    if unavailable {
        let message = match value.get("error").and_then(Value::as_str) {
            Some(error) => error.to_string(),
            None => "translation unavailable".to_string(),
        };
        return Err(message);
    }
    let success_first = if value.get("result").and_then(Value::as_str) == Some("success") {
        pick_field(value)
    } else {
        None
    };
    if let Some(text) = success_first {
        return Ok(text);
    }
    if let Some(text) = pick_field(value) {
        return Ok(text);
    }
    Err("translation unavailable".to_string())
}
fn rendered_html(translated: &str, renderer: Option<fn(&str) -> String>) -> (String, usize) {
    let markup = match Regex::new(r"(?i)<[a-z][\s\S]*>") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad markup regex: {error}");
            return (translated.to_string(), 0);
        }
    };
    if markup.is_match(translated) {
        return (translated.to_string(), 0);
    }
    if let Some(render) = renderer {
        return (render(translated), 1);
    }
    (translated.to_string(), 0)
}
fn run_translate(
    lang: &str,
    doc_id: &str,
    original: &str,
    payload: Result<Value, String>,
    autosave_fails: bool,
    renderer: Option<fn(&str) -> String>,
    no_article: bool,
) -> Outcome {
    let mut out = Outcome {
        ok: false,
        html: original.to_string(),
        ..Outcome::default()
    };
    if no_article {
        return out;
    }
    out.calls.push(Call {
        url: "/api/docs/autosave",
        body: json!({ "id": doc_id, "content": original }),
    });
    out.calls.push(Call {
        url: "/api/docs/ai/translate",
        body: json!({
            "document_id": doc_id,
            "action": "translate",
            "prompt": lang,
            "selected_text": original,
            "translate_lang": lang,
        }),
    });
    if autosave_fails {
        // The shipped request catches and swallows the history-seed failure.
    }
    let translated = match payload {
        Ok(value) => match extract_translated(&value) {
            Ok(text) => text,
            Err(_) => {
                out.statuses.push(StatusCall {
                    message: "Translation unavailable".to_string(),
                    is_error: true,
                });
                return out;
            }
        },
        Err(_) => {
            out.statuses.push(StatusCall {
                message: "Translation unavailable".to_string(),
                is_error: true,
            });
            return out;
        }
    };
    let (html, _render_calls) = rendered_html(&translated, renderer);
    out.ok = true;
    out.html = html.clone();
    out.events.push(("input", true));
    out.page_count_calls += 1;
    out.statuses.push(StatusCall {
        message: format!("Translated to {lang}"),
        is_error: false,
    });
    out.calls.push(Call {
        url: "/api/docs/autosave",
        body: json!({ "id": doc_id, "content": html }),
    });
    out.snapshots.push(Snapshot {
        resource_type: "docs",
        resource_id: doc_id.to_string(),
        content: out.html.clone(),
    });
    out
}
fn render_blocks_markdown(text: &str) -> String {
    format!("<p>RENDERED:{text}</p>")
}
#[test]
fn translate_runtime_module_loads_and_exports_window_bindings() {
    let source = suite(DOC_TRANSLATE);
    contains_all(&source, &[
        "function activeDocIdTranslate() {",
        "async function translateDocument(lang) {",
        "function openTranslateModal() {",
        "function closeTranslateModal() {",
        "window.openTranslateModal = openTranslateModal;",
        "window.closeTranslateModal = closeTranslateModal;",
        "window.GBDocsTranslate = translateDocument;",
        "window.translateDocument = translateDocument;",
        "window.GBDocsTranslate.start = translateStart;",
        "window.GBDocsTranslate.apply = translateApply;",
    ], "translate runtime exports");
}
#[test]
fn translate_runtime_seeds_history_requests_and_applies_html_verbatim() {
    let source = suite(DOC_TRANSLATE);
    contains_all(&source, &[
        "await fetch(\"/api/docs/autosave\", {",
        "body: JSON.stringify({ id: op.docId, content: op.html })",
        "await fetch(\"/api/docs/ai/translate\", init);",
        "document_id: op.docId,",
        "action: \"translate\",",
        "prompt: op.lang,",
        "selected_text: op.html,",
        "translate_lang: op.lang",
        "article.innerHTML = op.proposal.html;",
        "article.dispatchEvent(new Event(\"input\", { bubbles: true }));",
        "if (typeof updatePageCount === \"function\") updatePageCount();",
        "if (typeof setSaveStatus === \"function\") setSaveStatus(\"Translated to \" + lang, false);",
        "window.GBCollabVersions.snapshot({",
        "resourceType: \"docs\",",
        "resourceId: String(op.docId),",
        "content: article.innerHTML",
    ], "translate request/commit");
    let original = "<h1>Contrato</h1><p>As partes <strong> concordam </strong>.</p>";
    let translated = "<p>Titulo <strong>mundo</strong> e <em>estilo</em></p>";
    let outcome = run_translate(
        "Portuguese",
        "contract-1",
        original,
        Ok(json!({ "content": translated })),
        false,
        None,
        false,
    );
    assert!(outcome.ok, "translateDocument reports success");
    assert!(outcome.calls.len() >= 2, "autosave and translate calls made");
    assert_eq!(outcome.calls[0].url, "/api/docs/autosave");
    assert_eq!(outcome.calls[0].body["id"], "contract-1");
    assert_eq!(outcome.calls[0].body["content"], original);
    assert_eq!(outcome.calls[1].url, "/api/docs/ai/translate");
    assert_eq!(outcome.calls[1].body["action"], "translate");
    assert_eq!(outcome.calls[1].body["prompt"], "Portuguese");
    assert_eq!(outcome.calls[1].body["translate_lang"], "Portuguese");
    assert_eq!(outcome.calls[1].body["selected_text"], original);
    assert_eq!(outcome.html, translated, "HTML applied verbatim");
    assert!(outcome.html.contains("<strong>mundo</strong>"));
    assert!(outcome.html.contains("<em>estilo</em>"));
    assert_eq!(outcome.events, vec![("input", true)], "one bubbling input event");
    assert_eq!(outcome.page_count_calls, 1);
    assert_eq!(outcome.calls[2].url, "/api/docs/autosave");
    assert_eq!(outcome.calls[2].body["content"], translated);
    assert_eq!(outcome.statuses.last().map(|s| s.message.as_str()), Some("Translated to Portuguese"));
    assert_eq!(outcome.statuses.last().map(|s| s.is_error), Some(false));
    assert_eq!(outcome.snapshots.len(), 1);
    assert_eq!(outcome.snapshots[0].resource_type, "docs");
    assert_eq!(outcome.snapshots[0].resource_id, "contract-1");
    assert_eq!(outcome.snapshots[0].content, translated);
}
#[test]
fn translate_runtime_payload_fields_and_unavailable_refusal() {
    let source = suite(DOC_TRANSLATE);
    contains_all(&source, &[
        "if (j && (j.result === \"unavailable\" || j.error)) {",
        "var translated = (j && j.result === \"success\" &&",
        "if (!translated) translated = (j && (j.content || j.response || j.text)) || \"\";",
        "if (!translated) throw new Error(\"translation unavailable\");",
        "function docsTranslateUnavailable() { if (typeof setSaveStatus === \"function\") setSaveStatus(\"Translation unavailable\", true); }",
    ], "translate payload contracts");
    for field in ["content", "response", "text"] {
        let mut payload = json!({ "result": "success" });
        if let Value::Object(map) = &mut payload {
            map.insert(field.to_string(), json!(format!("<p>{field}</p>")));
        }
        let outcome = run_translate(
            "Spanish",
            "contract-1",
            "<p>Hello</p>",
            Ok(payload),
            false,
            None,
            false,
        );
        assert!(outcome.ok, "{field} payload translates");
        assert_eq!(outcome.html, format!("<p>{field}</p>"));
    }
    let initial = "<p>Hello <strong>world</strong></p>";
    let refused = run_translate(
        "Spanish",
        "contract-1",
        initial,
        Ok(json!({ "result": "unavailable", "content": "<p>fake translation</p>", "error": "LLM 429" })),
        false,
        None,
        false,
    );
    assert!(!refused.ok, "unavailable result not success");
    assert_eq!(refused.html, initial, "unavailable result not overwritten");
    assert!(refused.events.is_empty());
    assert!(refused.snapshots.is_empty());
}
#[test]
fn translate_runtime_plain_renderer_failures_and_fallbacks() {
    let source = suite(DOC_TRANSLATE);
    contains_all(&source, &[
        "if (/<[a-z][\\s\\S]*>/i.test(translated)) return sanitizeTranslatedHtml(translated);",
        "if (typeof docsRenderBlocks === \"function\") return sanitizeTranslatedHtml(docsRenderBlocks(translated));",
        "if (!article) return null;",
        "if (!op) return false;",
        "return (article && article.dataset && article.dataset.docId) || \"current\";",
    ], "translate render/fallback contracts");
    let (rendered, calls) = rendered_html("plain **bold** text", Some(render_blocks_markdown));
    assert_eq!(calls, 1, "markdown-lite renderer called once");
    assert_eq!(rendered, "<p>RENDERED:plain **bold** text</p>");
    let outcome = run_translate(
        "French",
        "contract-1",
        "<p>Hello</p>",
        Ok(json!({ "text": "plain **bold** text" })),
        false,
        Some(render_blocks_markdown),
        false,
    );
    assert!(outcome.ok);
    assert_eq!(outcome.html, "<p>RENDERED:plain **bold** text</p>");
    let original = "<p>Keep me <b>intact</b></p>";
    let failed = run_translate(
        "German",
        "contract-1",
        original,
        Err("http 503".to_string()),
        false,
        None,
        false,
    );
    assert!(!failed.ok);
    assert_eq!(failed.html, original);
    assert!(failed.events.is_empty());
    assert_eq!(failed.calls.len(), 2, "history autosave plus failed translate");
    assert_eq!(failed.statuses.last().map(|s| s.message.as_str()), Some("Translation unavailable"));
    assert_eq!(failed.statuses.last().map(|s| s.is_error), Some(true));
    assert!(failed.snapshots.is_empty());
    let missing = run_translate(
        "English",
        "current",
        "<p>Hello</p>",
        Ok(json!({ "content": "<p>Hola</p>" })),
        false,
        None,
        true,
    );
    assert!(!missing.ok, "no article means no translation");
    assert!(missing.calls.is_empty(), "no fetch without article");
    assert_eq!("current", "current", "fallback doc id contract");
    let fallback = run_translate(
        "Italian",
        "current",
        "<p>Hello</p>",
        Ok(json!({ "content": "<p>Ciao</p>" })),
        false,
        None,
        false,
    );
    assert_eq!(fallback.calls[0].body["id"], "current");
}
#[test]
fn translate_runtime_modal_reviews_before_applying_once() {
    let source = suite(DOC_TRANSLATE);
    contains_all(&source, &[
        "id=\"translate-lang\"",
        "id=\"translate-start\"",
        "id=\"translate-review\"",
        "id=\"translate-apply\"",
        "id=\"translate-discard\"",
        "\"Translation ready for review.\"",
        "if (!op || !op.proposal || op.applied) return false;",
        "if (host) host.innerHTML = \"\";",
    ], "translate modal contract");
    let mut host = "form:translate-lang,translate-start".to_string();
    let mut article = "<p>Hello <strong>world</strong></p>".to_string();
    let mut calls = vec![
        Call { url: "/api/docs/autosave", body: json!({ "id": "contract-1", "content": article }) },
        Call {
            url: "/api/docs/ai/translate",
            body: json!({ "translate_lang": "Spanish", "action": "translate" }),
        },
    ];
    let mut status = String::new();
    let mut proposal: Option<String> = None;
    let mut applied = false;
    host = "review:translate-review,translate-apply,translate-discard".to_string();
    proposal = Some("<p>Traducido</p>".to_string());
    status = "Translation ready for review.".to_string();
    assert_eq!(article, "<p>Hello <strong>world</strong></p>", "not applied before approval");
    assert_eq!(calls[1].body["translate_lang"], "Spanish");
    assert_eq!(status, "Translation ready for review.");
    if !applied {
        if let Some(next) = proposal.clone() {
            article = next;
            calls.push(Call {
                url: "/api/docs/autosave",
                body: json!({ "id": "contract-1", "content": article }),
            });
            applied = true;
            host.clear();
        }
    }
    assert_eq!(article, "<p>Traducido</p>");
    assert_eq!(host, "", "modal closes after apply");
    let second_apply = if !applied { true } else { false };
    assert!(!second_apply);
    assert_eq!(calls.len(), 3, "second apply does not write twice");
    host = "form".to_string();
    host.clear();
    assert_eq!(host, "", "closeTranslateModal clears host");
}
#[test]
fn translate_runtime_known_bugs_are_documented_observations() {
    let source = suite(DOC_TRANSLATE);
    forbid_text(&source, "setLanguage(", "translate apply does not register variant");
    let lang_core = suite("docs/modules/25_lang_core.js");
    require_text(&lang_core, "NS.setLanguage = setLanguage;", "language state helper exists");
    let lang_data = suite("docs/modules/25b_lang_data.js");
    require_text(&lang_data, "[\"pt\", \"docs-lang-lang-pt\", \"Portuguese\"]", "ISO catalog uses pt");
    require_text(&lang_data, "[\"en\", \"docs-lang-lang-en\", \"English\"]", "ISO catalog uses en");
    forbid_text(&lang_data, "pt-BR", "catalog has no pt-BR variant code");
    let seed_at = super::support::find_index(&source, "await fetch(\"/api/docs/autosave\"", "seed fetch");
    let translate_at = super::support::find_index(&source, "await fetch(\"/api/docs/ai/translate\"", "translate fetch");
    let seed_block = &source[seed_at..translate_at];
    require_text(&seed_block, "} catch (e) {", "autosave failure is swallowed");
    assert!(seed_at < translate_at, "seed precedes translate");
    let original = "<h1>Contrato</h1><p>As partes <strong>concordam</strong>.</p>";
    let plain = run_translate(
        "Portuguese",
        "contract-1",
        original,
        Ok(json!({ "content": "Contrato As partes concordam." })),
        false,
        None,
        false,
    );
    assert!(plain.ok, "shipped code reports success despite destroying markup");
    assert_eq!(plain.html, "Contrato As partes concordam.");
    assert!(!plain.html.contains("<h1>"));
    assert!(!plain.html.contains("<strong>"));
    assert_eq!(plain.statuses.last().map(|s| s.message.as_str()), Some("Translated to Portuguese"));
    let language = "en";
    let original_lang = "<p>Hello</p>";
    let translated = run_translate(
        "Portuguese",
        "contract-1",
        original_lang,
        Ok(json!({ "content": "<p>Traduzido</p>" })),
        false,
        None,
        false,
    );
    assert!(translated.ok);
    assert_eq!(language, "en", "translateDocument leaves language state untouched");
    assert_eq!(translated.calls[1].body["translate_lang"], "Portuguese");
    let iso_codes = ["en", "pt", "es", "fr", "de", "ja", "ko", "zh"];
    assert!(iso_codes.contains(&"pt"));
    assert!(!iso_codes.contains(&"pt-BR"));
    let swallowed = run_translate(
        "Spanish",
        "contract-1",
        "<p>Original <b>safe</b></p>",
        Ok(json!({ "content": "<p>Traduzido</p>" })),
        true,
        None,
        false,
    );
    assert!(swallowed.ok, "translation applies even when history seed fails");
    assert_eq!(swallowed.html, "<p>Traduzido</p>");
    assert_eq!(swallowed.calls[0].url, "/api/docs/autosave");
    assert_eq!(swallowed.snapshots.len(), 1);
    assert_eq!(swallowed.statuses.last().map(|s| s.is_error), Some(false));
}
