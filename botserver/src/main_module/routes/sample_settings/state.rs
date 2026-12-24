//! Persisted per-user sample selection.

use botsettings::settings_api::read_pref;
use serde::{Deserialize, Serialize};

use super::catalog::{canonical_supported, normalize_groups, template_exists};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct StoredSelection {
    #[serde(default)]
    pub(super) template: Option<String>,
    #[serde(default)]
    pub(super) groups: Vec<String>,
    #[serde(default)]
    pub(super) revision: u64,
    #[serde(default)]
    pub(super) locale: Option<String>,
    #[serde(default)]
    pub(super) last_template: Option<String>,
}

pub(super) fn sanitize_stored(mut state: StoredSelection) -> StoredSelection {
    let template_valid = state.template.as_deref().is_some_and(template_exists);
    if !template_valid {
        state.template = None;
        state.groups.clear();
    }
    if state.template.is_none() {
        state.groups.clear();
    }
    state.groups = match normalize_groups(&state.groups) {
        Ok(groups) => groups,
        Err(_) => Vec::new(),
    };
    let last_valid = state
        .last_template
        .as_deref()
        .is_some_and(template_exists);
    if !last_valid {
        state.last_template = state.template.clone();
    }
    let locale_valid = state
        .locale
        .as_deref()
        .map(|locale| canonical_supported(locale).is_some());
    match locale_valid {
        Some(false) => {
            state.locale = state.template.as_ref().map(|_| "en".to_string());
        }
        None if state.template.is_some() => {
            state.locale = Some("en".to_string());
        }
        _ => {}
    }
    state
}

pub(super) fn load_state(conn: &mut diesel::PgConnection, user_id: uuid::Uuid) -> StoredSelection {
    let value = read_pref(conn, user_id, super::SAMPLE_PREF_KEY);
    if value.is_null() {
        return StoredSelection::default();
    }
    match serde_json::from_value::<StoredSelection>(value) {
        Ok(state) => sanitize_stored(state),
        Err(_) => StoredSelection::default(),
    }
}

