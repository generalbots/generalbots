use super::common::{read_rel, Checks};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const LEGACY_KEY: &str = "gb_launcher_disabled_apps";
const SCOPED_PREFIX: &str = "gb_launcher_disabled_apps:";

type Store = Rc<RefCell<BTreeMap<String, String>>>;

fn make_store(initial: &[(&str, &str)]) -> Store {
    let mut data = BTreeMap::new();
    for (key, value) in initial {
        data.insert((*key).to_string(), (*value).to_string());
    }
    Rc::new(RefCell::new(data))
}

fn read_raw(store: &Store, key: &str) -> Option<String> {
    store.borrow().get(key).cloned()
}

fn write_raw(store: &Store, key: &str, value: &str) {
    store
        .borrow_mut()
        .insert(key.to_string(), value.to_string());
}

fn remove_raw(store: &Store, key: &str) {
    store.borrow_mut().remove(key);
}

fn normalize(list: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(Value::Array(items)) = list {
        for item in items {
            if let Some(value) = item.as_str() {
                if !value.is_empty() && !out.iter().any(|existing| existing == value) {
                    out.push(value.to_string());
                }
            }
        }
    }
    out
}

fn parse_raw(raw: Option<&str>) -> Vec<String> {
    match raw {
        Some(text) if !text.is_empty() => match serde_json::from_str::<Value>(text) {
            Ok(value) => normalize(Some(&value)),
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Rust model of `window.GBLauncherAppsPrefs` scoping/migration state.
struct Prefs {
    store: Store,
    user_id: String,
    org_id: String,
    ids: Option<Vec<String>>,
    cached_key: Option<String>,
}

impl Prefs {
    fn new(store: Store, user_id: &str, org_id: &str) -> Self {
        Self {
            store,
            user_id: user_id.to_string(),
            org_id: org_id.to_string(),
            ids: None,
            cached_key: None,
        }
    }

    fn key_for(&self) -> String {
        format!("{SCOPED_PREFIX}{}:{}", self.org_id, self.user_id)
    }

    fn current_key(&mut self) -> String {
        if let Some(key) = &self.cached_key {
            return key.clone();
        }
        let key = self.key_for();
        self.cached_key = Some(key.clone());
        key
    }

    fn migrate_legacy(&self, key: &str) {
        if let Some(legacy) = read_raw(&self.store, LEGACY_KEY) {
            write_raw(&self.store, key, &legacy);
            remove_raw(&self.store, LEGACY_KEY);
        }
    }

    fn load(&mut self) -> Vec<String> {
        let key = self.current_key();
        if let Some(ids) = &self.ids {
            if self.cached_key.as_deref() == Some(key.as_str()) {
                return ids.clone();
            }
        }
        let mut raw = read_raw(&self.store, &key);
        let local_key = format!("{SCOPED_PREFIX}local:local");
        if raw.is_none() && !key.starts_with(local_key.as_str()) {
            self.migrate_legacy(&key);
            raw = read_raw(&self.store, &key);
        } else if raw.is_some() && read_raw(&self.store, LEGACY_KEY).is_some() {
            remove_raw(&self.store, LEGACY_KEY);
        }
        let ids = parse_raw(raw.as_deref());
        self.ids = Some(ids.clone());
        self.cached_key = Some(key);
        ids
    }

    fn persist(&mut self) {
        let key = self.current_key();
        let list = self.load();
        if let Ok(serialized) = serde_json::to_string(&list) {
            write_raw(&self.store, &key, &serialized);
        }
    }

    fn disabled(&mut self) -> Vec<String> {
        self.load()
    }

    fn is_enabled(&mut self, id: &str) -> bool {
        !self.load().iter().any(|entry| entry == id)
    }

    fn set_enabled(&mut self, id: &str, on: bool) {
        if id.is_empty() {
            return;
        }
        let mut list = self.load();
        match list.iter().position(|entry| entry == id) {
            Some(index) if on => {
                list.remove(index);
            }
            Some(_) => return,
            None if !on => list.push(id.to_string()),
            None => return,
        }
        self.ids = Some(list.clone());
        self.persist();
    }
}

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let prefs = read_rel("botui/ui/suite/js/launcher-apps-prefs.js")?;
    for needle in [
        "var SCOPED_PREFIX = LEGACY_KEY + \":\";",
        "return SCOPED_PREFIX + who.org + \":\" + who.user;",
        "\"gb:session:ready\"",
        "function migrateLegacy(key)",
        "function resetScope()",
        "window.__GB_SESSION__",
        "session.org_id",
    ] {
        checks.check(
            prefs.contains(needle),
            format!("launcher-apps-prefs.js lost scoped-prefs contract: {needle}"),
        );
    }
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    let store = make_store(&[]);
    let mut prefs_a = Prefs::new(store.clone(), "user-a", "org-1");
    prefs_a.set_enabled("mail", false);
    checks.check(
        !prefs_a.is_enabled("mail"),
        "user A disables an app",
    );
    checks.check(
        read_raw(&store, "gb_launcher_disabled_apps:org-1:user-a").is_some(),
        "the preference is stored under org + account",
    );

    let mut prefs_b = Prefs::new(store.clone(), "user-b", "org-1");
    checks.check(
        prefs_b.is_enabled("mail"),
        "user B on the same device does not inherit user A's choice",
    );
    checks.check(
        prefs_b.disabled().is_empty(),
        "user B starts with an empty list",
    );

    let mut prefs_a_org2 = Prefs::new(store.clone(), "user-a", "org-2");
    checks.check(
        prefs_a_org2.is_enabled("mail"),
        "the same account in another organization starts clean",
    );
    prefs_a_org2.set_enabled("mail", false);
    checks.check(
        read_raw(&store, "gb_launcher_disabled_apps:org-2:user-a").is_some(),
        "the second organization gets its own scoped key",
    );

    let legacy_store = make_store(&[(LEGACY_KEY, "[\"docs\"]")]);
    let mut migrated = Prefs::new(legacy_store.clone(), "user-c", "org-9");
    checks.check(
        !migrated.is_enabled("docs"),
        "legacy preferences migrate",
    );
    checks.check(
        read_raw(&legacy_store, LEGACY_KEY).is_none(),
        "the legacy global key is removed after migration",
    );
    checks.check(
        read_raw(&legacy_store, "gb_launcher_disabled_apps:org-9:user-c").is_some(),
        "the migrated list lives in the account scope",
    );

    checks.finish("launcher_prefs_scope")
}

#[cfg(test)]
#[test]
fn launcher_prefs_scope() -> Result<(), String> {
    check()
}
