use super::support::{between, occurrences, read, regex, require_match, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Form {
    id: usize,
    prompt: String,
    hx_post: String,
}

#[derive(Clone, Debug)]
struct Panel {
    id: usize,
    text: String,
    token: Option<u64>,
}

#[derive(Clone, Debug)]
struct RequestConfig {
    panel_id: usize,
    token: u64,
}

#[derive(Clone, Debug)]
struct SubmitResult {
    prevented: bool,
    parameters: BTreeMap<String, Value>,
    config: Option<RequestConfig>,
}

struct SlidesEnv {
    forms: Vec<Form>,
    current_form: usize,
    panels: Vec<Panel>,
    current_panel: usize,
    deck_id: String,
    canvas_slide: i64,
    sequence: u64,
}

impl SlidesEnv {
    fn new() -> Self {
        Self {
            forms: vec![Form {
                id: 0,
                prompt: "Seed".to_string(),
                hx_post: "/api/slides/ai".to_string(),
            }],
            current_form: 0,
            panels: vec![Panel {
                id: 0,
                text: String::new(),
                token: None,
            }],
            current_panel: 0,
            deck_id: "deck1".to_string(),
            canvas_slide: 2,
            sequence: 0,
        }
    }

    fn reopen_host(&mut self) {
        let form_id = self.forms.len();
        self.forms.push(Form {
            id: form_id,
            prompt: "Reopened".to_string(),
            hx_post: "/api/slides/ai".to_string(),
        });
        self.current_form = form_id;
        let panel_id = self.panels.len();
        self.panels.push(Panel {
            id: panel_id,
            text: String::new(),
            token: None,
        });
        self.current_panel = panel_id;
    }

    fn set_prompt(&mut self, form_id: usize, value: &str) {
        if let Some(form) = self.forms.iter_mut().find(|form| form.id == form_id) {
            form.prompt = value.to_string();
        }
    }

    fn prompt(&self, form_id: usize) -> String {
        self.forms
            .iter()
            .find(|form| form.id == form_id)
            .map(|form| form.prompt.clone())
            .unwrap_or_default()
    }
    fn result(&self) -> String {
        self.panels
            .iter()
            .find(|panel| panel.id == self.current_panel)
            .map(|panel| panel.text.clone())
            .unwrap_or_default()
    }
    fn set_result(&mut self, text: &str) {
        if let Some(panel) = self.panels.iter_mut().find(|panel| panel.id == self.current_panel) {
            panel.text = text.to_string();
        }
    }
    fn submit(&mut self, form_id: usize, seed_prompt: Option<&str>) -> SubmitResult {
        let form = match self.forms.iter().find(|form| form.id == form_id) {
            Some(form) => form.clone(),
            None => {
                return SubmitResult {
                    prevented: true,
                    parameters: BTreeMap::new(),
                    config: None,
                }
            }
        };
        let mut parameters: BTreeMap<String, Value> = BTreeMap::new();
        parameters.insert("presentation_id".to_string(), json!("current"));
        if let Some(seed) = seed_prompt {
            parameters.insert("prompt".to_string(), json!(seed));
        }
        // The generic slides htmx bridge runs first.
        parameters.insert("current_slide".to_string(), json!(self.canvas_slide));
        let deck = parameters
            .get("presentation_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if deck == "current" || deck == "new" {
            parameters.insert("presentation_id".to_string(), json!(self.deck_id.clone()));
        }
        let prompt = form.prompt.trim().to_string();
        if prompt.is_empty() {
            parameters.remove("prompt");
            parameters.remove("command");
            self.set_result("Descreva a apresentação antes de continuar.");
            return SubmitResult {
                prevented: true,
                parameters,
                config: None,
            };
        }
        parameters.insert("prompt".to_string(), json!(prompt));
        parameters.remove("command");
        self.sequence += 1;
        let token = self.sequence;
        if let Some(panel) = self.panels.iter_mut().find(|panel| panel.id == self.current_panel) {
            panel.token = Some(token);
            panel.text = "Gerando slides…".to_string();
        }
        let config = RequestConfig {
            panel_id: self.current_panel,
            token,
        };
        SubmitResult {
            prevented: false,
            parameters,
            config: Some(config),
        }
    }
    fn click_submit(&mut self, form_id: usize) -> bool {
        let form = match self.forms.iter().find(|form| form.id == form_id) {
            Some(form) => form.clone(),
            None => return false,
        };
        if form.hx_post != "/api/slides/ai" || !form.prompt.trim().is_empty() {
            return false;
        }
        self.set_result("Descreva a apresentação antes de continuar.");
        true
    }
    fn respond(&mut self, config: &RequestConfig, successful: bool, body: &str) {
        let target = match self.panels.iter_mut().find(|panel| panel.id == self.current_panel) {
            Some(panel) => panel,
            None => return,
        };
        if target.id != config.panel_id || target.token != Some(config.token) {
            return;
        }
        if !successful {
            target.text = "Não foi possível gerar os slides. Tente novamente.".to_string();
            return;
        }
        let text = match serde_json::from_str::<Value>(body) {
            Ok(data) => data
                .get("response")
                .and_then(Value::as_str)
                .or_else(|| data.get("result").and_then(Value::as_str))
                .map(str::to_string)
                .unwrap_or_default(),
            Err(_) => body.to_string(),
        };
        target.text = text;
    }
}
fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}
fn decode_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(decoded) => out.push(decoded),
                    Err(_) => out.push(b'%'),
                }
                index += 3;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}
