//! Deterministic, sample-branch-scoped Chat MVP fixture (#4734, #4375).
//!
//! Seeds two synthetic conversations for the primary sample user (one with an
//! attachment reference), plus the sample bot's explicit no-paid-LLM fixture
//! configuration. The copy comes from the shared Chat fixture JSON, so the
//! server stub, the seeded transcript and the offline runtime tests cannot
//! drift. Reruns are idempotent: ids are UUIDv5 values derived from the branch
//! and every insert is conflict-guarded. Real tenants are never touched and no
//! external model, network call or outbound send is involved.

use super::*;
use diesel::sql_types::Jsonb;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// Fixed namespace for the Chat sample fixture (not a secret).
pub(crate) const CHAT_FIXTURE_NAMESPACE: Uuid =
    Uuid::from_u128(0x4734_0000_0000_4000_8000_0000_0000_0004);

/// Shared with `botserver/src/llm/sample_chat_fixture.rs` and the offline tests.
const CHAT_FIXTURE_JSON: &str =
    include_str!("../../../../../botui/ui/suite/chat/fixtures/sample-chat.json");
const MESSAGE_META_SEPARATOR: &str = "\u{0}GB_META\u{0}";

fn fixture() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        serde_json::from_str(CHAT_FIXTURE_JSON).expect("sample chat fixture JSON is valid")
    })
}

/// The sample attachment name, MIME type and deterministic text bytes.
pub(crate) fn chat_fixture_attachment() -> (String, String, Vec<u8>) {
    let attachment = &fixture()["attachment"];
    let name = attachment["name"].as_str().unwrap_or("sample-chat-notes.txt");
    let mime = attachment["mime"].as_str().unwrap_or("text/plain");
    let content = attachment["content"]
        .as_str()
        .unwrap_or("Sample chat fixture attachment.\n");
    (name.to_string(), mime.to_string(), content.as_bytes().to_vec())
}

fn chat_fixture_delay_ms() -> String {
    fixture()["delayed_reply"]["delay_ms"]
        .as_u64()
        .or_else(|| fixture()["delay_ms"].as_u64())
        .unwrap_or(1500)
        .to_string()
}

/// Deterministic conversation id for one branch and conversation key.
pub(crate) fn chat_conversation_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &CHAT_FIXTURE_NAMESPACE,
        format!("chat:{branch_id}:conversation:{key}").as_bytes(),
    )
}

/// Deterministic message id inside a fixture conversation.
pub(crate) fn chat_message_id(conversation_id: Uuid, index: i32) -> Uuid {
    Uuid::new_v5(
        &CHAT_FIXTURE_NAMESPACE,
        format!("chat:{conversation_id}:message:{index}").as_bytes(),
    )
}

/// Deterministic sample-bot config row id.
pub(crate) fn chat_config_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &CHAT_FIXTURE_NAMESPACE,
        format!("chat:{branch_id}:config:{key}").as_bytes(),
    )
}

/// One localized conversation from the shared fixture JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChatFixtureConversation {
    pub key: String,
    pub title: String,
    pub user: String,
    pub assistant: String,
}

