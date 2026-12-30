use super::common::{find_root, must_all, read_suite};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const LEGACY_KEY: &str = "gb_launcher_disabled_apps";
const SCOPED_PREFIX: &str = "gb_launcher_disabled_apps:";

#[derive(Default)]
struct Store {
    data: HashMap<String, String>,
}

impl Store {
    fn with(seed: &[(&str, &str)]) -> Rc<RefCell<Self>> {
        let mut data = HashMap::new();
        for (key, value) in seed {
            data.insert((*key).to_string(), (*value).to_string());
        }
        Rc::new(RefCell::new(Self { data }))
    }

    fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }

    fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }
}

struct PrefsWorld {
    store: Rc<RefCell<Store>>,
    session: HashMap<String, String>,
    auth_org: Option<String>,
    server_org: Option<String>,
    ids: Option<Vec<String>>,
    cached_key: Option<String>,
}

fn normalize(values: Vec<Value>) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        if let Some(id) = value.as_str() {
            if !id.is_empty() && !out.iter().any(|item| item == id) {
                out.push(id.to_string());
            }
        }
    }
    out
}

fn parse_raw(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if raw.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Array(values)) => normalize(values),
        _ => Vec::new(),
    }
}

impl PrefsWorld {
    fn new(store: Rc<RefCell<Store>>, session: &[(&str, &str)]) -> Self {
        let session = session
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        let mut world = Self {
            store,
            session,
            auth_org: None,
            server_org: None,
            ids: None,
            cached_key: None,
        };
        world.refresh_organization();
        world
    }

    fn identity(&self) -> (String, String) {
        let user = self
            .session
            .get("user_id")
            .cloned()
            .unwrap_or_else(|| "local".into());
        let org = self
            .server_org
            .clone()
            .or_else(|| self.session.get("org_id").cloned())
            .unwrap_or_else(|| "local".into());
        (org, user)
    }

    fn key_for(&self) -> String {
        let (org, user) = self.identity();
        format!("{SCOPED_PREFIX}{org}:{user}")
    }

    fn current_key(&mut self) -> String {
        if self.cached_key.is_none() {
            self.cached_key = Some(self.key_for());
        }
        self.cached_key.clone().unwrap_or_default()
    }

    fn scoped_storage_key(&mut self) -> String {
        self.current_key()
    }

    fn migrate_legacy(&self, key: &str) {
        let legacy = self.store.borrow().get(LEGACY_KEY);
        if let Some(legacy) = legacy {
            let mut store = self.store.borrow_mut();
            store.set(key, &legacy);
            store.remove(LEGACY_KEY);
        }
    }

    fn load(&mut self) -> Vec<String> {
        let key = self.current_key();
        if let Some(ids) = &self.ids {
            if self.cached_key.as_deref() == Some(key.as_str()) {
                return ids.clone();
            }
        }
        let mut raw = self.store.borrow().get(&key);
        if raw.is_none() && !key.starts_with(&format!("{SCOPED_PREFIX}local:local")) {
            self.migrate_legacy(&key);
            raw = self.store.borrow().get(&key);
        } else if raw.is_some() && self.store.borrow().get(LEGACY_KEY).is_some() {
            self.store.borrow_mut().remove(LEGACY_KEY);
        }
        self.ids = Some(parse_raw(raw));
        self.cached_key = Some(key);
        self.ids.clone().unwrap_or_default()
    }

    fn persist(&mut self) {
        let key = self.current_key();
        let list = self.load();
        let encoded = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
        self.store.borrow_mut().set(&key, &encoded);
    }

    fn reset_scope(&mut self) {
        self.ids = None;
        self.cached_key = None;
    }

    fn refresh_organization(&mut self) {
        if let Some(org) = self.auth_org.clone() {
            if self.server_org.as_deref() != Some(org.as_str()) {
                self.server_org = Some(org);
                self.reset_scope();
            }
        }
    }

    fn set_session(&mut self, session: &[(&str, &str)]) {
        self.session = session
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
    }

    fn set_auth_org(&mut self, org: &str) {
        self.auth_org = Some(org.to_string());
    }

    fn session_ready(&mut self) {
        self.reset_scope();
        self.refresh_organization();
    }

    fn disabled(&mut self) -> Vec<String> {
        self.load()
    }

    fn is_enabled(&mut self, id: &str) -> bool {
        !self.load().iter().any(|entry| entry == id)
    }

    fn set_enabled(&mut self, id: &str, on: bool) {
        let mut list = self.load();
        let at = list.iter().position(|entry| entry == id);
        if on && at.is_some() {
            list.remove(at.unwrap_or(0));
        } else if !on && at.is_none() {
            list.push(id.to_string());
        } else {
            return;
        }
        self.ids = Some(list);
        self.persist();
    }
}

fn store_get(store: &Rc<RefCell<Store>>, key: &str) -> Option<String> {
    store.borrow().get(key)
}

