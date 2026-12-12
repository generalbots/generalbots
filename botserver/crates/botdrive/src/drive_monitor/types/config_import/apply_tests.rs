//! The import runs exactly once (#3240).

use anyhow::Result;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use super::apply::{
    apply_plan, ApplyOutcome, SettingsStore, IMPORTED_AT_KEY, IMPORTED_DIGEST_KEY,
    IMPORTED_SUMMARY_KEY, IMPORT_STATUS_COMPLETE, IMPORT_STATUS_FAILED, IMPORT_STATUS_KEY,
};
use super::plan::plan_from_content;

/// Settings store double: the same two operations `ConfigManager` offers.
#[derive(Default)]
struct MemoryStore {
    rows: RefCell<HashMap<String, String>>,
    writes: Cell<usize>,
    fail_on: RefCell<Vec<String>>,
}

impl MemoryStore {
    fn writes(&self) -> usize {
        self.writes.get()
    }

    fn snapshot(&self) -> HashMap<String, String> {
        self.rows.borrow().clone()
    }
}

impl SettingsStore for MemoryStore {
    fn read(&self, key: &str) -> Option<String> {
        self.rows.borrow().get(key).cloned()
    }

    fn write(&self, key: &str, value: &str) -> Result<()> {
        if self.fail_on.borrow().iter().any(|failed| failed == key) {
            return Err(anyhow::anyhow!("refused by the test store"));
        }
        self.writes.set(self.writes.get() + 1);
        self.rows
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }
}

const FILE: &str = "name,value\nllm-model,gpt-5\nhistory-limit,6\nopenai-key,sk-x\n";

#[test]
fn the_first_import_writes_the_settings_it_owns_and_the_marker() {
    let store = MemoryStore::default();
    let plan = plan_from_content(FILE);
    let outcome = apply_plan(&store, &plan, "2026-12-06T10:00:00Z").expect("apply");

    match outcome {
        ApplyOutcome::Applied(report) => {
            assert_eq!(report.written, 2, "llm-model and history-limit");
            assert_eq!(report.unchanged, 0);
            assert!(report.failed.is_empty());
        }
        ApplyOutcome::AlreadyImported { .. } => panic!("first run must import"),
    }
    let rows = store.snapshot();
    assert_eq!(rows.get("llm-model").map(String::as_str), Some("gpt-5"));
    assert_eq!(rows.get("history-limit").map(String::as_str), Some("6"));
    assert_eq!(
        rows.get(IMPORTED_AT_KEY).map(String::as_str),
        Some("2026-12-06T10:00:00Z")
    );
    assert_eq!(rows.get(IMPORTED_DIGEST_KEY).map(String::len), Some(64));
    assert!(rows
        .get(IMPORTED_SUMMARY_KEY)
        .is_some_and(|summary| summary.contains("2 key(s) imported")));
    assert_eq!(
        rows.get(IMPORT_STATUS_KEY).map(String::as_str),
        Some(IMPORT_STATUS_COMPLETE)
    );
    assert!(
        !rows.contains_key("openai-key"),
        "a credential must never reach the settings store"
    );
}

#[test]
fn a_second_import_changes_nothing() {
    let store = MemoryStore::default();
    let plan = plan_from_content(FILE);
    assert!(apply_plan(&store, &plan, "2026-12-06T10:00:00Z").is_ok());
    let after_first = store.snapshot();
    let writes_after_first = store.writes();

    let second = apply_plan(&store, &plan, "2026-12-06T10:05:00Z").expect("second apply");
    assert_eq!(
        second,
        ApplyOutcome::AlreadyImported {
            at: "2026-12-06T10:00:00Z".to_string()
        }
    );
    assert_eq!(
        store.writes(),
        writes_after_first,
        "a re-run writes nothing"
    );
    assert_eq!(
        store.snapshot(),
        after_first,
        "a re-run cannot change a row"
    );
}

#[test]
fn an_already_equal_value_is_counted_unchanged() {
    let store = MemoryStore::default();
    store
        .write("llm-model", "gpt-5")
        .expect("seed an equal value");
    let before = store.writes();
    let plan = plan_from_content("llm-model,gpt-5\n");
    match apply_plan(&store, &plan, "2026-12-06T10:00:00Z").expect("apply") {
        ApplyOutcome::Applied(report) => {
            assert_eq!(report.written, 0);
            assert_eq!(report.unchanged, 1);
        }
        ApplyOutcome::AlreadyImported { .. } => panic!("no marker yet"),
    }
    assert_eq!(
        store.writes(),
        before + 4,
        "three import markers plus status"
    );
}

#[test]
fn a_failed_write_leaves_the_file_retryable() {
    let store = MemoryStore::default();
    store.fail_on.borrow_mut().push("history-limit".to_string());
    let plan = plan_from_content(FILE);
    match apply_plan(&store, &plan, "2026-12-06T10:00:00Z").expect("apply") {
        ApplyOutcome::Applied(report) => {
            assert_eq!(report.written, 1);
            assert_eq!(report.failed, vec!["history-limit".to_string()]);
        }
        ApplyOutcome::AlreadyImported { .. } => panic!("first run must import"),
    }
    assert!(
        !store.snapshot().contains_key(IMPORTED_AT_KEY),
        "a partial import must not be marked done"
    );
    assert_eq!(
        store.snapshot().get(IMPORT_STATUS_KEY).map(String::as_str),
        Some(IMPORT_STATUS_FAILED)
    );
}
