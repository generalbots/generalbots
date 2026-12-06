//! Contract tests for [`super`] — Settings → Agent Mode (#3246).
//!
//! Three rules: the stored setting wins, an absent setting falls back to the
//! code default, and the process environment is never consulted.

use super::{
    AgentModeSettings, AgentModeUpdate, DEFAULT_IDLE_TIMEOUT_SECS,
    DEFAULT_MAX_SNAPSHOTS_PER_SESSION, DEFAULT_VM_CPU, DEFAULT_VM_LAUNCH_WAIT_SECS,
    DEFAULT_VM_MEMORY, KEY_IDLE_TIMEOUT_SECS, KEY_MAX_SNAPSHOTS_PER_SESSION, KEY_VM_CPU,
    KEY_VM_LAUNCH_WAIT_SECS, KEY_VM_MEMORY,
};
use std::collections::HashMap;

fn secret(fields: &[(&str, &str)]) -> HashMap<String, String> {
    fields
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn the_stored_setting_wins() {
    let stored = secret(&[
        (KEY_VM_CPU, "4"),
        (KEY_VM_MEMORY, "8GiB"),
        (KEY_IDLE_TIMEOUT_SECS, "600"),
        (KEY_MAX_SNAPSHOTS_PER_SESSION, "3"),
        (KEY_VM_LAUNCH_WAIT_SECS, "1200"),
    ]);
    let settings = AgentModeSettings::from_secret(&stored);
    assert_eq!(settings.vm_cpu, "4");
    assert_eq!(settings.vm_memory, "8GiB");
    assert_eq!(settings.idle_timeout_secs, 600);
    assert_eq!(settings.max_snapshots_per_session, 3);
    assert_eq!(settings.vm_launch_wait_secs, 1200);
}

#[test]
fn an_absent_setting_uses_the_code_default() {
    let settings = AgentModeSettings::from_secret(&HashMap::new());
    assert_eq!(settings, AgentModeSettings::default());
    assert_eq!(settings.vm_cpu, DEFAULT_VM_CPU);
    assert_eq!(settings.vm_memory, DEFAULT_VM_MEMORY);
    assert_eq!(settings.idle_timeout_secs, DEFAULT_IDLE_TIMEOUT_SECS);
    assert_eq!(
        settings.max_snapshots_per_session,
        DEFAULT_MAX_SNAPSHOTS_PER_SESSION
    );
    assert_eq!(settings.vm_launch_wait_secs, DEFAULT_VM_LAUNCH_WAIT_SECS);
}

#[test]
fn the_environment_is_ignored() {
    // The five names the issue removes, set to values that differ from every
    // default: resolution must not see them.
    let previous: Vec<(String, Option<String>)> = [
        ("AGENT_VM_CPU", "8"),
        ("AGENT_VM_MEMORY", "16GiB"),
        ("AGENT_IDLE_TIMEOUT_SECS", "30"),
        ("AGENT_MAX_SNAPSHOTS_PER_SESSION", "99"),
        ("AGENT_VM_LAUNCH_WAIT_SECS", "1800"),
    ]
    .iter()
    .map(|(name, value)| {
        let previous = std::env::var(*name).ok();
        std::env::set_var(name, value);
        (name.to_string(), previous)
    })
    .collect();

    let settings = AgentModeSettings::from_secret(&HashMap::new());

    for (name, previous) in previous {
        match previous {
            Some(value) => std::env::set_var(&name, value),
            None => std::env::remove_var(&name),
        }
    }

    assert_eq!(settings, AgentModeSettings::default());
}

#[test]
fn an_invalid_stored_value_falls_back_to_the_default() {
    let stored = secret(&[
        (KEY_VM_CPU, "   "),
        (KEY_VM_MEMORY, "1GiB; rm -rf /"),
        (KEY_IDLE_TIMEOUT_SECS, "0"),
        (KEY_MAX_SNAPSHOTS_PER_SESSION, "-4"),
        (KEY_VM_LAUNCH_WAIT_SECS, "5"),
    ]);
    assert_eq!(AgentModeSettings::from_secret(&stored), AgentModeSettings::default());
}

#[test]
fn a_partial_update_keeps_the_stored_fields() {
    let mut stored = secret(&[
        (KEY_VM_CPU, "2"),
        (KEY_VM_MEMORY, "3GiB"),
        (KEY_IDLE_TIMEOUT_SECS, "900"),
        (KEY_MAX_SNAPSHOTS_PER_SESSION, "5"),
        (KEY_VM_LAUNCH_WAIT_SECS, "1200"),
    ]);
    let update = AgentModeUpdate {
        vm_cpu: Some("4".to_string()),
        ..AgentModeUpdate::default()
    };
    let settings = update.merge(&mut stored);
    assert_eq!(settings.vm_cpu, "4");
    assert_eq!(settings.vm_memory, "3GiB");
    assert_eq!(settings.idle_timeout_secs, 900);
    assert_eq!(settings.vm_launch_wait_secs, 1200);
    assert_eq!(stored.get(KEY_VM_MEMORY).map(String::as_str), Some("3GiB"));
}

#[test]
fn every_stored_field_round_trips_through_the_secret() {
    let settings = AgentModeSettings {
        vm_cpu: "3".to_string(),
        vm_memory: "6GiB".to_string(),
        idle_timeout_secs: 7200,
        max_snapshots_per_session: 7,
        vm_launch_wait_secs: 1000,
    };
    let fields: HashMap<String, String> = settings.to_secret_fields()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    assert_eq!(AgentModeSettings::from_secret(&fields), settings);
}
