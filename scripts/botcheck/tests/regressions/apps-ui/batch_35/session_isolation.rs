use std::collections::BTreeMap;

pub(crate) const IDENTITY_KEY: &str = "gb-local-identity";

const AUTH_KEYS: &[&str] = &[
    "gb-access-token", "gb_access_token", "gb-refresh-token", "gb-token", "gb_token",
    "gb-token-expires", "gb-session-id", "gb-user", "gb-user-data", "gb-remember-me",
    "gb-persistent", "gb-ws-token", "management_token", "management_email",
    "management_name", "management_is_admin", "token", "id_token", "access_token",
    "refresh_token", "gb_oauth_resume", "gb-signed-out", "gb-session-expired",
];

const SENSITIVE_PREFIXES: &[&str] = &[
    "docs2425:", "docs2425", "gb-offline-draft:", "gb-offline-draft", "gb-notifications-",
    "gb_chat_", "gb-chat", "gb.chat.", "gb-docs", "gb-doc-", "gb-sheet", "sheet_",
    "gb-slide", "slides-", "slides_", "gb-drive", "drive-", "gb-vibe", "gb_vibe",
    "gb.vibe", "gb_mail", "gb-mail", "gb-calendar", "gb-files", "gb-current-",
    "gb-active-", "gb-workspace-", "gb-workspace", "gb_selected_bot",
    "currentOrganizationId", "gb-sandbox-", "gb-unlock:", "gb-undo-",
    "gb-media-permission-", "gb-clock-stopwatch:", "gb:new-conversation",
    "gb-badge-count", "gb_sync_", "gb-index-", "gb.tabs.", "gb.multichat.",
    "gb-user-settings", "gb_launcher_disabled_apps",
];

const USER_SETTING_PREFIXES: &[&str] = &[
    "gb-user-settings:", "gb_launcher_disabled_apps:", "gb-notepad-",
];

#[derive(Clone, Default)]
pub(crate) struct MemoryStorage {
    data: BTreeMap<String, String>,
}

