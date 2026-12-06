//! Per-chat session identity for the messaging gateway (#3094).
//!
//! Every channel turn is bound to one chat of one bot. The key is
//! `(bot, platform, chat, thread)`, and both derived identifiers are pure
//! functions of it:
//!
//! * `user_id` — the sender identity, the same derivation the message pipeline
//!   uses (`channel_user_uuid`), so RBAC and session lookups agree;
//! * `session_id` — the conversation, derived so the same chat always maps to
//!   the same conversation and no other chat can collide with it.
//!
//! The canonical string is length-prefixed: a chat id that contains the
//! separator must not produce the same key as another chat plus a thread name,
//! which is how two conversations end up sharing a session.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Which chat a turn belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChatSessionKey {
    pub bot_id: Uuid,
    pub platform: String,
    pub chat_id: String,
    pub thread_id: Option<String>,
}

impl ChatSessionKey {
    /// A key for a chat without a thread.
    pub fn new(bot_id: Uuid, platform: &str, chat_id: &str) -> Self {
        Self {
            bot_id,
            platform: super::roster::normalize_platform_id(platform),
            chat_id: chat_id.trim().to_string(),
            thread_id: None,
        }
    }

    /// A key scoped to one thread of a chat.
    pub fn in_thread(bot_id: Uuid, platform: &str, chat_id: &str, thread_id: &str) -> Self {
        let thread = thread_id.trim();
        let mut key = Self::new(bot_id, platform, chat_id);
        if !thread.is_empty() {
            key.thread_id = Some(thread.to_string());
        }
        key
    }

    /// Length-prefixed canonical form, so no chat id can forge another key.
    pub fn canonical(&self) -> String {
        let chat = self.chat_id.as_str();
        let thread = self.thread_id.as_deref().unwrap_or_else(Default::default);
        format!(
            "{}|{}|{}:{}|{}:{}",
            self.bot_id.simple(),
            self.platform,
            chat.len(),
            chat,
            thread.len(),
            thread
        )
    }

    /// The conversation this chat maps to. Deterministic, so a reconnect or a
    /// second botserver keeps the same conversation instead of starting a new
    /// one on every message.
    pub fn session_id(&self) -> Uuid {
        Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("gateway-session:{}", self.canonical()).as_bytes(),
        )
    }

    /// The sender identity, identical to the pipeline's `channel_user_uuid`.
    pub fn user_id(&self) -> Uuid {
        let chat = self.chat_id.trim();
        if chat.is_empty() {
            return Uuid::nil();
        }
        if let Ok(parsed) = Uuid::parse_str(chat) {
            return parsed;
        }
        Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("{}:{}", self.platform, chat).as_bytes(),
        )
    }

    /// Whether the key carries a thread the platform can address.
    pub fn has_thread(&self) -> bool {
        self.thread_id
            .as_deref()
            .is_some_and(|thread| !thread.is_empty())
    }
}

impl std::fmt::Display for ChatSessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.thread_id.as_deref() {
            Some(thread) => write!(f, "{}/{}/{}", self.platform, self.chat_id, thread),
            None => write!(f, "{}/{}", self.platform, self.chat_id),
        }
    }
}

/// What the store keeps for one chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSessionRecord {
    pub key: ChatSessionKey,
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub turn_count: u64,
    pub last_activity: DateTime<Utc>,
}

/// Bounded, per-chat session table.
///
/// The bound is what keeps a gateway that fronts every documented platform
/// from growing without limit: when the table is full the least recently active
/// chat is dropped, and because both identifiers are pure functions of the key
/// the evicted chat resolves to exactly the same session when it comes back.
pub struct ChatSessionStore {
    entries: Mutex<HashMap<String, ChatSessionRecord>>,
    max_entries: usize,
}