fn form_urlencode(parameters: &BTreeMap<String, Value>) -> String {
    let mut pairs = Vec::new();
    for (key, value) in parameters {
        pairs.push(format!(
            "{}={}",
            encode_component(key),
            encode_component(&value_text(value))
        ));
    }
    pairs.join("&")
}
fn parse_urlencoded(body: &str) -> BTreeMap<String, String> {
    let mut parsed = BTreeMap::new();
    for pair in body.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        parsed.insert(decode_component(key), decode_component(value));
    }
    parsed
}
#[test]
fn slides_ai_form_and_event_source_keep_live_prompt_contract() {
    let forms = read("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
    let form_source = between(&forms, "pub async fn handle_ai_form", "pub async fn");
    assert!(!form_source.is_empty(), "the AI form fragment is present");
    let hx_vals = regex(r"hx-vals='([^']*)'");
    let encoded = match hx_vals.captures(&form_source) {
        Some(capture) => capture.get(1).map(|value| value.as_str()).unwrap_or(""),
        None => "",
    };
    assert!(
        encoded.contains("presentation_id") || encoded.contains("{values}"),
        "hx-vals keeps the presentation identity: {encoded}"
    );
    require_text(&form_source, "\"presentation_id\": id", "the fragment builds its hx-vals from the deck identity");
    assert!(!encoded.contains("prompt"), "hx-vals no longer carries a prompt: {encoded}");
    require_match(&form_source, r#"<textarea\s+name="prompt""#, "the fragment exposes an editable prompt textarea");
    assert_eq!(
        occurrences(&form_source, "name=\"prompt\""),
        1,
        "there is exactly one prompt control, so the edited text is not duplicated"
    );
    let events = read("botui/ui/suite/slides/modules/04_events.js");
    require_text(&events, "var slidesAiRequestSeq = 0;", "sequence counter");
    require_text(&events, "form.querySelector('textarea[name=\"prompt\"], input[name=\"prompt\"]')", "live prompt selector");
    require_text(&events, "field.value.trim()", "prompt trimmed once");
    require_text(&events, "if (!prompt) {", "empty prompt refused");
    require_text(&events, "delete parameters.prompt;", "empty refusal drops prompt");
    require_text(&events, "delete parameters.command;", "command alias removed");
    require_text(&events, "parameters.prompt = prompt;", "live prompt overwrites seed");
    require_text(&events, "\"slides-ai-prompt-required\"", "empty prompt message key");
    require_text(&events, "\"Descreva a apresentação antes de continuar.\"", "empty prompt fallback copy");
    require_text(&events, "event.target.closest('button[type=\"submit\"]')", "click guard for submit button");
    require_text(&events, "form.getAttribute(\"hx-post\") !== \"/api/slides/ai\"", "click guard scoped to AI form");
    require_text(&events, "var token = (slidesAiRequestSeq += 1);", "generation token increments");
    require_text(&events, "detail.__gbSlidesAiToken = token;", "token stamped on request");
    require_text(&events, "detail.__gbSlidesAiResult = target;", "result surface stamped on request");
    require_text(&events, "target.__gbSlidesAiToken !== token", "late reply checks token");
    require_text(&events, "\"slides-ai-generating\", \"Gerando slides…\"", "progress copy");
    require_text(&events, "\"slides-ai-failed\"", "failure copy key");
    require_text(&events, "\"Não foi possível gerar os slides. Tente novamente.\"", "failure retry copy");
}
#[test]
fn empty_prompt_is_refused_and_edited_text_submits_once() {
    let mut env = SlidesEnv::new();
    let form_id = 0;
    env.set_prompt(form_id, "   \n  ");
    let blank = env.submit(form_id, Some(""));
    assert!(blank.prevented, "an empty prompt is refused before transport");
    assert!(blank.parameters.get("prompt").is_none(), "no blank prompt is emitted");
    assert!(
        env.result().contains("Descreva a apresentação"),
        "the panel explains the empty prompt: {}",
        env.result()
    );
    env.set_result("");
    assert!(env.click_submit(form_id), "submit click is refused");
    assert!(
        env.result().contains("Descreva a apresentação"),
        "clicking submit with a whitespace-only draft explains the empty prompt"
    );

    let edited = "  O que você quer criar?\n\"Gerar proposta\" para a diretoria.  ";
    env.set_prompt(form_id, edited);
    let request = env.submit(form_id, Some("Seed"));
    assert!(!request.prevented, "a filled prompt is allowed to submit");
    assert_eq!(
        request.parameters.get("prompt").map(value_text),
        Some("O que você quer criar?\n\"Gerar proposta\" para a diretoria.".to_string()),
        "the trimmed textarea value is submitted instead of the seed"
    );
    assert_ne!(request.parameters.get("prompt").map(value_text), Some("Seed".to_string()), "the original seed is not submitted");
    let submitted_prompt = request
        .parameters
        .get("prompt")
        .map(value_text)
        .unwrap_or_default();
    assert_eq!(
        occurrences(&submitted_prompt, "Gerar proposta"),
        1,
        "the edited instruction appears exactly once"
    );
    assert_eq!(
        request.parameters.get("presentation_id").map(value_text),
        Some("deck1".to_string()),
        "the deck identity is still resolved"
    );
    assert!(env.result().contains("Gerando slides"), "progress is announced while the request is pending");

    env.set_prompt(form_id, "  Explain Alpha  ");
    let typed = env.submit(form_id, Some("Seed"));
    let body = form_urlencode(&typed.parameters);
    assert_eq!(
        typed.parameters.get("prompt").map(value_text),
        Some("Explain Alpha".to_string()),
        "typing replaces the prefilled seed"
    );
    assert_eq!(occurrences(&body, "prompt="), 1, "the request body carries exactly one prompt field");
    assert!(!body.contains("Seed"), "the request body does not contain the seed: {body}");
    assert!(!body.contains("command="), "the request body does not use the prompt command alias");
    let typed_params = parse_urlencoded(&body);
    assert_eq!(typed_params.get("prompt").map(String::as_str), Some("Explain Alpha"));
    assert_eq!(typed_params.get("presentation_id").map(String::as_str), Some("deck1"));
    assert_eq!(typed_params.get("current_slide").map(String::as_str), Some("2"));

    let multiline = "Primeira linha\n\nSegunda linha — ação";
    env.set_prompt(form_id, &format!("  {multiline}  "));
    let multiline_request = env.submit(form_id, Some("Seed"));
    assert_eq!(
        multiline_request.parameters.get("prompt").map(value_text),
        Some(multiline.to_string()),
        "internal blank lines and accents are preserved"
    );

    env.set_prompt(form_id, "   ");
    env.set_result("");
    let cleared = env.submit(form_id, Some("Seed"));
    assert!(cleared.prevented, "clearing the prefill blocks the request");
    assert!(cleared.parameters.get("prompt").is_none(), "a cleared prefill emits no prompt");
    assert_eq!(
        cleared.parameters.get("presentation_id").map(value_text),
        Some("deck1".to_string()),
        "identity survives a refused clear"
    );
    assert!(env.result().contains("Descreva a apresentação"), "clearing a prefill explains the empty prompt");
}

#[test]
fn newer_generation_discards_stale_reply_and_failure_can_retry() {
    let mut env = SlidesEnv::new();
    let form_id = 0;
    env.set_prompt(form_id, "First draft");
    let first = env.submit(form_id, Some("Seed"));
    env.set_prompt(form_id, "Second draft");
    let second = env.submit(form_id, Some("Seed"));
    let first_config = match first.config {
        Some(config) => config,
        None => { assert!(false, "first config missing"); unreachable!() },
    };
    let second_config = match second.config {
        Some(config) => config,
        None => { assert!(false, "second config missing"); unreachable!() },
    };
    assert!(second_config.token > first_config.token, "a newer submit gets a newer generation token");
    env.respond(&first_config, true, r#"{"response":"stale answer"}"#);
    assert_ne!(env.result(), "stale answer", "the stale reply is discarded");
    env.respond(&second_config, true, r#"{"response":"fresh answer"}"#);
    assert_eq!(env.result(), "fresh answer", "the current reply populates the panel");

    env.set_prompt(form_id, "Third draft");
    let old = env.submit(form_id, Some("Seed"));
    let old_config = match old.config {
        Some(config) => config,
        None => { assert!(false, "old config missing"); unreachable!() },
    };
    env.reopen_host();
    env.respond(&old_config, true, r#"{"response":"old panel answer"}"#);
    assert_ne!(env.result(), "old panel answer", "a reply for the closed dialog is discarded");

    let current_form = env.current_form;
    env.set_prompt(current_form, "Try this");
    let failing = env.submit(current_form, Some("Seed"));
    let failing_config = match failing.config {
        Some(config) => config,
        None => { assert!(false, "failing config missing"); unreachable!() },
    };
    env.respond(&failing_config, false, r#"{"error":"ai_unavailable"}"#);
    assert!(env.result().contains("Tente novamente"), "a failed generation offers a retry: {}", env.result());
    assert_eq!(env.prompt(current_form), "Try this", "the failed draft stays in the control");

    env.set_prompt(current_form, "Try this, revised");
    let retry = env.submit(current_form, Some("Seed"));
    assert_eq!(
        retry.parameters.get("prompt").map(value_text),
        Some("Try this, revised".to_string()),
        "the retry sends the changed text"
    );
    let retry_config = match retry.config {
        Some(config) => config,
        None => { assert!(false, "retry config missing"); unreachable!() },
    };
    env.respond(&retry_config, true, r#"{"response":"retry worked"}"#);
    assert_eq!(env.result(), "retry worked", "the retry reply populates the panel");
}
