//! Session-isolation port used by the Clock stopwatch persistence test
//! (`botui/ui/suite/js/session-isolation.js`, #3572/#3665).

use crate::apps_ui::batch_03::folder_root::util::{storage_get, storage_remove, storage_set, SharedStorage};

const IDENTITY_KEY: &str = "gb-local-identity";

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

#[derive(Clone, Debug)]
pub struct User {
    pub id: String,
    pub org_id: String,
    pub branch_id: String,
}

impl User {
    pub fn new(id: &str, org_id: &str) -> Self {
        Self {
            id: id.to_string(),
            org_id: org_id.to_string(),
            branch_id: String::new(),
        }
    }
}

fn user_id_of(scope: &str) -> String {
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
        return user_ids
            .iter()
            .any(|user_id| has_user_segment(key, user_id));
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
        .any(|prefix| key.starts_with(*prefix))
    {
        return true;
    }
    USER_SETTING_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(*prefix))
}

fn identity_of(user: &User) -> String {
    let id = user.id.as_str();
    if id.is_empty() {
        return String::new();
    }
    let workspace = user.org_id.as_str();
    let branch = user.branch_id.as_str();
    let scope = if !workspace.is_empty() {
        workspace
    } else {
        branch
    };
    let mut parts = vec![scope.to_string()];
    if !branch.is_empty() && branch != scope {
        parts.push(branch.to_string());
    }
    parts.push(id.to_string());
    parts.join("|")
}

pub fn current_scope(storage: &SharedStorage) -> String {
    storage_get(storage, IDENTITY_KEY).unwrap_or_default()
}

pub fn write_allowed(storage: &SharedStorage, captured_scope: &str) -> bool {
    let current = current_scope(storage);
    if captured_scope.is_empty() || current.is_empty() {
        return true;
    }
    captured_scope == current
}

fn clear_sensitive(storage: &SharedStorage, user_ids: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = storage
        .borrow()
        .keys()
        .filter(|key| is_sensitive(key, user_ids))
        .cloned()
        .collect();
    keys.sort();
    for key in &keys {
        storage_remove(storage, key);
    }
    keys
}

pub fn apply_identity(storage: &SharedStorage, user: &User) {
    let current = identity_of(user);
    let previous = current_scope(storage);
    let changed = !previous.is_empty() && !current.is_empty() && previous != current;
    if changed {
        let user_ids = vec![user_id_of(&previous), user_id_of(&current)];
        let _ = clear_sensitive(storage, &user_ids);
    }
    if !current.is_empty() {
        storage_set(storage, IDENTITY_KEY, &current);
    }
}