#[test]
fn launcher_disabled_app_preferences_are_scoped_to_account_and_organization() {
    let root = find_root();
    let source = read_suite(&root, "js/launcher-apps-prefs.js");
    must_all(
        &source,
        &[
            "var LEGACY_KEY = \"gb_launcher_disabled_apps\";",
            "var SCOPED_PREFIX = LEGACY_KEY + \":\";",
            "function keyFor(who)",
            "return SCOPED_PREFIX + who.org + \":\" + who.user;",
            "window.addEventListener(\"gb:session:ready\"",
            "fetch(\"/api/auth/me\"",
            "localStorage.removeItem(LEGACY_KEY)",
        ],
        "launcher prefs source",
    );

    // Account isolation inside one organization.
    let store = Store::with(&[]);
    let mut world_a = PrefsWorld::new(store.clone(), &[("user_id", "user-a"), ("org_id", "org-1")]);
    world_a.set_enabled("mail", false);
    assert!(!world_a.is_enabled("mail"));
    assert_eq!(
        store_get(&store, "gb_launcher_disabled_apps:org-1:user-a").as_deref(),
        Some("[\"mail\"]")
    );
    let mut world_b = PrefsWorld::new(store.clone(), &[("user_id", "user-b"), ("org_id", "org-1")]);
    assert!(world_b.is_enabled("mail"));
    assert!(world_b.disabled().is_empty());

    // Same account in another organization is isolated.
    let mut world_a_org2 =
        PrefsWorld::new(store.clone(), &[("user_id", "user-a"), ("org_id", "org-2")]);
    assert!(world_a_org2.is_enabled("mail"));
    world_a_org2.set_enabled("mail", false);
    assert_eq!(
        store_get(&store, "gb_launcher_disabled_apps:org-2:user-a").as_deref(),
        Some("[\"mail\"]")
    );
    assert_eq!(
        store_get(&store, "gb_launcher_disabled_apps:org-1:user-a").as_deref(),
        Some("[\"mail\"]")
    );

    // Session change drops cached list and reloads new scope.
    world_a.set_session(&[("user_id", "user-b"), ("org_id", "org-1")]);
    world_a.session_ready();
    assert!(world_a.is_enabled("mail"));
    assert_eq!(
        world_a.scoped_storage_key(),
        "gb_launcher_disabled_apps:org-1:user-b"
    );
    world_a.set_session(&[("user_id", "user-a"), ("org_id", "org-1")]);
    world_a.session_ready();
    assert!(!world_a.is_enabled("mail"));
    assert_eq!(
        world_a.scoped_storage_key(),
        "gb_launcher_disabled_apps:org-1:user-a"
    );

    // /api/auth/me refines the organization for cloud sessions.
    world_a.set_session(&[("user_id", "user-b"), ("org_id", "org-1")]);
    world_a.set_auth_org("org-9-cloud");
    world_a.session_ready();
    assert_eq!(
        world_a.scoped_storage_key(),
        "gb_launcher_disabled_apps:org-9-cloud:user-b"
    );
    assert!(world_a.is_enabled("mail"));
    world_a.set_enabled("calendar", false);
    assert_eq!(
        store_get(&store, "gb_launcher_disabled_apps:org-9-cloud:user-b").as_deref(),
        Some("[\"calendar\"]")
    );

    // Legacy migration is one-way and cannot leak sideways.
    let legacy_store = Store::with(&[("gb_launcher_disabled_apps", "[\"docs\"]")]);
    let mut migrated =
        PrefsWorld::new(legacy_store.clone(), &[("user_id", "user-c"), ("org_id", "org-9")]);
    assert!(!migrated.is_enabled("docs"));
    assert_eq!(store_get(&legacy_store, "gb_launcher_disabled_apps"), None);
    assert_eq!(
        store_get(&legacy_store, "gb_launcher_disabled_apps:org-9:user-c").as_deref(),
        Some("[\"docs\"]")
    );

    let mixed_store = Store::with(&[
        ("gb_launcher_disabled_apps", "[\"docs\"]"),
        ("gb_launcher_disabled_apps:org-1:user-a", "[\"mail\"]"),
    ]);
    let mut mixed =
        PrefsWorld::new(mixed_store.clone(), &[("user_id", "user-a"), ("org_id", "org-1")]);
    assert!(!mixed.is_enabled("mail"));
    assert!(mixed.is_enabled("docs"));
    assert_eq!(store_get(&mixed_store, "gb_launcher_disabled_apps"), None);

    let malformed_store = Store::with(&[("gb_launcher_disabled_apps", "{not json")]);
    let mut malformed =
        PrefsWorld::new(malformed_store.clone(), &[("user_id", "user-d"), ("org_id", "org-3")]);
    assert!(malformed.disabled().is_empty());
    assert_eq!(store_get(&malformed_store, "gb_launcher_disabled_apps"), None);
}
