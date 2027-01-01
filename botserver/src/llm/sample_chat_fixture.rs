//! Deterministic, sample-only Chat fixture provider (#4734, #4375).
//!
//! This is not a general LLM implementation. It is an explicit sample/test
//! fixture that answers only when the bot has `chat-fixture=1` configured and
//! is either the dedicated sample bot or the process opts in for a synthetic
//! test bot with `GB_CHAT_FIXTURE=1`. It sends no network request, uses no
//! credentials and returns deterministic, clearly labelled fixture replies
//! from the shared `botui/ui/suite/chat/fixtures/sample-chat.json` contract.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use botcore::shared::state::AppState;
use botlib::traits::LLMProvider;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::core::bot::pipeline::llm::error_classify;

/// Dedicated sample bot id (mirrors `botsampledata::sample::SAMPLE_BOT_ID`).
pub const SAMPLE_BOT_ID: Uuid =
    Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
pub const MODEL_ID: &str = "sample-chat-fixture";
pub const CONFIG_KEY: &str = "chat-fixture";
pub const DELAY_KEY: &str = "chat-fixture-delay-ms";
const ENV_KEY: &str = "GB_CHAT_FIXTURE";
const FIXTURE_JSON: &str =
    include_str!("../../../botui/ui/suite/chat/fixtures/sample-chat.json");

fn fixture() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        serde_json::from_str(FIXTURE_JSON).expect("sample chat fixture JSON is valid")
    })
}

/// Shared truthy parser for the config flag and environment opt-in.
pub fn flag(value: Option<&str>) -> bool {
    matches!(
        value.map(|raw| raw.trim().to_ascii_lowercase()).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

/// Pure activation gate. The explicit `chat-fixture` bot config is required;
/// without `GB_CHAT_FIXTURE=1` only the dedicated sample bot may use it, so a
/// real tenant bot cannot accidentally fake model answers.
pub fn is_active(bot_uuid: Uuid, configured: Option<&str>, env_override: bool) -> bool {
    flag(configured) && (bot_uuid == SAMPLE_BOT_ID || env_override)
}

pub fn env_enabled() -> bool {
    flag(std::env::var(ENV_KEY).ok().as_deref())
}

/// Whether the sample fixture provider is active for this bot.
pub fn active_for(state: &Arc<AppState>, bot_uuid: Uuid) -> bool {
    if bot_uuid.is_nil() {
        return false;
    }
    let cfg = botcore::config::ConfigManager::new(state.conn.clone());
    let configured = cfg.get_config(&bot_uuid, CONFIG_KEY, Some("")).ok();
    is_active(bot_uuid, configured.as_deref(), env_enabled())
}

/// Delay in milliseconds from the bot config. Absent/zero means no delay.
pub fn delay_ms_from(value: Option<&str>) -> u64 {
    value
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(0)
        .min(10_000)
}

/// The fixture provider for a bot, when explicitly gated on.
pub fn provider_for(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
) -> Option<(Arc<dyn LLMProvider>, String, String)> {
    if !active_for(state, bot_uuid) {
        return None;
    }
    let cfg = botcore::config::ConfigManager::new(state.conn.clone());
    let delay = delay_ms_from(cfg.get_config(&bot_uuid, DELAY_KEY, Some("")).ok().as_deref());
    Some((
        Arc::new(SampleChatFixtureProvider::new(delay)) as Arc<dyn LLMProvider>,
        String::new(),
        MODEL_ID.to_string(),
    ))
}

pub fn tool_name() -> String {
    fixture()["tool"]["name"]
        .as_str()
        .unwrap_or("sample_fixture_tool")
        .to_string()
}

pub fn tool_result() -> String {
    fixture()["tool"]["result"]
        .as_str()
        .unwrap_or("Sample fixture tool result.")
        .to_string()
}

pub fn is_fixture_tool(name: &str) -> bool {
    name == tool_name()
}

fn reply_prefix() -> &'static str {
    fixture()["reply"]["prefix"]
        .as_str()
        .unwrap_or("Sample fixture reply: ")
}

fn reply_suffix() -> &'static str {
    fixture()["reply"]["suffix"]
        .as_str()
        .unwrap_or(" (sample fixture; no external model was called)")
}

fn directive(name: &str) -> String {
    fixture()["directives"][name]
        .as_str()
        .unwrap_or("")
        .to_string()
}

