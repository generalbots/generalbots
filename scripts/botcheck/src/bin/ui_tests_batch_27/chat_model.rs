//! In-memory Chat handoff model (#3490), reimplemented from
//! `suite/js/entity-chat.js`.

#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    pub source: String,
    pub context: String,
    pub question: String,
}

#[derive(Debug)]
pub struct HandoffResult {
    pub ok: bool,
    pub reason: Option<String>,
    pub payload: Option<Payload>,
}

pub enum Access {
    Allow,
    Deny(Option<String>),
}

pub struct ChatEnv {
    pub input_value: String,
    pub dispatched_input: Option<String>,
    pub send_calls: usize,
    pub ask_about_present: bool,
    pub delivered: Option<Payload>,
}

impl ChatEnv {
    pub fn new(input_value: &str) -> Self {
        Self {
            input_value: input_value.to_string(),
            dispatched_input: None,
            send_calls: 0,
            ask_about_present: false,
            delivered: None,
        }
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn collapse_whitespace(value: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in value.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn clean_line(value: Option<&str>, strip_mentions: bool) -> String {
    let mut cleaned = String::new();
    for ch in value.unwrap_or("").chars() {
        let code = ch as u32;
        let forbidden = code <= 0x1f
            || code == 0x7f
            || (strip_mentions && matches!(ch, '@' | '<' | '>'))
            || (0x202a..=0x202e).contains(&code)
            || (0x2066..=0x2069).contains(&code);
        if forbidden {
            cleaned.push(' ');
        } else {
            cleaned.push(ch);
        }
    }
    truncate_chars(&collapse_whitespace(&cleaned), 240)
}

pub fn context_line(value: Option<&str>) -> String {
    clean_line(value, true)
}

pub fn question_line(value: Option<&str>) -> String {
    clean_line(value, false)
}

fn insert_draft(env: &mut ChatEnv, text: &str, placement: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let previous = env.input_value.clone();
    if previous.contains(text) {
        return false;
    }
    if previous.trim().is_empty() {
        env.input_value = text.to_string();
    } else if placement == "above" {
        env.input_value = format!("{text}\n{previous}");
    } else {
        let trimmed = previous.trim_end();
        env.input_value = format!("{trimmed}\n{text}");
    }
    env.dispatched_input = Some("input".to_string());
    true
}

pub fn handoff(
    source: &str,
    context: &str,
    question: &str,
    no_navigate: bool,
    access: Access,
    env: &mut ChatEnv,
) -> HandoffResult {
    let payload = Payload {
        source: truncate_chars(&context_line(Some(source)), 120),
        context: context_line(Some(context)),
        question: question_line(Some(question)),
    };
    if payload.context.is_empty() && payload.question.is_empty() {
        return HandoffResult {
            ok: false,
            reason: Some("Write a question first.".to_string()),
            payload: None,
        };
    }
    if let Access::Deny(message) = access {
        return HandoffResult {
            ok: false,
            reason: Some(message.unwrap_or_else(|| {
                "This selection is no longer available. Choose it again to ask about it."
                    .to_string()
            })),
            payload: None,
        };
    }
    if no_navigate {
        return HandoffResult {
            ok: true,
            reason: None,
            payload: Some(payload),
        };
    }
    if env.ask_about_present {
        env.delivered = Some(payload.clone());
    } else {
        let mut value = String::new();
        if !payload.context.is_empty() {
            value.push_str(&format!("Context: {}", payload.context));
        }
        if !payload.question.is_empty() {
            if !value.is_empty() {
                value.push('\n');
            }
            value.push_str(&payload.question);
        }
        if !value.is_empty() {
            insert_draft(env, &value, "above");
        }
    }
    HandoffResult {
        ok: true,
        reason: None,
        payload: Some(payload),
    }
}
