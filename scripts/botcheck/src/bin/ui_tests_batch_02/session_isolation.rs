use serde_json::{json, Value};
use std::collections::HashMap;

use super::support::read_source;

const IDENTITY_KEY: &str = "gb-local-identity";
const CHAT_SESSION_PREFIX: &str = "gb.chat.session.";
const CHAT_HISTORY_PREFIX: &str = "gb_chat_history_";

const AUTH_KEYS: [&str; 23] = [
    "gb-access-token",
    "gb_access_token",
    "gb-refresh-token",
    "gb-token",
    "gb_token",
    "gb-token-expires",
    "gb-session-id",
    "gb-user",
    "gb-user-data",
    "gb-remember-me",
    "gb-persistent",
    "gb-ws-token",
    "management_token",
    "management_email",
    "management_name",
    "management_is_admin",
    "token",
    "id_token",
    "access_token",
    "refresh_token",
    "gb_oauth_resume",
    "gb-signed-out",
    "gb-session-expired",
];

const SENSITIVE_PREFIXES: [&str; 43] = [
    "docs2425:",
    "docs2425",
    "gb-offline-draft:",
    "gb-offline-draft",
    "gb-notifications-",
    "gb_chat_",
    "gb-chat",
    "gb.chat.",
    "gb-docs",
    "gb-doc-",
    "gb-sheet",
    "sheet_",
    "gb-slide",
    "slides-",
    "slides_",
    "gb-drive",
    "drive-",
    "gb-vibe",
    "gb_vibe",
    "gb.vibe",
    "gb_mail",
    "gb-mail",
    "gb-calendar",
    "gb-files",
    "gb-current-",
    "gb-active-",
    "gb-workspace-",
    "gb-workspace",
    "gb_selected_bot",
    "currentOrganizationId",
    "gb-sandbox-",
    "gb-unlock:",
    "gb-undo-",
    "gb-media-permission-",
    "gb-clock-stopwatch:",
    "gb:new-conversation",
    "gb-badge-count",
    "gb_sync_",
    "gb-index-",
    "gb.tabs.",
    "gb.multichat.",
    "gb-user-settings",
    "gb_launcher_disabled_apps",
];

const USER_SETTING_PREFIXES: [&str; 3] = [
    "gb-user-settings:",
    "gb_launcher_disabled_apps:",
    "gb-notepad-",
];

#[derive(Clone, Default)]
struct MemoryStorage {
    data: HashMap<String, String>,
}

impl MemoryStorage {
    fn new() -> Self {
        Self::default()
    }

