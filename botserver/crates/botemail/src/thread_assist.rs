//! Contextual help for a mail conversation (#3486).
//!
//! "Ask about thread", "Summarize", "Find commitments" and "Draft reply" all
//! start from an editable intent and reference. The scope is the set of message
//! ids the reader selected and is resolved against the caller's own mailboxes on
//! every request. Bcc, tracking rows, hidden recipients and unselected
//! attachments are never part of the text handed to the helper.

use std::sync::Arc;

use crate::conversation_store::StoredMessage;
use crate::models::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistMode {
    Ask,
    Summarize,
    Commitments,
    Draft,
}

impl AssistMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ask" => Some(Self::Ask),
            "summarize" | "summary" => Some(Self::Summarize),
            "commitments" => Some(Self::Commitments),
            "draft" | "draft-reply" => Some(Self::Draft),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Summarize => "summarize",
            Self::Commitments => "commitments",
            Self::Draft => "draft",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Self::Ask => "Answer the reader's question using only these messages.",
            Self::Summarize => {
                "Summarise the selected messages in at most five short bullets. Name decisions and open questions."
            }
            Self::Commitments => {
                "List explicit commitments made in these messages, one per line, with who made it. Do not infer intentions."
            }
            Self::Draft => {
                "Draft a short reply to the newest message. Do not promise anything the thread does not state."
            }
        }
    }
}

pub struct AssistScope {
    /// Plain text of the selected messages, in thread order.
    pub text: String,
    /// Human-readable reference shown above the answer.
    pub reference: String,
    pub selected: usize,
}

/// Picks the messages in scope. An empty selection means "the newest message",
/// never the whole mailbox; ids not present in the thread are ignored.
pub fn scope(messages: &[StoredMessage], selected_ids: &[uuid::Uuid]) -> AssistScope {
    let chosen: Vec<&StoredMessage> = if selected_ids.is_empty() {
        messages.last().into_iter().collect()
    } else {
        messages
            .iter()
            .filter(|message| selected_ids.contains(&message.id))
            .collect()
    };
    let mut text = String::new();
    let mut reference: Vec<String> = Vec::new();
    for message in &chosen {
        let body = message.body_text.clone().unwrap_or_default();
        let trimmed = strip_quotes(&body);
        if !trimmed.trim().is_empty() {
            text.push_str(&format!(
                "From {} at {}:\n{}\n\n",
                message.from_address,
                message.received_at.to_rfc3339(),
                trimmed.trim()
            ));
        }
        reference.push(format!(
            "{} · {}",
            message.received_at.format("%Y-%m-%d %H:%M"),
            message.from_address
        ));
    }
    AssistScope {
        text,
        reference: reference.join("; "),
        selected: chosen.len(),
    }
}

/// Removes the quoted tail so the helper reasons about the new text only.
fn strip_quotes(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with('>') {
            break;
        }
        if line.trim_start().starts_with("On ") && line.trim_end().ends_with("wrote:") {
            break;
        }
        kept.push(line);
    }
    kept.join("\n")
}

/// Deterministic answer used when no model is configured. It is intentionally
/// conservative: extractive bullets and commitments, never a guess.
pub fn offline_answer(mode: AssistMode, scope: &AssistScope, intent: &str) -> String {
    match mode {
        AssistMode::Summarize => summarize(&scope.text),
        AssistMode::Commitments => {
            let items = commitments(&scope.text);
            if items.is_empty() {
                "No explicit commitment was found in the selected messages.".to_string()
            } else {
                let mut out = String::from("Commitments found:\n");
                for item in items {
                    out.push_str(&format!("- {item}\n"));
                }
                out
            }
        }
        AssistMode::Draft => {
            let sender = scope
                .reference
                .rsplit(" · ")
                .next()
                .unwrap_or("there")
                .split('@')
                .next()
                .unwrap_or("there");
            format!(
                "Hello {sender},\n\nThank you for your message. I have reviewed the points below and will reply with the details.\n\nBest regards"
            )
        }
        AssistMode::Ask => {
            if intent.trim().is_empty() {
                summarize(&scope.text)
            } else {
                let first = first_sentences(&scope.text, 3);
                format!("About \"{}\":\n\n{first}", intent.trim())
            }
        }
    }
}

fn summarize(text: &str) -> String {
    let sentences = sentences(text);
    if sentences.is_empty() {
        return "The selected messages have no readable text.".to_string();
    }
    let mut out = String::from("Summary:\n");
    for sentence in sentences.iter().take(5) {
        out.push_str(&format!("- {sentence}\n"));
    }
    out
}

fn first_sentences(text: &str, count: usize) -> String {
    sentences(text)
        .into_iter()
        .take(count)
        .collect::<Vec<_>>()
        .join(" ")
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(['.', '!', '?', '\n']) {
        let sentence = raw.trim();
        if sentence.len() >= 12 && !sentence.eq_ignore_ascii_case("best regards") {
            out.push(format!("{sentence}."));
        }
    }
    out
}

