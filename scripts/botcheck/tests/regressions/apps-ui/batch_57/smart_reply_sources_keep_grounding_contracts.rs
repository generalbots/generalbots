use super::mail_model::{prepare, Message, Prepared};
use super::support::{read, regex, require_absent, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn status_html(message: &str, error: bool) -> String {
    let class = if error {
        "smart-reply-status is-error"
    } else {
        "smart-reply-status"
    };
    format!(
        r#"<div class="{class}" role="status" aria-live="polite">{}</div>"#,
        escape_text(message)
    )
}

#[derive(Clone, Debug)]
struct MailContainer {
    subject: String,
    body: String,
    inner_html: String,
}

#[derive(Clone, Debug)]
struct FetchCall {
    url: String,
    body: Value,
}

#[derive(Clone, Debug)]
struct PendingReply {
    email_id: String,
    prepared: Prepared,
    ok: bool,
    status: u16,
    suggestions: Vec<String>,
}

struct MailEnv {
    containers: BTreeMap<String, MailContainer>,
    calls: Vec<FetchCall>,
    pending: Vec<PendingReply>,
    response_ok: bool,
    response_status: u16,
    response_suggestions: Vec<String>,
}

impl MailEnv {
    fn new() -> Self {
        Self {
            containers: BTreeMap::new(),
            calls: Vec::new(),
            pending: Vec::new(),
            response_ok: true,
            response_status: 200,
            response_suggestions: vec!["Grounded suggestion.".to_string()],
        }
    }

    fn add(&mut self, id: &str, subject: &str, body: &str) {
        self.containers.insert(
            format!("smart-reply-{id}"),
            MailContainer {
                subject: subject.to_string(),
                body: body.to_string(),
                inner_html: String::new(),
            },
        );
    }

    fn respond(&mut self, ok: bool, status: u16, suggestions: &[&str]) {
        self.response_ok = ok;
        self.response_status = status;
        self.response_suggestions = suggestions.iter().map(|item| (*item).to_string()).collect();
    }

    fn container(&self, id: &str) -> &MailContainer {
        let key = format!("smart-reply-{id}");
        match self.containers.get(&key) {
            Some(container) => container,
            None => { assert!(false, "missing container {key}"); unreachable!() },
        }
    }

    fn show_suggestions(&mut self, id: &str, suggestions: &[String], generic: bool) {
        let label = if generic {
            "Reply templates"
        } else {
            "Smart replies"
        };
        let mut chips = String::new();
        for (index, suggestion) in suggestions.iter().enumerate() {
            chips.push_str(&format!(
                r#"<button type="button" class="smart-reply-chip" onclick="useSmartReply('{}', 's{}')">{}</button>"#,
                escape_text(suggestion),
                index + 1,
                escape_text(suggestion)
            ));
        }
        let html = format!(
            r#"<div class="smart-reply-label">{label}</div>{chips}"#
        );
        if let Some(container) = self.containers.get_mut(&format!("smart-reply-{id}")) {
            container.inner_html = html;
        }
    }

    fn show_unavailable(&mut self, id: &str) {
        let html = status_html(
            "Smart reply unavailable. Write a reply or try again.",
            true,
        );
        if let Some(container) = self.containers.get_mut(&format!("smart-reply-{id}")) {
            container.inner_html = html;
        }
    }

    fn load_smart_replies(&mut self, id: &str) {
        let prepared = match self.containers.get(&format!("smart-reply-{id}")) {
            Some(container) => prepare(&Message {
                subject: container.subject.clone(),
                body: container.body.clone(),
                attachments: Vec::new(),
            }),
            None => return,
        };
        if !prepared.available {
            self.show_unavailable(id);
            return;
        }
        if let Some(container) = self.containers.get_mut(&format!("smart-reply-{id}")) {
            container.inner_html = status_html("Preparing suggestions…", false);
        }
        self.calls.push(FetchCall {
            url: "/api/ai/generate-reply".to_string(),
            body: json!({ "email_id": id, "context": prepared.prompt.clone() }),
        });
        self.pending.push(PendingReply {
            email_id: id.to_string(),
            prepared,
            ok: self.response_ok,
            status: self.response_status,
            suggestions: self.response_suggestions.clone(),
        });
    }

    fn settle(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for item in pending {
            let model_ok = item.ok && item.status == 200 && !item.suggestions.is_empty();
            if model_ok {
                self.show_suggestions(&item.email_id, &item.suggestions, false);
            } else if !item.prepared.suggestions.is_empty() {
                self.show_suggestions(
                    &item.email_id,
                    &item.prepared.suggestions,
                    true,
                );
            } else {
                self.show_unavailable(&item.email_id);
            }
        }
    }
}

fn message(subject: &str, body: &str) -> Message {
    Message {
        subject: subject.to_string(),
        body: body.to_string(),
        attachments: Vec::new(),
    }
}

fn tail_words(body: &str) -> String {
    let words: Vec<&str> = body.split(' ').collect();
    let start = words.len().saturating_sub(4);
    words[start..].join(" ")
}

#[test]
fn smart_reply_sources_keep_grounding_contracts() {
    let builder = read("botui/ui/suite/mail/modules/05a_smart_reply.js");
    require_text(&builder, "window.GBMailSmartReply = {", "builder registers API");
    require_text(&builder, "prepare: prepare,", "prepare exposed");
    require_text(&builder, "load: load,", "load exposed");
    require_text(&builder, "use: use,", "use exposed");
    require_text(&builder, "var MAX_SUBJECT = 200;", "subject bound");
    require_text(&builder, "var MAX_BODY = 1600;", "body bound");
    require_text(&builder, "stripQuoted(clean(message && message.body))", "quoted history stripped");
    require_text(&builder, r#"Task: " + INSTRUCTIONS[intent]"#, "intent-specific instruction");
    require_text(&builder, "Language: write every suggestion in ", "language instruction");
    require_text(&builder, "\"pt-BR\": \"Portuguese (Brazil)\"", "language name marker");
    require_text(&builder, "reason: \"no_intent\"", "explicit unavailable reason");
    require_text(&builder, "\"mail-smart-reply-preparing\", \"Preparing suggestions…\"", "progress status");
    require_text(&builder, "\"mail-smart-reply-templates\", \"Reply templates\"", "fallback label");
    require_text(&builder, "\"mail-smart-reply-unavailable\",", "unavailable label");
    require_text(&builder, "showSuggestions(container, prepared.suggestions, true, source);", "fallback templates rendered");
    require_text(&builder, "fetch(\"/api/ai/generate-reply\",", "reply endpoint");
    require_text(&builder, "body: JSON.stringify({ email_id: emailId, context: prepared.prompt })", "grounded request body");
    require_absent(&builder, r"get back to you shortly", "no generic promise in fallback copy");
    let extras = read("botui/ui/suite/mail/modules/05_init_extras.js");
    require_text(&extras, "window.GBMailSmartReply.load(emailId);", "extra module delegates load");
    require_text(&extras, "window.GBMailSmartReply.use(text, sourceId);", "extra module delegates use");
}

#[test]
fn four_unrelated_messages_get_distinct_grounded_intents_and_prompts() {
    let messages = [
        (
            "question",
            "Question about the Q3 numbers",
            "Hi Ana, can you explain why the Q3 revenue line is lower than Q2? Thanks.",
        ),
        (
            "scheduling",
            "Friday meeting",
            "Please confirm Friday at 10:00 for the planning meeting.",
        ),
        (
            "thanks",
            "Thanks",
            "Thank you for the quick review — much appreciated.",
        ),
        (
            "data_request",
            "Q3 report",
            "Could you send the Q3 report and the raw figures by Friday?",
        ),
    ];
    let mut prepared: BTreeMap<&str, Prepared> = BTreeMap::new();
    for (name, subject, body) in messages {
        let result = prepare(&message(subject, body));
        assert_eq!(result.intent, name, "{name} intent is detected");
        assert_eq!(result.language, "en", "{name} language is detected");
        assert!(result.available, "{name} is available");
        assert!(result.prompt.chars().count() > 200, "{name} prompt is substantial");
        assert!(
            result.prompt.contains(&tail_words(body)),
            "{name} prompt carries the actual message text"
        );
        prepared.insert(name, result);
    }
    let prompts: Vec<&str> = prepared.values().map(|item| item.prompt.as_str()).collect();
    let unique: std::collections::BTreeSet<&str> = prompts.iter().copied().collect();
    assert_eq!(unique.len(), 4, "the four prompts are distinct");
    let tasks = [
        ("question", "Task: Answer the sender's question"),
        ("scheduling", "Task: Respond to the proposed time"),
        ("thanks", "Task: Acknowledge the thanks"),
        ("data_request", "Task: Name the requested item"),
    ];
    for (name, phrase) in tasks {
        let prompt = match prepared.get(name) {
            Some(item) => &item.prompt,
            None => { assert!(false, "missing prepared {name}"); unreachable!() },
        };
        assert!(prompt.contains(phrase), "{name} prompt uses its own instruction");
    }
    let names: Vec<&str> = prepared.keys().copied().collect();
    for name in &names {
        for other in &names {
            if name != other {
                let left = match prepared.get(name) {
                    Some(item) => &item.prompt,
                    None => continue,
                };
                let right = match prepared.get(other) {
                    Some(item) => &item.prompt,
                    None => continue,
                };
                assert_ne!(left, right, "{name} and {other} must not share a prompt");
            }
        }
    }

    let mut fallback_signatures = std::collections::BTreeSet::new();
    let generic_promise = regex(r"(?i)get back to you shortly|take a look and follow up");
    for (name, item) in &prepared {
        assert_eq!(item.suggestions.len(), 3, "{name} has three fallback suggestions");
        assert!(item.generic, "{name} fallback is labelled generic");
        let signature = match serde_json::to_string(&item.suggestions) {
            Ok(text) => text,
            Err(error) => { assert!(false, "serialize suggestions: {error}"); unreachable!() },
        };
        fallback_signatures.insert(signature);
        for suggestion in &item.suggestions {
            assert!(
                !generic_promise.is_match(suggestion),
                "{name} fallback is not the old generic promise: {suggestion}"
            );
        }
    }
    assert_eq!(fallback_signatures.len(), 4, "the four fallback suggestion sets are distinct");
}

#[test]
fn no_intent_and_portuguese_language_are_explicit() {
    let none = prepare(&message(
        "Office closure",
        "The office will be closed on the 25th.",
    ));
    assert_eq!(none.intent, "none", "unclassified message has no intent");
    assert!(!none.available, "unclassified message is unavailable");
    assert_eq!(none.reason, Some("no_intent".to_string()), "unavailable reason is explicit");
    assert!(none.suggestions.is_empty(), "unclassified message has no template suggestions");
    assert_eq!(none.prompt, "", "unclassified message has no prompt");

    let portuguese = prepare(&message(
        "Reunião de planejamento",
        "Podemos confirmar sexta às 10h?",
    ));
    assert_eq!(portuguese.intent, "scheduling", "Portuguese scheduling is detected");
    assert_eq!(portuguese.language, "pt-BR", "Portuguese is detected");
    assert!(
        portuguese.prompt.contains("Portuguese (Brazil)"),
        "the prompt tells the model to answer in Portuguese"
    );
}

#[test]
fn client_posts_grounded_prompt_and_failure_shows_labelled_templates() {
    let mut env = MailEnv::new();
    env.add(
        "q",
        "Question about the Q3 numbers",
        "Hi Ana, can you explain why the Q3 revenue line is lower than Q2? Thanks.",
    );
    env.load_smart_replies("q");
    assert!(
        env.container("q").inner_html.contains("Preparing suggestions"),
        "the status region announces progress before the request"
    );
    env.settle();
    assert_eq!(env.calls.len(), 1, "one request for the question");
    assert_eq!(env.calls[0].url, "/api/ai/generate-reply", "reply endpoint used");
    assert_eq!(env.calls[0].body["email_id"], json!("q"), "the email id is preserved");
    let question_context = match env.calls[0].body.get("context").and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => { assert!(false, "missing context"); unreachable!() },
    };
    assert!(question_context.contains("Q3 revenue"), "the question prompt is grounded");

    env.add(
        "s",
        "Friday meeting",
        "Please confirm Friday at 10:00 for the planning meeting.",
    );
    env.load_smart_replies("s");
    env.settle();
    assert_eq!(env.calls.len(), 2, "one request for the scheduling message");
    let scheduling_context = match env.calls[1].body.get("context").and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => { assert!(false, "missing scheduling context"); unreachable!() },
    };
    assert!(
        scheduling_context.contains("confirm Friday"),
        "the scheduling prompt is grounded"
    );
    assert_ne!(question_context, scheduling_context, "opposite messages send different prompts");

    env.add(
        "t",
        "Thanks",
        "Thank you for the quick review — much appreciated.",
    );
    env.respond(false, 503, &[]);
    env.load_smart_replies("t");
    env.settle();
    let thanks_html = env.container("t").inner_html.clone();
    assert!(thanks_html.contains("Reply templates"), "fallback is labelled Reply templates");
    assert!(
        thanks_html.contains("You&#39;re welcome.") || thanks_html.contains("You're welcome."),
        "the thanks fallback suggestion is rendered"
    );
    assert!(
        !thanks_html.contains("get back to you shortly"),
        "no generic promise is shown"
    );

    env.add(
        "n",
        "Office closure",
        "The office will be closed on the 25th.",
    );
    let before = env.calls.len();
    env.load_smart_replies("n");
    env.settle();
    assert_eq!(env.calls.len(), before, "no model call for a message with no intent");
    assert!(
        env.container("n").inner_html.contains("Smart reply unavailable"),
        "the no-intent message explains that suggestions are unavailable"
    );
}

#[test]
fn prompt_is_bounded_and_excludes_attachments_and_quoted_history() {
    let quoted_detail = "Quoted detail. ".repeat(400);
    let long_body = format!(
        "Please send the report. {quoted_detail}\n> On Monday Ana wrote:\n> old reply\n"
    );
    let mut msg = message("Report", &long_body);
    msg.attachments = vec!["secret.xlsx".to_string()];
    let bounded = prepare(&msg);
    assert!(
        bounded.prompt.chars().count() < 2600,
        "the prompt stays bounded: {}",
        bounded.prompt.chars().count()
    );
    assert!(
        !bounded.prompt.contains("secret.xlsx"),
        "attachments are excluded"
    );
    assert!(
        !bounded.prompt.contains("old reply"),
        "quoted history is excluded"
    );
}
