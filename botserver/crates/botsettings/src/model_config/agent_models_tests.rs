//! Contract tests for [`super`] — the per-agent model switches (#3260).

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

const DEFAULT_ID: &str = "default";

fn claude() -> Vec<ModelOption> {
    vec![
        ModelOption::new("default", "CLI default"),
        ModelOption::new("opus", "Opus (latest)"),
        ModelOption::new("sonnet", "Sonnet (latest)"),
    ]
}

fn ids(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

/// The database's upsert, in memory: one row per (user, provider).
#[derive(Default)]
struct MapStore {
    rows: RefCell<HashMap<(Uuid, String), Vec<String>>>,
    writes: RefCell<usize>,
}

impl ToggleStore for MapStore {
    fn load(&self, user_id: Uuid, provider: &str) -> Result<Option<Vec<String>>, String> {
        Ok(self.rows.borrow().get(&(user_id, provider.to_string())).cloned())
    }

    fn save(&self, user_id: Uuid, provider: &str, enabled: &[String]) -> Result<(), String> {
        *self.writes.borrow_mut() += 1;
        self.rows
            .borrow_mut()
            .insert((user_id, provider.to_string()), enabled.to_vec());
        Ok(())
    }
}

struct FailingStore;

impl ToggleStore for FailingStore {
    fn load(&self, _user_id: Uuid, _provider: &str) -> Result<Option<Vec<String>>, String> {
        Err("connection refused".to_string())
    }

    fn save(&self, _user_id: Uuid, _provider: &str, _enabled: &[String]) -> Result<(), String> {
        Err("connection refused".to_string())
    }
}

#[test]
fn a_saved_list_is_read_back_and_written_once() {
    let store = MapStore::default();
    let owner = Owner::from_authenticated(Uuid::new_v4());
    let saved = write_toggles(&store, owner, "claude-code", &ids(&["sonnet", "default"]), &claude());
    assert_eq!(saved, Ok(ids(&["default", "sonnet"])));
    assert_eq!(
        read_toggles(&store, owner, "claude-code", DEFAULT_ID),
        ids(&["default", "sonnet"])
    );
    assert_eq!(*store.writes.borrow(), 1);
    assert_eq!(store.rows.borrow().len(), 1, "one row per user and agent");
}

#[test]
fn writing_the_same_payload_twice_is_idempotent() {
    let store = MapStore::default();
    let owner = Owner::from_authenticated(Uuid::new_v4());
    let payload = ids(&["opus", "default"]);
    let first = write_toggles(&store, owner, "claude-code", &payload, &claude());
    let second = write_toggles(&store, owner, "claude-code", &payload, &claude());
    assert_eq!(first, second);
    assert_eq!(store.rows.borrow().len(), 1, "the upsert keeps one row");
    assert_eq!(
        validate(&payload, &claude()),
        validate(&validate(&payload, &claude()).unwrap_or_default(), &claude()),
        "a validated list validates to itself"
    );
}

#[test]
fn one_person_cannot_read_or_write_another_persons_switches() {
    let store = MapStore::default();
    let alice = Owner::from_authenticated(Uuid::new_v4());
    let bob = Owner::from_authenticated(Uuid::new_v4());
    assert!(write_toggles(&store, alice, "claude-code", &ids(&["opus"]), &claude()).is_ok());
    assert_eq!(
        read_toggles(&store, bob, "claude-code", DEFAULT_ID),
        ids(&[DEFAULT_ID]),
        "an untouched person sees only the default"
    );
    assert!(write_toggles(&store, bob, "claude-code", &ids(&["sonnet"]), &claude()).is_ok());
    assert_eq!(
        read_toggles(&store, alice, "claude-code", DEFAULT_ID),
        ids(&["opus"]),
        "the other person's write left Alice's row alone"
    );
    assert_eq!(store.rows.borrow().len(), 2, "one row per person");
}

#[test]
fn a_switched_off_model_is_refused_with_its_own_reason() {
    let enabled = effective(Some(ids(&["default"])), DEFAULT_ID);
    let error = choose("opus", "Claude Code", &claude(), &enabled)
        .expect_err("a switched-off model must not run");
    assert!(error.is_switched_off());
    assert_eq!(error.kind(), "switched_off");
    assert_eq!(error.model(), "opus");
    assert_eq!(error.label(), "Claude Code");
    assert!(error.to_string().contains("opus") && error.to_string().contains("Claude Code"));
}

#[test]
fn a_model_outside_the_list_is_unavailable_not_switched_off() {
    let error = choose("gpt-4o", "Claude Code", &claude(), &ids(&["default"]));
    assert_eq!(
        error,
        Err(ChoiceError::Unavailable {
            model: "gpt-4o".to_string(),
            label: "Claude Code".to_string(),
        })
    );
    assert_eq!(error.map(|_| ()).map_err(|e| e.kind()), Err("unavailable"));
}

#[test]
fn an_enabled_model_runs_and_a_kept_live_only_id_still_runs() {
    let enabled = ids(&["opus", "live-only"]);
    assert_eq!(choose("opus", "Claude Code", &claude(), &enabled), Ok("opus".to_string()));
    assert_eq!(
        choose("live-only", "Claude Code", &claude(), &enabled),
        Ok("live-only".to_string()),
        "the menu keeps a live-only id, so the turn keeps it too"
    );
}

#[test]
fn validation_keeps_list_order_and_refuses_unknown_ids() {
    let requested = ids(&["sonnet", "default", "sonnet"]);
    assert_eq!(validate(&requested, &claude()), Ok(ids(&["default", "sonnet"])));
    assert_eq!(
        validate(&ids(&["nope"]), &claude()),
        Err(ToggleError::UnknownModel("nope".to_string()))
    );
    assert_eq!(validate(&[], &claude()), Ok(Vec::new()), "everything may be off");
}

#[test]
fn only_the_cli_default_is_on_until_the_person_saves() {
    assert_eq!(effective(None, DEFAULT_ID), ids(&[DEFAULT_ID]));
    assert_eq!(effective(Some(Vec::new()), DEFAULT_ID), Vec::<String>::new());
    let rows = rows(&claude(), &effective(None, DEFAULT_ID), DEFAULT_ID);
    assert_eq!(rows[0].id, "default");
    assert!(rows[0].enabled && rows[0].default);
    assert!(rows[1..].iter().all(|r| !r.enabled && !r.default));
}

#[test]
fn the_snapshot_carries_everything_the_settings_panel_paints() {
    let known = claude();
    let enabled = ids(&["default", "opus"]);
    let view = snapshot("claude-code", "Claude Code", DEFAULT_ID, &known, &enabled);
    assert_eq!(view.provider, "claude-code");
    assert_eq!(view.label, "Claude Code");
    assert_eq!(view.default_id, DEFAULT_ID);
    assert_eq!((view.enabled_count, view.total), (2, 3));
    assert_eq!(view.models.len(), 3);
    assert_eq!(view.models[0].id, "default");
    assert!(view.models[0].enabled && view.models[0].default);
    assert!(view.models[1].enabled && !view.models[1].default);
    assert!(!view.models[2].enabled);
    let body = serde_json::to_value(&view).unwrap_or_default();
    assert_eq!(body["enabled_count"], 2);
    assert_eq!(body["models"][1]["label"], "Opus (latest)");
}

#[test]
fn the_menu_lists_enabled_models_and_keeps_unknown_ids() {
    let menu = menu(&claude(), &ids(&["live-only", "sonnet"]));
    assert_eq!(menu, vec![ModelOption::new("sonnet", "Sonnet (latest)"), ModelOption::new("live-only", "live-only")]);
}

#[test]
fn a_store_failure_is_reported_not_swallowed() {
    let owner = Owner::from_authenticated(Uuid::new_v4());
    let error = write_toggles(&FailingStore, owner, "claude-code", &ids(&["opus"]), &claude());
    assert_eq!(error, Err(ToggleError::Store("connection refused".to_string())));
    assert_eq!(
        error.map(|_| ()).map_err(|e| e.kind()),
        Err("store_failed")
    );
    assert_eq!(
        read_toggles(&FailingStore, owner, "claude-code", DEFAULT_ID),
        ids(&[DEFAULT_ID]),
        "an unreadable store shows only the default"
    );
}