fn commitments(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for sentence in sentences(text) {
        let lowered = sentence.to_ascii_lowercase();
        let marker = [
            "will ",
            "i'll ",
            "we'll ",
            "by ",
            "deadline",
            "due ",
            "confirm",
            "send ",
            "until ",
        ]
        .iter()
        .any(|needle| lowered.contains(needle));
        if marker && !out.iter().any(|existing| existing == &sentence) {
            out.push(sentence);
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

/// Calls the model with the masked, selected text. Any failure falls back to
/// the deterministic answer; the caller always gets a reviewable card.
pub async fn answer(
    state: &Arc<AppState>,
    mode: AssistMode,
    scope: &AssistScope,
    intent: &str,
    reference: &str,
) -> (String, bool) {
    let ai_allowed = (state.secrets_provider)("email-thread-ai")
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let configured = std::env::var("BOT_EMAIL_LLM_URL")
        .map(|url| !url.trim().is_empty())
        .unwrap_or(false);
    if ai_allowed && configured {
        match call_llm(mode, scope, intent, reference).await {
            Ok(text) if !text.trim().is_empty() => return (text, true),
            Ok(_) => log::warn!("Thread assistant returned an empty answer; using the offline card"),
            Err(error) => log::warn!("Thread assistant unavailable: {error}"),
        }
    }
    (offline_answer(mode, scope, intent), false)
}

async fn call_llm(
    mode: AssistMode,
    scope: &AssistScope,
    intent: &str,
    reference: &str,
) -> Result<String, String> {
    let url = std::env::var("BOT_EMAIL_LLM_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "no LLM URL".to_string())?;
    let model = std::env::var("BOT_EMAIL_LLM_MODEL").unwrap_or_else(|_| "default".to_string());
    let system = "You help read an e-mail thread. Use only the supplied messages. Never infer \
                  personality, emotions or mental health. Never invent facts, people or dates. \
                  Never mention tracking data or hidden recipients.";
    let prompt = format!(
        "{}\nReader intent: {}\nReference: {}\nMessages:\n{}\n\nReturn short plain text.",
        mode.instruction(),
        intent.trim(),
        reference,
        scope.text
    );
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt}
            ],
            "max_tokens": 700,
            "temperature": 0.2,
        }))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let raw = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!("model answered {status}"));
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
        if let Some(content) = value
            .get("choices")
            .and_then(|choices| choices.get(0))
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(|content| content.as_str())
        {
            return Ok(content.trim().to_string());
        }
    }
    Ok(raw.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn message(id: Uuid, from: &str, body: &str) -> StoredMessage {
        StoredMessage {
            id,
            account_id: Uuid::nil(),
            folder: "INBOX".to_string(),
            message_id_header: None,
            in_reply_to: None,
            subject: "Budget".to_string(),
            normalized_subject: "budget".to_string(),
            from_address: from.to_string(),
            to_addresses: None,
            body_text: Some(body.to_string()),
            body_html: None,
            uid: 0,
            has_attachments: false,
            is_read: true,
            is_flagged: false,
            received_at: Utc::now(),
        }
    }

    fn scope_with() -> AssistScope {
        let messages = vec![
            message(Uuid::from_u128(1), "ana@example.com", "Hello. I will send the budget by Friday."),
            message(
                Uuid::from_u128(2),
                "me@example.com",
                "Thanks. Please confirm the total.\n\n> old quoted text",
            ),
        ];
        scope(&messages, &[Uuid::from_u128(1), Uuid::from_u128(2)])
    }

    #[test]
    fn the_scope_uses_only_the_selected_messages() {
        let messages = vec![
            message(Uuid::from_u128(1), "ana@example.com", "First"),
            message(Uuid::from_u128(2), "bob@example.com", "Second"),
        ];
        let chosen = scope(&messages, &[Uuid::from_u128(2)]);
        assert_eq!(chosen.selected, 1);
        assert!(chosen.text.contains("Second"));
        assert!(!chosen.text.contains("First"));
    }

    #[test]
    fn quoted_text_is_not_part_of_the_scope() {
        let chosen = scope_with();
        assert!(!chosen.text.contains("old quoted text"));
    }

    #[test]
    fn commitments_are_extractive_and_never_invented() {
        let chosen = scope_with();
        let answer = offline_answer(AssistMode::Commitments, &chosen, "");
        assert!(answer.contains("send the budget by Friday"), "{answer}");
        assert!(!answer.contains("guarantee"), "{answer}");
    }

    #[test]
    fn a_missing_selection_falls_back_to_the_newest_message() {
        let messages = vec![
            message(Uuid::from_u128(1), "ana@example.com", "First message"),
            message(Uuid::from_u128(2), "bob@example.com", "Second message"),
        ];
        let chosen = scope(&messages, &[]);
        assert_eq!(chosen.selected, 1);
        assert!(chosen.text.contains("Second message"));
    }

    #[test]
    fn every_mode_has_a_stable_name() {
        for mode in [
            AssistMode::Ask,
            AssistMode::Summarize,
            AssistMode::Commitments,
            AssistMode::Draft,
        ] {
            assert_eq!(AssistMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(AssistMode::parse("unknown"), None);
    }
}