    fn get_item(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    fn set_item(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }

    fn remove_item(&mut self, key: &str) {
        self.data.remove(key);
    }

    fn keys(&self) -> Vec<String> {
        self.data.keys().cloned().collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ApplyResult {
    changed: bool,
    previous: String,
    current: String,
    cleared: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct ChatSessionRecord {
    scope: String,
    session_id: String,
}

struct Isolation {
    local: MemoryStorage,
    session: MemoryStorage,
}

fn user_id_of(scope: &str) -> String {
    let parts = scope.split('|').collect::<Vec<_>>();
    if parts.len() > 1 {
        parts[parts.len() - 1].to_string()
    } else {
        String::new()
    }
}

fn has_user_segment(key: &str, user_id: &str) -> bool {
    if user_id.is_empty() {
        return false;
    }
    key.split(':').any(|part| part == user_id)
}

fn is_namespaced_setting(key: &str, user_ids: &[String]) -> bool {
    for prefix in USER_SETTING_PREFIXES {
        if !key.starts_with(prefix) {
            continue;
        }
        for user_id in user_ids {
            if has_user_segment(key, user_id) {
                return true;
            }
        }
        return false;
    }
    false
}

fn is_sensitive(key: &str, user_ids: &[String]) -> bool {
    if key.is_empty() {
        return false;
    }
    if is_namespaced_setting(key, user_ids) {
        return false;
    }
    if AUTH_KEYS.contains(&key) {
        return true;
    }
    if SENSITIVE_PREFIXES
        .iter()
        .any(|prefix| !prefix.is_empty() && key.starts_with(*prefix))
    {
        return true;
    }
    USER_SETTING_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(*prefix))
}

fn string_field(user: &Value, names: &[&str]) -> String {
    for name in names {
        if let Some(value) = user.get(*name).and_then(Value::as_str) {
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    String::new()
}

fn identity_of(user: &Value) -> String {
    if !user.is_object() {
        return String::new();
    }
    let id = string_field(user, &["id", "user_id", "sub", "email"]);
    if id.is_empty() {
        return String::new();
    }
    let workspace = string_field(
        user,
        &["workspace_id", "workspace", "org_id", "organization_id"],
    );
    let branch = string_field(user, &["branch_id"]);
    let scope = if !workspace.is_empty() {
        workspace
    } else {
        branch.clone()
    };
    let mut parts = vec![scope.clone()];
    if !branch.is_empty() && branch != scope {
        parts.push(branch);
    }
    parts.push(id);
    parts.join("|")
}

fn parse_chat_session(raw: Option<&str>) -> Option<ChatSessionRecord> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let scope = parsed.get("scope").and_then(Value::as_str)?.to_string();
    let session_id = parsed.get("session_id").and_then(Value::as_str)?.to_string();
    if scope.is_empty() || session_id.is_empty() {
        return None;
    }
    Some(ChatSessionRecord { scope, session_id })
}

impl Isolation {
    fn new() -> Self {
        Self {
            local: MemoryStorage::new(),
            session: MemoryStorage::new(),
        }
    }

    fn chat_session_key(bot_name: &str) -> String {
        let bot = if bot_name.is_empty() { "default" } else { bot_name };
        format!("{CHAT_SESSION_PREFIX}{bot}")
    }

    fn current_scope(&self) -> String {
        self.local.get_item(IDENTITY_KEY).unwrap_or_default()
    }

    fn remove_chat_history(&mut self, session_id: Option<&str>) {
        if let Some(session_id) = session_id {
            if !session_id.is_empty() {
                self.local
                    .remove_item(&format!("{CHAT_HISTORY_PREFIX}{session_id}"));
            }
        }
    }

    fn read_chat_session(&mut self, bot_name: &str) -> String {
        let key = Self::chat_session_key(bot_name);
        let raw = self.local.get_item(&key);
        let record = parse_chat_session(raw.as_deref());
        let scope = self.current_scope();
        let valid = match &record {
            Some(record) => !scope.is_empty() && record.scope == scope,
            None => false,
        };
        if !valid {
            self.local.remove_item(&key);
            let session_id = record.as_ref().map(|item| item.session_id.clone());
            self.remove_chat_history(session_id.as_deref());
            return String::new();
        }
        record.map(|item| item.session_id).unwrap_or_default()
    }

    fn write_chat_session(&mut self, bot_name: &str, session_id: &str, user_id: Option<&str>) -> bool {
        if session_id.is_empty() {
            return false;
        }
        let mut scope = self.current_scope();
        if scope.is_empty() {
            if let Some(user_id) = user_id.filter(|value| !value.is_empty()) {
                scope = format!("|{user_id}");
            }
        }
        if scope.is_empty() {
            return false;
        }
        let payload = json!({
            "scope": scope,
            "session_id": session_id.to_string(),
        });
        let encoded = match serde_json::to_string(&payload) {
            Ok(encoded) => encoded,
            Err(_) => return false,
        };
        self.local.set_item(&Self::chat_session_key(bot_name), &encoded);
        true
    }

    fn clear_sensitive(storage: &mut MemoryStorage, user_ids: &[String]) -> Vec<String> {
        let mut cleared = Vec::new();
        for key in storage.keys() {
            if is_sensitive(&key, user_ids) {
                storage.remove_item(&key);
                cleared.push(key);
            }
        }
        cleared
    }

    fn apply_identity(&mut self, user: &Value) -> ApplyResult {
        let current = identity_of(user);
        let previous = self.current_scope();
        let changed = !previous.is_empty() && !current.is_empty() && previous != current;
        let mut cleared = Vec::new();
        if changed {
            let user_ids = vec![user_id_of(&previous), user_id_of(&current)];
            cleared.extend(Self::clear_sensitive(&mut self.local, &user_ids));
            cleared.extend(Self::clear_sensitive(&mut self.session, &user_ids));
        }
        if !current.is_empty() {
            self.local.set_item(IDENTITY_KEY, &current);
        }
        ApplyResult {
            changed,
            previous,
            current,
            cleared,
        }
    }
}

fn seed_account_a(iso: &mut Isolation) {
    let account_a = json!({ "id": "u1", "org_id": "o1" });
    iso.apply_identity(&account_a);
    iso.write_chat_session("default", "11111111-1111-4111-8111-111111111111", Some("u1"));
    iso.local.set_item(
        "gb_chat_history_11111111-1111-4111-8111-111111111111",
        "[{\"sender\":\"user\",\"content\":\"A secret\"}]",
    );
    iso.local.set_item(
        "gb.tabs.v1",
        "{\"tabs\":[{\"id\":\"tab-1\",\"sessionId\":\"11111111-1111-4111-8111-111111111111\"}],\"scope\":\"o1|u1\"}",
    );
    iso.local.set_item(
        "gb.multichat.v1",
        "{\"tabs\":{\"tab-1\":{\"sessionId\":\"11111111-1111-4111-8111-111111111111\",\"scrollback\":[{\"content\":\"A secret\"}]}},\"scope\":\"o1|u1\"}",
    );
}

#[test]
fn chat_session_isolation_matches_the_browser_regression() {
    let account_a = json!({ "id": "u1", "org_id": "o1" });
    let account_b = json!({ "id": "u2", "org_id": "o1" });
    let old_session = "11111111-1111-4111-8111-111111111111";
    let new_session = "22222222-2222-4222-8222-222222222222";
    let old_history = format!("gb_chat_history_{old_session}");

    {
        let mut iso = Isolation::new();
        seed_account_a(&mut iso);
        assert_eq!(iso.read_chat_session("default"), old_session, "identity A reads its own session id");
        assert!(iso.local.get_item(&old_history).is_some(), "identity A keeps its cached history");
    }
    {
        let mut iso = Isolation::new();
        seed_account_a(&mut iso);
        let result = iso.apply_identity(&account_b);
        assert!(result.changed, "account switch is detected");
        assert!(iso.local.get_item("gb.chat.session.default").is_none(), "old chat session id is removed");
        assert!(iso.local.get_item(&old_history).is_none(), "old cached history is removed");
        assert!(iso.local.get_item("gb.tabs.v1").is_none(), "old tab state is removed");
        assert!(iso.local.get_item("gb.multichat.v1").is_none(), "old multichat state is removed");
        assert_eq!(iso.read_chat_session("default"), "", "identity B has no persisted session id");
    }
    {
        let mut iso = Isolation::new();
        iso.apply_identity(&account_b);
        iso.local.set_item("gb.chat.session.default", "{\"scope\":\"o1|u1\",\"session_id\":\"11111111-1111-4111-8111-111111111111\"}");
        iso.local.set_item(&old_history, "[{\"content\":\"A secret\"}]");
        assert_eq!(iso.read_chat_session("default"), "", "another identity's session record is not returned");
        assert!(iso.local.get_item("gb.chat.session.default").is_none(), "the stale record is removed");
        assert!(iso.local.get_item(&old_history).is_none(), "the stale record's history is removed");
    }
    {
        let mut iso = Isolation::new();
        seed_account_a(&mut iso);
        let mut requests: Vec<String> = Vec::new();
        let boot = |iso: &mut Isolation, user: &Value, requests: &mut Vec<String>| {
            iso.apply_identity(user);
            let stored = iso.read_chat_session("default");
            requests.push("/api/auth?bot_name=default".to_string());
            if !stored.is_empty() {
                requests.push(format!("/api/chat/history/sessions/{stored}/messages"));
            }
            requests.push(format!("/api/chat/history/sessions/{new_session}/messages"));
            iso.write_chat_session("default", new_session, Some("u2"));
        };
        boot(&mut iso, &account_b, &mut requests);
        assert!(!requests.iter().any(|url| url == &format!("/api/chat/history/sessions/{old_session}/messages")), "no history request uses the old session id");
        assert!(!requests.iter().any(|url| url.contains(old_session)), "no request at all carries the old session id");
        assert!(requests.iter().any(|url| url == &format!("/api/chat/history/sessions/{new_session}/messages")), "the new account loads its own session");
        assert_eq!(iso.read_chat_session("default"), new_session, "the new session id is stored for identity B");
    }
    {
        let init = read_source("botui/ui/suite/chat/chat-init_a.js");
        let switch_bot = read_source("botui/ui/suite/chat/chat-session.js");
        let none: Vec<String> = Vec::new();
        assert!(is_sensitive("gb.tabs.v1", &none), "tab state is identity-scoped");
        assert!(is_sensitive("gb.multichat.v1", &none), "multichat state is identity-scoped");
        assert!(is_sensitive("gb.chat.session.default", &none), "chat session key is identity-scoped");
        assert!(init.contains("readChatSession"), "chat boot verifies the scoped session id");
        assert!(init.contains("writeChatSession"), "chat boot stores the server session id scoped");
        assert!(
            init.contains("loadSessionHistory(auth.session_id"),
            "chat boot loads only the server-chosen session"
        );
        assert!(
            !init.contains("\"&session_id=\" + encodeURIComponent(requestedSession)"),
            "chat boot does not forward a persisted session id"
        );
        assert!(switch_bot.contains("writeChatSession"), "switching bots stores the session id scoped");

        let sidebar = read_source("botui/ui/suite/js/sidebar_a_core.js");
        assert!(sidebar.contains("GBSessionIsolation.applyIdentity(user)"), "desktop boot applies the server identity to the isolation scope");
        assert!(sidebar.contains("/api/auth/me"), "the identity applied is the authenticated /api/auth/me response");
    }
}