impl ChatSessionStore {
    /// A store that holds at most `max_entries` chats.
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_entries: max_entries.max(1),
        }
    }

    /// The record for a chat, created on first use.
    pub fn resolve(&self, key: &ChatSessionKey) -> ChatSessionRecord {
        let canonical = key.canonical();
        let now = Utc::now();
        let mut entries = self.lock();
        if let Some(record) = entries.get_mut(&canonical) {
            record.last_activity = now;
            return record.clone();
        }

        let record = ChatSessionRecord {
            key: key.clone(),
            session_id: key.session_id(),
            user_id: key.user_id(),
            turn_count: 0,
            last_activity: now,
        };
        entries.insert(canonical, record.clone());
        self.evict_oldest(&mut *entries, Some(key));
        record
    }

    /// The record for a chat, without creating one.
    pub fn get(&self, key: &ChatSessionKey) -> Option<ChatSessionRecord> {
        self.lock().get(&key.canonical()).cloned()
    }

    /// Records one processed turn and refreshes the activity stamp.
    pub fn record_turn(&self, key: &ChatSessionKey) -> Option<ChatSessionRecord> {
        let canonical = key.canonical();
        let mut entries = self.lock();
        let record = entries.get_mut(&canonical)?;
        record.turn_count += 1;
        record.last_activity = Utc::now();
        Some(record.clone())
    }

    /// Number of chats currently held.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether the table holds no chat at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The configured bound.
    pub fn capacity(&self) -> usize {
        self.max_entries
    }

    /// Drops the least recently active chat when the table is over its bound.
    ///
    /// `keep` is the chat that must survive this pass — a freshly resolved
    /// chat is never the one evicted, otherwise a burst of new chats would
    /// evict each other before their first turn is recorded.
    fn evict_oldest(
        &self,
        entries: &mut HashMap<String, ChatSessionRecord>,
        keep: Option<&ChatSessionKey>,
    ) {
        if entries.len() <= self.max_entries {
            return;
        }
        let protected = keep.map(ChatSessionKey::canonical);
        let oldest = entries
            .iter()
            .filter(|(canonical, _)| Some(canonical.as_str()) != protected.as_deref())
            .min_by_key(|(_, record)| record.last_activity)
            .map(|(canonical, _)| canonical.clone());
        if let Some(canonical) = oldest {
            entries.remove(&canonical);
        }
    }

    /// Locks the table, recovering from a poisoned mutex instead of panicking:
    /// a panic while the table is locked must not take the gateway down with
    /// it, and the map itself is still consistent.
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, ChatSessionRecord>> {
        match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                botlog::safe_warn!("gateway session store lock was poisoned; recovering the table");
                poisoned.into_inner()
            }
        }
    }
}

