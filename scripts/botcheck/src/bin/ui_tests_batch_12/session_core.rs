use super::support::MemoryStorage;
use serde_json::Value;

pub const IDENTITY_KEY: &str = "gb-local-identity";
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

fn value_string(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(s) = value.get(*key).and_then(Value::as_str) {
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    String::new()
}

pub fn identity_of(user: &Value) -> String {
    if !user.is_object() {
        return String::new();
    }
    let id = value_string(user, &["id", "user_id", "sub", "email"]);
    if id.is_empty() {
        return String::new();
    }
    let workspace = value_string(user, &["workspace_id", "workspace", "org_id", "organization_id"]);
    let branch = value_string(user, &["branch_id"]);
    let scope = if workspace.is_empty() {
        branch.clone()
    } else {
        workspace
    };
    let mut parts = vec![scope.clone()];
    if !branch.is_empty() && branch != scope {
        parts.push(branch);
    }
    parts.push(id);
    parts.join("|")
}

pub fn user_id_of(scope: &str) -> String {
    let parts: Vec<&str> = scope.split('|').collect();
    if parts.len() > 1 {
        parts[parts.len() - 1].to_string()
    } else {
        String::new()
    }
}

fn has_user_segment(key: &str, user_id: &str) -> bool {
    !user_id.is_empty() && key.split(':').any(|segment| segment == user_id)
}

fn is_namespaced_setting(key: &str, user_ids: &[String]) -> bool {
    for prefix in USER_SETTING_PREFIXES {
        if !key.starts_with(*prefix) {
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

pub fn is_sensitive(key: &str, user_ids: &[String]) -> bool {
    if key.is_empty() {
        return false;
    }
    if is_namespaced_setting(key, user_ids) {
        return false;
    }
    if AUTH_KEYS.contains(&key) {
        return true;
    }
    if SENSITIVE_PREFIXES.iter().any(|p| key.starts_with(*p)) {
        return true;
    }
    USER_SETTING_PREFIXES.iter().any(|p| key.starts_with(*p))
}

fn clear_sensitive(storage: &mut MemoryStorage, user_ids: &[String]) -> Vec<String> {
    let mut cleared = Vec::new();
    let keys = storage.keys();
    for key in keys {
        if is_sensitive(&key, user_ids) {
            storage.remove_item(&key);
            cleared.push(key);
        }
    }
    cleared
}

pub fn current_scope(local: &MemoryStorage) -> String {
    local.get_item(IDENTITY_KEY).unwrap_or_default()
}

pub fn write_allowed(local: &MemoryStorage, captured_scope: &str) -> bool {
    let current = current_scope(local);
    if captured_scope.is_empty() || current.is_empty() {
        return true;
    }
    captured_scope == current
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyResult {
    pub changed: bool,
    pub previous: String,
    pub current: String,
    pub cleared: Vec<String>,
}

pub fn apply_identity(
    local: &mut MemoryStorage,
    session: &mut MemoryStorage,
    user: &Value,
) -> ApplyResult {
    let current = identity_of(user);
    let previous = current_scope(local);
    let changed = !previous.is_empty() && !current.is_empty() && previous != current;
    let mut cleared = Vec::new();
    if changed {
        let user_ids = vec![user_id_of(&previous), user_id_of(&current)];
        cleared.extend(clear_sensitive(local, &user_ids));
        cleared.extend(clear_sensitive(session, &user_ids));
    }
    if !current.is_empty() {
        local.set_item(IDENTITY_KEY, &current);
    }
    ApplyResult {
        changed,
        previous,
        current,
        cleared,
    }
}

pub fn clear_all(local: &mut MemoryStorage, session: &mut MemoryStorage) -> Vec<String> {
    let previous = current_scope(local);
    let user_ids = vec![user_id_of(&previous)];
    let mut cleared = clear_sensitive(local, &user_ids);
    cleared.extend(clear_sensitive(session, &user_ids));
    local.remove_item(IDENTITY_KEY);
    cleared
}