/// Deterministic sample suggestions, localized in the user's own language.
/// The second chip is a real `invoke_tool` suggestion for the sample fixture
/// tool; the first is an ordinary message chip.
pub fn suggestions(locale: &botcore::i18n::Locale) -> Vec<botlib::models::Suggestion> {
    let tr = |key: &str, fallback: &str| {
        if botcore::i18n::has_message(key) {
            botcore::i18n::t(locale, key)
        } else {
            fallback.to_string()
        }
    };
    let notes = tr(
        "chat-fixture-suggestion-notes",
        "Summarize the sample notes",
    );
    let tool_label = tr(
        "chat-fixture-suggestion-tool",
        "Run the sample workspace tool",
    );
    let tool_description = tr(
        "chat-fixture-tool-description",
        "Check that the deterministic sample workspace tool answers locally without an external model.",
    );
    let action = json!({
        "type": "invoke_tool",
        "tool": tool_name(),
        "description": tool_description,
        "icon": "",
        "params": [],
    })
    .to_string();
    vec![
        botlib::models::Suggestion::new(notes).with_icon("📝"),
        botlib::models::Suggestion::new(tool_label)
            .with_action(action)
            .with_icon("🔧"),
    ]
}

pub fn destination() -> Value {
    json!({ "host": Value::Null, "scope": "machine" })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FixtureReply {
    Text(String),
    ToolCall(String),
    Error(String),
}

fn last_user_text(messages: &Value) -> String {
    messages
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .rev()
                .find(|item| item.get("role").and_then(Value::as_str) == Some("user"))
        })
        .and_then(|item| item.get("content").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn compact_snippet(text: &str) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = compact.trim();
    if trimmed.is_empty() {
        return "empty message".to_string();
    }
    let mut out: String = trimmed.chars().take(200).collect();
    if trimmed.chars().count() > 200 {
        out.push('…');
    }
    out
}

fn attachment_name(text: &str) -> Option<String> {
    const MARKER: &str = "[User attached a file stored at inbox/";
    let rest = text.split_once(MARKER)?.1;
    let end = rest.find(|ch: char| ch == ';' || ch == '\n' || ch == ']')?;
    let name = rest[..end].trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn followup_result(text: &str) -> Option<String> {
    const MARKER: &str = "The tool finished with this result:\n\n";
    let rest = text.split_once(MARKER)?.1;
    let end = rest.find("\n\n").unwrap_or(rest.len());
    let result = rest[..end].trim();
    (!result.is_empty()).then(|| result.to_string())
}

fn reply_for(messages: &Value) -> FixtureReply {
    let user = last_user_text(messages);
    if let Some(result) = followup_result(&user) {
        return FixtureReply::Text(format!(
            "{}tool returned: {}{}",
            reply_prefix(),
            compact_snippet(&result),
            reply_suffix()
        ));
    }
    let error_directive = directive("error");
    if !error_directive.is_empty() && user.contains(&error_directive) {
        return FixtureReply::Error(
            "fixture_error: deterministic sample chat fixture error".to_string(),
        );
    }
    let tool_directive = directive("tool");
    if !tool_directive.is_empty() && user.contains(&tool_directive) {
        return FixtureReply::ToolCall(
            json!({
                "__tool_call__": true,
                "name": tool_name(),
                "arguments": "{}",
            })
            .to_string(),
        );
    }
    if let Some(name) = attachment_name(&user) {
        return FixtureReply::Text(format!(
            "{}received attachment {}{}",
            reply_prefix(),
            name,
            reply_suffix()
        ));
    }
    FixtureReply::Text(format!(
        "{}{}{}",
        reply_prefix(),
        compact_snippet(&user),
        reply_suffix()
    ))
}

fn chunks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        if ch == ' ' {
            let end = index + ch.len_utf8();
            out.push(text[start..end].to_string());
            start = end;
        }
    }
    if start < text.len() {
        out.push(text[start..].to_string());
    }
    if out.is_empty() && !text.is_empty() {
        out.push(text.to_string());
    }
    out
}

#[derive(Debug, Clone)]
pub struct SampleChatFixtureProvider {
    delay_ms: u64,
    chunk_delay_ms: u64,
}

impl SampleChatFixtureProvider {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            delay_ms,
            chunk_delay_ms: if delay_ms > 0 { 35 } else { 0 },
        }
    }

    pub fn for_tests() -> Self {
        Self::new(0)
    }
}

#[async_trait]
impl LLMProvider for SampleChatFixtureProvider {
    async fn generate(
        &self,
        prompt: &str,
        config: &Value,
        _model: &str,
        _key: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let messages = if config.is_array() {
            config.clone()
        } else {
            json!([{ "role": "user", "content": prompt }])
        };
        match reply_for(&messages) {
            FixtureReply::Text(text) | FixtureReply::ToolCall(text) => Ok(text),
            FixtureReply::Error(error) => Err(Box::new(std::io::Error::other(error))),
        }
    }

