use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DOC_ID: &str = "doc-3723";
pub const DRAFT_KEY: &str = "gb-offline-draft:docs:doc-3723";
const PREFIX: &str = "gb-offline-draft:";
const IDENTITY_KEY: &str = "gb-local-identity";
const DEFAULT_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

pub struct User {
    pub id: &'static str,
    pub org_id: &'static str,
    pub branch_id: &'static str,
}

pub const A: User = User {
    id: "u1",
    org_id: "o1",
    branch_id: "b1",
};
pub const B: User = User {
    id: "u2",
    org_id: "o1",
    branch_id: "b1",
};
pub const A_OTHER_BRANCH: User = User {
    id: "u1",
    org_id: "o1",
    branch_id: "b2",
};

#[derive(Clone, Default)]
pub struct MemoryStorage {
    pub data: BTreeMap<String, String>,
}

impl MemoryStorage {
    pub fn new(initial: &[(&str, &str)]) -> Self {
        let mut data = BTreeMap::new();
        for (key, value) in initial {
            data.insert((*key).to_string(), (*value).to_string());
        }
        Self { data }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }

    pub fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }

    pub fn draft_keys(&self) -> Vec<String> {
        self.data
            .keys()
            .filter(|key| key.starts_with(PREFIX))
            .cloned()
            .collect()
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn identity_scope(user: &User) -> String {
    let workspace = user.org_id;
    let branch = user.branch_id;
    let scope = if workspace.is_empty() { branch } else { workspace };
    let mut parts = vec![scope.to_string()];
    if !branch.is_empty() && branch != scope {
        parts.push(branch.to_string());
    }
    parts.push(user.id.to_string());
    parts.join("|")
}

fn user_id_of(scope: &str) -> String {
    let parts: Vec<&str> = scope.split('|').collect();
    if parts.len() > 1 {
        parts[parts.len() - 1].to_string()
    } else {
        String::new()
    }
}

const AUTH_KEYS: &[&str] = &[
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

const SENSITIVE_PREFIXES: &[&str] = &[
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

const USER_SETTING_PREFIXES: &[&str] = &[
    "gb-user-settings:",
    "gb_launcher_disabled_apps:",
    "gb-notepad-",
];

fn has_user_segment(key: &str, user_id: &str) -> bool {
    !user_id.is_empty() && key.split(':').any(|part| part == user_id)
}

fn is_namespaced_setting(key: &str, user_ids: &[String]) -> bool {
    for prefix in USER_SETTING_PREFIXES {
        if !key.starts_with(prefix) {
            continue;
        }
        return user_ids.iter().any(|id| has_user_segment(key, id));
    }
    false
}

fn is_sensitive(key: &str, user_ids: &[String]) -> bool {
    if key.is_empty() || is_namespaced_setting(key, user_ids) {
        return false;
    }
    if AUTH_KEYS.contains(&key) {
        return true;
    }
    if SENSITIVE_PREFIXES.iter().any(|prefix| key.starts_with(prefix)) {
        return true;
    }
    USER_SETTING_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

pub fn current_scope(local: &MemoryStorage) -> String {
    local.get(IDENTITY_KEY).unwrap_or_default()
}

fn clear_sensitive(storage: &mut MemoryStorage, user_ids: &[String]) -> Vec<String> {
    let mut cleared = Vec::new();
    let keys: Vec<String> = storage.data.keys().cloned().collect();
    for key in keys {
        if is_sensitive(&key, user_ids) {
            storage.remove(&key);
            cleared.push(key);
        }
    }
    cleared
}

pub struct Applied {
    pub changed: bool,
    pub cleared: Vec<String>,
}

pub fn apply_identity(
    local: &mut MemoryStorage,
    session: &mut MemoryStorage,
    user: &User,
) -> Applied {
    let current = identity_scope(user);
    let previous = current_scope(local);
    let changed = !previous.is_empty() && !current.is_empty() && previous != current;
    let mut cleared = Vec::new();
    if changed {
        let user_ids = vec![user_id_of(&previous), user_id_of(&current)];
        cleared.extend(clear_sensitive(local, &user_ids));
        cleared.extend(clear_sensitive(session, &user_ids));
    }
    if !current.is_empty() {
        local.set(IDENTITY_KEY, &current);
    }
    Applied { changed, cleared }
}

pub fn clear_all(local: &mut MemoryStorage, session: &mut MemoryStorage) -> Vec<String> {
    let previous = current_scope(local);
    let user_ids = vec![user_id_of(&previous)];
    let mut cleared = clear_sensitive(local, &user_ids);
    cleared.extend(clear_sensitive(session, &user_ids));
    local.remove(IDENTITY_KEY);
    cleared
}

#[derive(Default)]
pub struct DraftTab {
    captured_scope: String,
    ttl_override: Option<i64>,
}

impl DraftTab {
    pub fn load_tab(
        local: &mut MemoryStorage,
        session: &mut MemoryStorage,
        user: Option<&User>,
        apply: bool,
        ttl_ms: Option<i64>,
    ) -> Self {
        if apply {
            if let Some(user) = user {
                apply_identity(local, session, user);
            }
        }
        Self {
            captured_scope: current_scope(local),
            ttl_override: ttl_ms,
        }
    }

    pub fn ttl_ms(&self) -> i64 {
        match self.ttl_override {
            Some(value) if value > 0 => value,
            _ => DEFAULT_TTL_MS,
        }
    }

    fn scope_is_current(&mut self, local: &MemoryStorage) -> bool {
        let scope = current_scope(local);
        if self.captured_scope.is_empty() {
            self.captured_scope = scope;
            return true;
        }
        if scope.is_empty() {
            return false;
        }
        self.captured_scope == scope
    }

    fn reader_scope(&mut self, local: &MemoryStorage) -> String {
        if self.captured_scope.is_empty() {
            self.captured_scope = current_scope(local);
        }
        self.captured_scope.clone()
    }

    pub fn save(
        &mut self,
        local: &mut MemoryStorage,
        doc_key: &str,
        content: &str,
        meta_title: Option<&str>,
    ) -> bool {
        if self.captured_scope.is_empty() && current_scope(local).is_empty() {
            self.scope_is_current(local);
        }
        if !self.scope_is_current(local) {
            return false;
        }
        if self.captured_scope.is_empty() {
            return false;
        }
        let mut record = json!({
            "v": 2,
            "t": now_ms(),
            "c": content,
            "s": self.captured_scope,
        });
        if let Some(title) = meta_title {
            record["title"] = json!(title);
        }
        local.set(
            &format!("{PREFIX}{doc_key}"),
            &serde_json::to_string(&record).unwrap_or_default(),
        );
        true
    }

    pub fn load_state(
        &mut self,
        local: &mut MemoryStorage,
        doc_key: &str,
    ) -> (String, Option<Value>) {
        let full_key = format!("{PREFIX}{doc_key}");
        let raw = match local.get(&full_key) {
            Some(value) if !value.is_empty() => value,
            _ => return ("missing".to_string(), None),
        };
        let record: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => {
                local.remove(&full_key);
                return ("corrupt".to_string(), None);
            }
        };
        let content = record.get("c").and_then(Value::as_str);
        if content.is_none() {
            local.remove(&full_key);
            return ("corrupt".to_string(), None);
        }
        let written = record
            .get("t")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(0.0);
        let expiry = if written > 0.0 {
            written + self.ttl_ms() as f64
        } else {
            0.0
        };
        if expiry > 0.0 && now_ms() as f64 > expiry {
            local.remove(&full_key);
            return ("expired".to_string(), None);
        }
        let unscoped = record
            .get("s")
            .and_then(Value::as_str)
            .map(|value| value.is_empty())
            .unwrap_or(true);
        if unscoped {
            return ("legacy".to_string(), None);
        }
        if record
            .get("v")
            .and_then(Value::as_f64)
            .map(|version| version > 2.0)
            .unwrap_or(false)
        {
            return ("newer".to_string(), None);
        }
        let scope = self.reader_scope(local);
        if record.get("s").and_then(Value::as_str) != Some(scope.as_str()) {
            return ("other-user".to_string(), None);
        }
        ("ok".to_string(), Some(record))
    }

    pub fn load(&mut self, local: &mut MemoryStorage, doc_key: &str) -> Option<Value> {
        let (state, draft) = self.load_state(local, doc_key);
        if state == "ok" {
            draft
        } else {
            None
        }
    }
}

pub struct DocsTab {
    draft: DraftTab,
}

impl DocsTab {
    pub fn boot(local: &mut MemoryStorage, user: &User, ttl_ms: Option<i64>) -> Self {
        let mut session = MemoryStorage::default();
        let mut draft = DraftTab::load_tab(local, &mut session, Some(user), true, ttl_ms);
        draft.captured_scope = current_scope(local);
        Self { draft }
    }

    pub fn check_doc_draft_on_load(&mut self, local: &mut MemoryStorage, doc_id: &str) -> String {
        let (state, _draft) = self.draft.load_state(local, &format!("docs:{doc_id}"));
        if matches!(state.as_str(), "missing" | "other-user" | "unavailable") {
            return String::new();
        }
        match state.as_str() {
            "ok" => "You have unsaved changes from a previous session".to_string(),
            "expired" => "Your local draft expired and was removed.".to_string(),
            "legacy" => "A local draft from an older version can't be restored safely.".to_string(),
            "corrupt" => "A local draft could not be read and was removed.".to_string(),
            "newer" => {
                "A local draft was created by a newer version and can't be restored here.".to_string()
            }
            _ => String::new(),
        }
    }
}
