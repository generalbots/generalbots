//! Rust VM/filesystem reimplementation of
//! `botui/tests/drive_knowledge_toggle.test.js` and the settings module it
//! exercises (`botui/ui/suite/settings/main/08_preview.js`).

#![allow(dead_code)]

use super::{read_rel, Checks};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
struct Storage {
    data: BTreeMap<String, String>,
}

impl Storage {
    fn from_initial(initial: &[(&str, &str)]) -> Self {
        let mut data = BTreeMap::new();
        for (key, value) in initial {
            data.insert((*key).to_string(), (*value).to_string());
        }
        Self { data }
    }

    fn get_item(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    fn set_item(&mut self, key: &str, value: &str) {
        self.data.insert(key.to_string(), value.to_string());
    }
}

#[derive(Default)]
struct Checkbox {
    checked: bool,
}

struct Event {
    event_type: String,
    enabled: bool,
}

struct Module {
    storage: Storage,
    checkbox: Checkbox,
    events: Vec<Event>,
    toasts: Vec<String>,
}

impl Module {
    fn load(initial: &[(&str, &str)]) -> Self {
        Self {
            storage: Storage::from_initial(initial),
            checkbox: Checkbox::default(),
            events: Vec::new(),
            toasts: Vec::new(),
        }
    }

    fn sync_index_all_drive(&mut self) {
        self.checkbox.checked = self.storage.get_item("gb-index-all-drive").as_deref() != Some("false");
    }

    fn toggle_index_all_drive(&mut self) {
        let enabled = self.checkbox.checked;
        self.storage
            .set_item("gb-index-all-drive", if enabled { "true" } else { "false" });
        self.toasts.push(
            if enabled {
                "Drive files enabled as chat context"
            } else {
                "Drive files removed from chat context"
            }
            .to_string(),
        );
        self.events.push(Event {
            event_type: "gb-index-all-drive-changed".to_string(),
            enabled,
        });
    }
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    checks: &mut Checks,
    actual: T,
    expected: T,
    label: &str,
) {
    let ok = actual == expected;
    let extra = format!("expected: {expected:?}\n  actual: {actual:?}");
    checks.check_with(ok, label, extra);
}

pub fn drive_knowledge_toggle_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();

    // The model mirrors the shipped module; keep a light source contract so
    // drift in the settings module is visible to this port.
    let source = read_rel(root, "botui/ui/suite/settings/main/08_preview.js");
    checks.check(
        source.contains("window.toggleIndexAllDrive = function"),
        "toggle handler is exported",
    );
    checks.check(
        source.contains("function syncIndexAllDrive()"),
        "sync helper exists",
    );
    checks.check(
        source.contains(r#"localStorage.getItem("gb-index-all-drive") !== "false""#),
        "default-on storage contract is present",
    );
    checks.check(
        source.contains(r#""gb-index-all-drive-changed""#),
        "change event name is present",
    );

    let mut loaded = Module::load(&[]);
    loaded.sync_index_all_drive();
    expect_eq(
        &mut checks,
        loaded.checkbox.checked,
        true,
        "default is on when the key is absent",
    );

    let mut loaded = Module::load(&[("gb-index-all-drive", "false")]);
    loaded.sync_index_all_drive();
    expect_eq(
        &mut checks,
        loaded.checkbox.checked,
        false,
        "stored off survives a reload",
    );

    loaded.checkbox.checked = true;
    loaded.toggle_index_all_drive();
    expect_eq(
        &mut checks,
        loaded.storage.get_item("gb-index-all-drive"),
        Some("true".to_string()),
        "on is persisted",
    );
    expect_eq(&mut checks, loaded.events.len(), 1, "one change event is fired");
    expect_eq(
        &mut checks,
        loaded.events[0].event_type.clone(),
        "gb-index-all-drive-changed".to_string(),
        "event name",
    );
    expect_eq(
        &mut checks,
        loaded.events[0].enabled,
        true,
        "event says enabled",
    );

    loaded.checkbox.checked = false;
    loaded.toggle_index_all_drive();
    expect_eq(
        &mut checks,
        loaded.storage.get_item("gb-index-all-drive"),
        Some("false".to_string()),
        "off is persisted",
    );
    expect_eq(
        &mut checks,
        loaded.events[1].enabled,
        false,
        "event says disabled",
    );

    checks
}