    async fn generate_stream(
        &self,
        prompt: &str,
        config: &Value,
        tx: mpsc::Sender<String>,
        _model: &str,
        _key: &str,
        _tools: Option<&Vec<Value>>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let messages = if config.is_array() {
            config.clone()
        } else {
            json!([{ "role": "user", "content": prompt }])
        };
        let send = |chunk: String| {
            let tx = tx.clone();
            async move {
                tx.send(chunk).await.map_err(|error| {
                    let boxed: Box<dyn std::error::Error + Send + Sync> =
                        Box::new(std::io::Error::other(error));
                    boxed
                })
            }
        };
        if self.delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
        }
        match reply_for(&messages) {
            FixtureReply::Error(error) => {
                send(error_classify::sentinel_message(&error)).await?;
            }
            FixtureReply::ToolCall(call) => {
                send(call).await?;
            }
            FixtureReply::Text(text) => {
                for chunk in chunks(&text) {
                    if self.chunk_delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(self.chunk_delay_ms)).await;
                    }
                    send(chunk).await?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn collect(messages: Value) -> String {
        let provider = SampleChatFixtureProvider::for_tests();
        let (tx, mut rx) = mpsc::channel::<String>(128);
        provider
            .generate_stream("", &messages, tx, MODEL_ID, "", None)
            .await
            .expect("fixture stream");
        let mut out = String::new();
        while let Some(chunk) = rx.recv().await {
            out.push_str(&chunk);
        }
        out
    }

    #[test]
    fn gating_requires_explicit_config_and_sample_or_env_opt_in() {
        assert!(is_active(SAMPLE_BOT_ID, Some("1"), false));
        assert!(is_active(SAMPLE_BOT_ID, Some("true"), false));
        assert!(!is_active(SAMPLE_BOT_ID, Some("0"), true));
        assert!(!is_active(SAMPLE_BOT_ID, None, true));
        let other = Uuid::from_u128(0x1111);
        assert!(!is_active(other, Some("1"), false));
        assert!(is_active(other, Some("1"), true));
        assert!(!is_active(other, None, true));
        assert_eq!(delay_ms_from(Some("1500")), 1500);
        assert_eq!(delay_ms_from(Some("99999")), 10_000);
        assert_eq!(delay_ms_from(None), 0);
    }

    #[tokio::test]
    async fn normal_reply_is_deterministic_and_echoes_the_unique_turn() {
        let messages = json!([
            {"role":"system","content":"sample"},
            {"role":"user","content":"uc1 unique 4734"}
        ]);
        let first = collect(messages.clone()).await;
        let second = collect(messages).await;
        assert_eq!(first, second);
        assert!(first.contains("uc1 unique 4734"));
        assert!(first.starts_with("Sample fixture reply: "));
        assert!(first.contains("no external model was called"));
    }

    #[tokio::test]
    async fn attachment_reply_names_the_uploaded_file_without_reading_it() {
        let text = collect(json!([{
            "role":"user",
            "content":"Please review\n\n[User attached a file stored at inbox/notes.txt; size=12]"
        }]))
        .await;
        assert!(text.contains("received attachment notes.txt"));
    }

    #[tokio::test]
    async fn tool_directive_emits_a_real_tool_call_and_followup_answers_with_result() {
        let call = collect(json!([{"role":"user","content":"[fixture:tool] check"}]))
            .await;
        let parsed: Value = serde_json::from_str(&call).expect("tool call JSON");
        assert_eq!(parsed["__tool_call__"], true);
        assert_eq!(parsed["name"], tool_name());
        let followup = format!(
            "The tool finished with this result:\n\n{}\n\nAnswer now.",
            tool_result()
        );
        let final_text = collect(json!([
            {"role":"user","content":"[fixture:tool] check"},
            {"role":"assistant","content":call},
            {"role":"user","content":followup}
        ]))
        .await;
        assert!(final_text.contains("tool returned:"));
        assert!(final_text.contains("sample workspace is ready"));
    }

    #[tokio::test]
    async fn error_directive_uses_the_classified_error_sentinel() {
        let out = collect(json!([{"role":"user","content":"[fixture:error]"}]))
            .await;
        assert!(out.starts_with(error_classify::ERROR_SENTINEL));
        assert!(out.contains("fixture_error"));
    }

    #[test]
    fn suggestions_are_localized_and_tool_chip_invokes_the_fixture_tool() {
        let _ = botcore::i18n::init_i18n(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../botlib/locales"
        ));
        let en = suggestions(&botcore::i18n::Locale::new("en").expect("en"));
        let pt = suggestions(&botcore::i18n::Locale::new("pt-BR").expect("pt-BR"));
        assert_eq!(en.len(), 2);
        assert_ne!(en[0].text, pt[0].text);
        assert_eq!(en[0].text, "Summarize the sample notes");
        assert_eq!(pt[0].text, "Resuma as notas de exemplo");
        let action: Value =
            serde_json::from_str(en[1].action.as_deref().expect("tool action")).expect("json");
        assert_eq!(action["type"], "invoke_tool");
        assert_eq!(action["tool"], tool_name());
    }
}