impl std::fmt::Debug for ChatSessionStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatSessionStore")
            .field("chats", &self.len())
            .field("empty", &self.is_empty())
            .field("capacity", &self.capacity())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatSessionKey, ChatSessionStore};
    use uuid::Uuid;

    fn bot() -> Uuid {
        Uuid::new_v4()
    }

    #[test]
    fn the_same_chat_resolves_to_one_session_and_one_identity() {
        let store = ChatSessionStore::new(16);
        let key = ChatSessionKey::new(bot(), "Telegram", "6676512312");
        let first = store.resolve(&key);
        let again = store.resolve(&key);
        assert_eq!(first.session_id, again.session_id);
        assert_eq!(first.user_id, again.user_id);
        assert_eq!(first.key, again.key);
        assert_eq!(first.turn_count, again.turn_count);
        assert_eq!(first.user_id, again.user_id);
        assert_eq!(first.turn_count, 0);
        assert_eq!(store.len(), 1);
    }

    /// The whole point of the store: a second chat must never read the first
    /// chat's conversation, even with a similar id.
    #[test]
    fn two_chats_never_share_a_session() {
        let store = ChatSessionStore::new(16);
        let bot = bot();
        let first = store.resolve(&ChatSessionKey::new(bot, "telegram", "1001"));
        let second = store.resolve(&ChatSessionKey::new(bot, "telegram", "1002"));
        assert_ne!(first.session_id, second.session_id);
        assert_ne!(first.user_id, second.user_id);
        assert_eq!(store.len(), 2);
    }

    /// The same id on another platform is another sender — the derivation
    /// must namespace by platform or RBAC grants would leak across channels.
    #[test]
    fn the_same_id_on_another_platform_is_another_sender() {
        let bot = bot();
        let telegram = ChatSessionKey::new(bot, "telegram", "6676512312");
        let whatsapp = ChatSessionKey::new(bot, "whatsapp", "6676512312");
        assert_ne!(telegram.user_id(), whatsapp.user_id());
        assert_ne!(telegram.session_id(), whatsapp.session_id());
    }

    #[test]
    fn a_thread_is_a_separate_conversation_from_its_chat() {
        let bot = bot();
        let chat = ChatSessionKey::new(bot, "slack", "C123");
        let thread = ChatSessionKey::in_thread(bot, "slack", "C123", "1710000.000100");
        assert!(thread.has_thread());
        assert!(!chat.has_thread());
        assert_ne!(chat.session_id(), thread.session_id());
    }

    /// A naive `format!("{}|{}", chat, thread)` key lets a chat id containing
    /// the separator forge a different chat's key.
    #[test]
    fn a_chat_id_cannot_forge_another_chats_key() {
        let bot = bot();
        let forged = ChatSessionKey::new(bot, "slack", "a|b:c");
        let other = ChatSessionKey::in_thread(bot, "slack", "a", "b:c");
        assert_ne!(forged.canonical(), other.canonical());
        assert_ne!(forged.session_id(), other.session_id());
    }

    #[test]
    fn another_bot_is_another_conversation() {
        let chat = "C123";
        let first = ChatSessionKey::new(bot(), "slack", chat);
        let second = ChatSessionKey::new(bot(), "slack", chat);
        assert_ne!(first.session_id(), second.session_id());
    }

    #[test]
    fn a_turn_is_counted_per_chat() {
        let store = ChatSessionStore::new(16);
        let key = ChatSessionKey::new(bot(), "telegram", "1001");
        let other = ChatSessionKey::new(bot(), "telegram", "1002");
        store.resolve(&key);
        store.record_turn(&key);
        store.record_turn(&key);
        assert_eq!(store.get(&key).map(|r| r.turn_count), Some(2));
        assert_eq!(store.get(&other).map(|r| r.turn_count), None);
        assert_eq!(store.record_turn(&other), None);
    }

    /// Eviction must not change identity: the evicted chat comes back to the
    /// same session and the same sender.
    #[test]
    fn eviction_keeps_identity_stable() {
        let store = ChatSessionStore::new(2);
        let bot = bot();
        let first = store.resolve(&ChatSessionKey::new(bot, "telegram", "1001"));
        let second = store.resolve(&ChatSessionKey::new(bot, "telegram", "1002"));
        let third = store.resolve(&ChatSessionKey::new(bot, "telegram", "1003"));
        assert_eq!(store.len(), 2, "the table must stay bounded");
        assert_eq!(
            store.get(&ChatSessionKey::new(bot, "telegram", "1001")),
            None,
            "the least recently active chat is the one dropped"
        );
        assert_eq!(
            store.get(&ChatSessionKey::new(bot, "telegram", "1002")),
            Some(second.clone())
        );
        assert_eq!(
            store.get(&ChatSessionKey::new(bot, "telegram", "1003")),
            Some(third)
        );
        let back = store.resolve(&ChatSessionKey::new(bot, "telegram", "1001"));
        assert_eq!(back.session_id, first.session_id);
        assert_eq!(back.user_id, first.user_id);
    }

    #[test]
    fn the_channel_id_is_trimmed_and_lowered_before_use() {
        let bot = bot();
        let noisy = ChatSessionKey::new(bot, "  Telegram ", "  6676512312  ");
        let clean = ChatSessionKey::new(bot, "telegram", "6676512312");
        assert_eq!(noisy.platform, "telegram");
        assert_eq!(noisy.chat_id, "6676512312");
        assert_eq!(noisy.canonical(), clean.canonical());
        assert_eq!(noisy.user_id(), clean.user_id());
    }
}