impl MemoryStorage {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with(entries: &[(&str, &str)]) -> Self {
        let mut storage = Self::new();
        for (key, value) in entries {
            storage.set(key, value);
        }
        storage
    }

    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.data.get(key).map(String::as_str)
    }

    pub(crate) fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }

    pub(crate) fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }

    fn keys(&self) -> Vec<String> {
        self.data.keys().cloned().collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserIdentity {
    pub(crate) id: Option<String>,
    pub(crate) user_id: Option<String>,
    pub(crate) sub: Option<String>,
    pub(crate) email: Option<String>,
    pub(crate) workspace_id: Option<String>,
    pub(crate) workspace: Option<String>,
    pub(crate) org_id: Option<String>,
    pub(crate) organization_id: Option<String>,
    pub(crate) branch_id: Option<String>,
}

impl UserIdentity {
    pub(crate) fn new(id: &str) -> Self {
        Self { id: Some(id.to_string()), ..Self::default() }
    }

    pub(crate) fn org(mut self, org: &str) -> Self {
        self.org_id = Some(org.to_string());
        self
    }

    pub(crate) fn organization(mut self, org: &str) -> Self {
        self.organization_id = Some(org.to_string());
        self
    }

    pub(crate) fn workspace_id(mut self, workspace: &str) -> Self {
        self.workspace_id = Some(workspace.to_string());
        self
    }

    pub(crate) fn branch(mut self, branch: &str) -> Self {
        self.branch_id = Some(branch.to_string());
        self
    }

    pub(crate) fn user_id_alias(mut self, user_id: &str) -> Self {
        self.user_id = Some(user_id.to_string());
        self.id = None;
        self
    }
}

pub(crate) fn identity_of(user: &UserIdentity) -> String {
    let id = [&user.id, &user.user_id, &user.sub, &user.email]
        .into_iter()
        .flatten()
        .next()
        .cloned()
        .unwrap_or_default();
    if id.is_empty() {
        return String::new();
    }
    let workspace = [&user.workspace_id, &user.workspace, &user.org_id, &user.organization_id]
        .into_iter()
        .flatten()
        .next()
        .cloned()
        .unwrap_or_default();
    let branch = user.branch_id.clone().unwrap_or_default();
    let scope = if workspace.is_empty() { branch.clone() } else { workspace };
    let mut parts = vec![scope.clone()];
    if !branch.is_empty() && branch != scope {
        parts.push(branch);
    }
    parts.push(id);
    parts.join("|")
}

pub(crate) fn user_id_of(scope: &str) -> String {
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
        if key.starts_with(*prefix) {
            return user_ids.iter().any(|user_id| has_user_segment(key, user_id));
        }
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
    if SENSITIVE_PREFIXES.iter().any(|prefix| key.starts_with(*prefix)) {
        return true;
    }
    USER_SETTING_PREFIXES.iter().any(|prefix| key.starts_with(*prefix))
}

fn clear_sensitive(storage: &mut MemoryStorage, user_ids: &[String]) -> Vec<String> {
    let mut cleared = Vec::new();
    for key in storage.keys() {
        if is_sensitive(&key, user_ids) {
            storage.remove(&key);
            cleared.push(key);
        }
    }
    cleared
}

pub(crate) struct Isolation {
    pub(crate) local: MemoryStorage,
    pub(crate) session: MemoryStorage,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ApplyResult {
    pub(crate) changed: bool,
    pub(crate) previous: String,
    pub(crate) current: String,
    pub(crate) cleared: Vec<String>,
}

impl Isolation {
    pub(crate) fn new(local: MemoryStorage, session: MemoryStorage) -> Self {
        Self { local, session }
    }

    pub(crate) fn current_scope(&self) -> String {
        self.local.get(IDENTITY_KEY).unwrap_or("").to_string()
    }

    pub(crate) fn apply_identity(&mut self, user: &UserIdentity) -> ApplyResult {
        let current = identity_of(user);
        let previous = self.current_scope();
        let changed = !previous.is_empty() && !current.is_empty() && previous != current;
        let mut cleared = Vec::new();
        if changed {
            let user_ids = vec![user_id_of(&previous), user_id_of(&current)];
            cleared.extend(clear_sensitive(&mut self.local, &user_ids));
            cleared.extend(clear_sensitive(&mut self.session, &user_ids));
        }
        if !current.is_empty() {
            self.local.set(IDENTITY_KEY, &current);
        }
        ApplyResult { changed, previous, current, cleared }
    }
}

fn seed_scoped(local: &mut MemoryStorage, session: &mut MemoryStorage) {
    local.set("gb-access-token", "branch-one-token");
    local.set("gb-offline-draft:doc-1", r#"{"c":"branch one draft"}"#);
    local.set("gb-workspace-tabs", r#"{"tabs":["private"]}"#);
    local.set("gb_chat_default", "branch one chat");
    local.set("gb-notifications-delivered", r#"{"row-1":1}"#);
    session.set("gb-access-token", "branch-one-session-token");
    session.set("gb_chat_default", "branch one session chat");
}

const SCOPED_LOCAL: &[&str] = &[
    "gb-access-token", "gb-offline-draft:doc-1", "gb-workspace-tabs",
    "gb_chat_default", "gb-notifications-delivered",
];

fn assert_scoped_gone(local: &MemoryStorage, session: &MemoryStorage, where_: &str) {
    for key in SCOPED_LOCAL {
        assert_eq!(local.get(key), None, "{where_}: local {key} removed");
    }
    for key in ["gb-access-token", "gb_chat_default"] {
        assert_eq!(session.get(key), None, "{where_}: session {key} removed");
    }
}

fn assert_scoped_kept(local: &MemoryStorage, session: &MemoryStorage, where_: &str) {
    assert_eq!(local.get("gb-access-token"), Some("branch-one-token"), "{where_}: local token kept");
    assert_eq!(local.get("gb-offline-draft:doc-1"), Some(r#"{"c":"branch one draft"}"#), "{where_}: local draft kept");
    assert_eq!(session.get("gb-access-token"), Some("branch-one-session-token"), "{where_}: session token kept");
}

#[test]
fn marker_carries_branch_as_its_own_segment() {
    assert_eq!(identity_of(&UserIdentity::new("u1").org("o1").branch("b1")), "o1|b1|u1");
    assert_eq!(identity_of(&UserIdentity::new("u1").workspace_id("w1").branch("b1")), "w1|b1|u1");
    assert_ne!(
        identity_of(&UserIdentity::new("u1").org("o1").branch("b1")),
        identity_of(&UserIdentity::new("u1").org("o1").branch("b2")),
    );
    assert_eq!(user_id_of("o1|b1|u1"), "u1");
}

#[test]
fn workspace_identity_detects_branch_change_and_purges_scoped_keys() {
    let local = MemoryStorage::with(&[
        ("gb-theme", "dark"),
        ("gb-locale", "pt-BR"),
        ("gb_launcher_disabled_apps:o1:u1", r#"["mail"]"#),
    ]);
    let session = MemoryStorage::new();
    let mut isolation = Isolation::new(local, session);
    let first = isolation.apply_identity(&UserIdentity::new("u1").org("o1").branch("b1"));
    assert!(!first.changed);
    assert_eq!(isolation.local.get(IDENTITY_KEY), Some("o1|b1|u1"));
    seed_scoped(&mut isolation.local, &mut isolation.session);
    let switched = isolation.apply_identity(&UserIdentity::new("u1").org("o1").branch("b2"));
    assert!(switched.changed);
    assert_eq!(switched.previous, "o1|b1|u1");
    assert_eq!(switched.current, "o1|b2|u1");
    assert!(switched.cleared.len() >= 6);
    assert_scoped_gone(&isolation.local, &isolation.session, "branch switch");
    assert_eq!(isolation.local.get(IDENTITY_KEY), Some("o1|b2|u1"));
    assert_eq!(isolation.local.get("gb-theme"), Some("dark"));
    assert_eq!(isolation.local.get("gb-locale"), Some("pt-BR"));
    assert_eq!(isolation.local.get("gb_launcher_disabled_apps:o1:u1"), Some(r#"["mail"]"#));
}

#[test]
fn same_branch_same_user_is_stable_across_field_aliases() {
    let mut isolation = Isolation::new(MemoryStorage::new(), MemoryStorage::new());
    isolation.apply_identity(&UserIdentity::new("u1").org("o1").branch("b1"));
    seed_scoped(&mut isolation.local, &mut isolation.session);
    let same = isolation.apply_identity(
        &UserIdentity::new("").user_id_alias("u1").organization("o1").branch("b1"),
    );
    assert!(!same.changed);
    assert_eq!(isolation.local.get(IDENTITY_KEY), Some("o1|b1|u1"));
    assert_scoped_kept(&isolation.local, &isolation.session, "same branch");
}

#[test]
fn workspace_id_is_also_branch_scoped() {
    let mut isolation = Isolation::new(MemoryStorage::new(), MemoryStorage::new());
    isolation.apply_identity(&UserIdentity::new("u1").workspace_id("w1").branch("b1"));
    seed_scoped(&mut isolation.local, &mut isolation.session);
    let switched = isolation.apply_identity(&UserIdentity::new("u1").workspace_id("w1").branch("b2"));
    assert!(switched.changed);
    assert_eq!(switched.previous, "w1|b1|u1");
    assert_eq!(switched.current, "w1|b2|u1");
    assert_scoped_gone(&isolation.local, &isolation.session, "workspace branch switch");
}

#[test]
fn no_branch_tenant_keeps_exact_legacy_marker() {
    assert_eq!(identity_of(&UserIdentity::new("u1").org("o1")), "o1|u1");
    assert_eq!(identity_of(&UserIdentity::new("u1").workspace_id("w1")), "w1|u1");
    assert_eq!(identity_of(&UserIdentity::new("u1")), "|u1");
    let local = MemoryStorage::with(&[("gb-theme", "dark")]);
    let mut isolation = Isolation::new(local, MemoryStorage::new());
    isolation.local.set(IDENTITY_KEY, "o1|u1");
    seed_scoped(&mut isolation.local, &mut isolation.session);
    let stable = isolation.apply_identity(&UserIdentity::new("u1").org("o1"));
    assert!(!stable.changed);
    assert_eq!(isolation.local.get(IDENTITY_KEY), Some("o1|u1"));
    assert_scoped_kept(&isolation.local, &isolation.session, "no-branch tenant");
    assert_eq!(isolation.local.get("gb-theme"), Some("dark"));
}

#[test]
fn branch_only_tenant_detects_branch_switch() {
    assert_eq!(identity_of(&UserIdentity::new("u1").branch("b1")), "b1|u1");
    assert_ne!(
        identity_of(&UserIdentity::new("u1").branch("b1")),
        identity_of(&UserIdentity::new("u1").branch("b2")),
    );
    let mut isolation = Isolation::new(MemoryStorage::new(), MemoryStorage::new());
    isolation.apply_identity(&UserIdentity::new("u1").branch("b1"));
    seed_scoped(&mut isolation.local, &mut isolation.session);
    let switched = isolation.apply_identity(&UserIdentity::new("u1").branch("b2"));
    assert!(switched.changed);
    assert_scoped_gone(&isolation.local, &isolation.session, "branch-only switch");
}

#[test]
fn branch_equal_to_workspace_is_not_duplicated() {
    assert_eq!(identity_of(&UserIdentity::new("u1").org("o1").branch("o1")), "o1|u1");
}

#[test]
fn source_exports_the_isolation_contract() {
    let source = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/session-isolation.js");
    assert!(source.contains("window.GBSessionIsolation = {"));
    assert!(source.contains("var IDENTITY_KEY = \"gb-local-identity\";"));
    assert!(source.contains("if (branch && String(branch) !== String(scope))"));
}