fn localized(entry: &Value, field: &str, locale: &str) -> String {
    let Some(map) = entry.get(field).and_then(Value::as_object) else {
        return String::new();
    };
    let wanted = locale.trim();
    let matches = |code: &str| {
        code.eq_ignore_ascii_case(wanted)
            || (code.eq_ignore_ascii_case("pt-BR") && wanted.eq_ignore_ascii_case("pt"))
            || (code.eq_ignore_ascii_case("zh-CN") && wanted.eq_ignore_ascii_case("zh"))
    };
    map.iter()
        .find(|(code, _)| matches(code.as_str()))
        .and_then(|(_, value)| value.as_str())
        .or_else(|| map.get("en").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

/// Localized sample copy for every locale in the shared fixture.
pub(crate) fn chat_fixture_copy(locale: &str) -> Vec<ChatFixtureConversation> {
    fixture()["conversations"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|entry| ChatFixtureConversation {
            key: entry["key"].as_str().unwrap_or("").to_string(),
            title: localized(entry, "title", locale),
            user: localized(entry, "user", locale),
            assistant: localized(entry, "assistant", locale),
        })
        .collect()
}

/// User-visible message body plus the attachment metadata trailer the Chat
/// history endpoint decodes (same separator as `message_meta::encode`).
fn stored_message_content(
    conversation: &ChatFixtureConversation,
    attachment_name: Option<(&str, &str, usize)>,
) -> String {
    let Some((name, mime, size)) = attachment_name else {
        return conversation.user.clone();
    };
    let meta = json!({
        "attachments": [{
            "name": name,
            "type": mime,
            "size": size,
            "drive_path": format!("inbox/{name}"),
        }]
    });
    format!(
        "{}\n{MESSAGE_META_SEPARATOR}{}",
        conversation.user,
        serde_json::to_string(&meta).unwrap_or_else(|_| "{}".to_string())
    )
}

fn encrypt_message(content: &str, bot_id: Uuid) -> Result<String, String> {
    let master_key = botsecurity_crypto::encryption::load_master_encryption_key();
    let scope_key =
        botsecurity_crypto::encryption::derive_scope_key(&master_key, "message", &bot_id);
    botsecurity_crypto::encryption::encrypt_field(content, &scope_key)
        .map_err(|error| format!("chat fixture message encrypt: {error}"))
}

#[derive(diesel::QueryableByName)]
struct LocaleRow {
    #[diesel(sql_type = Nullable<Text>)]
    locale: Option<String>,
}

fn sample_user_locale(conn: &mut PgConnection, s: &Scopes) -> String {
    sql_query(
        "SELECT preference_value #>> '{}' AS locale FROM user_preferences \
         WHERE user_id = $1 AND preference_key = 'locale' LIMIT 1",
    )
    .bind::<SqlUuid, _>(s.user_id)
    .get_result::<LocaleRow>(conn)
    .ok()
    .and_then(|row| row.locale)
    .filter(|value| !value.trim().is_empty())
    .unwrap_or_else(|| "en".to_string())
}

fn seed_conversation(
    conn: &mut PgConnection,
    s: &Scopes,
    conversation: &ChatFixtureConversation,
    attachment: &(String, String, Vec<u8>),
) -> Result<(), String> {
    let conversation_id = chat_conversation_id(s.branch_id, &conversation.key);
    let data = json!({
        "sample_chat_fixture": "chat",
        "sample_chat_fixture_version": 1,
        "conversation_key": conversation.key,
    });
    sql_query(
        "INSERT INTO user_sessions \
         (id, user_id, bot_id, title, answer_mode, context_data, current_tool, message_count, \
          total_tokens, created_at, updated_at, last_activity, tenant_id, active_email_account_id, \
          branch_id, session_id, data, expires_at, locked, lock_pin_hash) \
         VALUES ($1, $2, $3, $4, 0, '{}'::jsonb, NULL, 2, 0, \
                 NOW(), NOW(), NOW(), (SELECT tenant_id FROM branches WHERE id = $5), \
                 NULL, $5, $6, $7::jsonb, NULL, false, NULL) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(conversation_id)
    .bind::<Text, _>(&s.user_str)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Text, _>(&conversation.title)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>("")
    .bind::<Jsonb, _>(data)
    .execute(conn)
    .map_err(|error| format!("chat fixture session {}: {error}", conversation.key))?;

    let attachment_ref = (conversation.key == "attachment")
        .then(|| (attachment.0.as_str(), attachment.1.as_str(), attachment.2.len()));
    let user_content = stored_message_content(conversation, attachment_ref);
    let rows: [(i32, i32, &str); 2] = [
        (1, 0, user_content.as_str()),
        (2, 1, conversation.assistant.as_str()),
    ];
    for (role, index, content) in rows {
        let encrypted = encrypt_message(content, s.bot_id)?;
        let id = chat_message_id(conversation_id, index);
        let tokens = i32::try_from(content.chars().count().div_ceil(4)).unwrap_or(i32::MAX);
        sql_query(
            "INSERT INTO message_history \
             (id, session_id, user_id, role, content_encrypted, message_type, message_index, \
              token_count, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(conversation_id)
        .bind::<SqlUuid, _>(s.user_id)
        .bind::<Integer, _>(role)
        .bind::<Text, _>(encrypted)
        .bind::<Integer, _>(role)
        .bind::<Integer, _>(index)
        .bind::<Integer, _>(tokens)
        .execute(conn)
        .map_err(|error| format!("chat fixture message {index}: {error}"))?;
    }
    Ok(())
}

fn seed_sample_bot_config(conn: &mut PgConnection, s: &Scopes) -> Result<(), String> {
    let entries = [
        ("chat-fixture", "1".to_string()),
        ("chat-fixture-delay-ms", chat_fixture_delay_ms()),
    ];
    for (key, value) in entries {
        sql_query(
            "INSERT INTO bot_configuration \
             (id, bot_id, config_key, config_value, created_at, updated_at, branch_id) \
             VALUES ($1, $2, $3, $4, NOW(), NOW(), $5) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(chat_config_id(s.branch_id, key))
        .bind::<SqlUuid, _>(s.bot_id)
        .bind::<Text, _>(key)
        .bind::<Text, _>(&value)
        .bind::<SqlUuid, _>(s.branch_id)
        .execute(conn)
        .map_err(|error| format!("chat fixture config {key}: {error}"))?;
    }
    Ok(())
}

/// Seeds the Chat MVP conversations and sample-bot fixture config.
pub fn seed_chat(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    if s.branch_id.is_nil() || s.bot_id.is_nil() || s.user_id.is_nil() {
        return Err("chat fixture requires a concrete sample branch scope".to_string());
    }
    let copy = chat_fixture_copy(&sample_user_locale(conn, s));
    if copy.is_empty() {
        return Err("chat fixture has no conversations".to_string());
    }
    let attachment = chat_fixture_attachment();
    for conversation in &copy {
        seed_conversation(conn, s, conversation, &attachment)?;
    }
    seed_sample_bot_config(conn, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_and_messages_are_deterministic_and_branch_scoped() {
        let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
        let other = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
        assert_eq!(
            chat_conversation_id(branch, "status"),
            chat_conversation_id(branch, "status")
        );
        assert_ne!(
            chat_conversation_id(branch, "status"),
            chat_conversation_id(branch, "attachment")
        );
        assert_ne!(
            chat_conversation_id(branch, "status"),
            chat_conversation_id(other, "status")
        );
        let conversation = chat_conversation_id(branch, "attachment");
        assert_ne!(
            chat_message_id(conversation, 0),
            chat_message_id(conversation, 1)
        );
        assert_ne!(
            chat_config_id(branch, "chat-fixture"),
            chat_config_id(branch, "chat-fixture-delay-ms")
        );
    }

    #[test]
    fn fixture_seeds_the_attachment_and_two_distinct_localized_conversations() {
        let conversations = chat_fixture_copy("en");
        assert_eq!(conversations.len(), 2);
        assert_eq!(conversations[0].key, "status");
        assert_eq!(conversations[1].key, "attachment");
        assert_ne!(conversations[0].title, conversations[1].title);
        let (name, mime, bytes) = chat_fixture_attachment();
        assert_eq!(name, "sample-chat-notes.txt");
        assert_eq!(mime, "text/plain");
        assert!(!bytes.is_empty());
        let stored = stored_message_content(
            &conversations[1],
            Some((name.as_str(), mime.as_str(), bytes.len())),
        );
        assert!(stored.contains("sample-chat-notes.txt"));
        assert!(stored.starts_with(&conversations[1].user));
        let (visible, meta) = stored
            .split_once(MESSAGE_META_SEPARATOR)
            .expect("attachment metadata trailer");
        assert_eq!(visible, format!("{}\n", conversations[1].user));
        let parsed: Value = serde_json::from_str(meta).expect("metadata JSON");
        assert_eq!(parsed["attachments"][0]["drive_path"], "inbox/sample-chat-notes.txt");
        assert_eq!(parsed["attachments"][0]["type"], "text/plain");
        assert_eq!(parsed["attachments"][0]["size"], bytes.len());
        assert_eq!(chat_fixture_delay_ms(), "1500");
        assert_eq!(
            fixture()["delayed_reply"]["conversation_key"].as_str(),
            Some("status")
        );
        assert_eq!(
            fixture()["delayed_reply"]["switch_to_key"].as_str(),
            Some("attachment")
        );
    }

    #[test]
    fn seed_sql_is_conflict_guarded_and_scoped_to_the_sample_branch() {
        let source = include_str!("seed_chat.rs");
        assert!(source.contains("INSERT INTO user_sessions"));
        assert!(source.contains("INSERT INTO message_history"));
        assert!(source.contains("INSERT INTO bot_configuration"));
        assert!(source.matches("ON CONFLICT").count() >= 3);
        assert!(source.contains("(SELECT tenant_id FROM branches WHERE id = $5)"));
        assert!(source.contains("s.branch_id.is_nil() || s.bot_id.is_nil() || s.user_id.is_nil()"));
        assert!(source.matches("chat_conversation_id(s.branch_id").count() >= 1);
        assert!(source.matches("chat_message_id(conversation_id").count() >= 1);
        assert!(source.matches("chat_config_id(s.branch_id").count() >= 1);
    }

    #[test]
    fn every_user_facing_locale_resolves_the_fixture_copy() {
        let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
        for locale in locales {
            let copy = chat_fixture_copy(locale);
            assert_eq!(copy.len(), 2, "{locale}");
            for conversation in &copy {
                assert!(!conversation.title.trim().is_empty(), "{locale} title");
                assert!(!conversation.user.trim().is_empty(), "{locale} user");
                assert!(!conversation.assistant.trim().is_empty(), "{locale} assistant");
            }
        }
        assert_ne!(
            chat_fixture_copy("en")[0].title,
            chat_fixture_copy("pt-BR")[0].title
        );
        assert_eq!(chat_fixture_copy("pt")[0].title, chat_fixture_copy("pt-BR")[0].title);
    }
}
