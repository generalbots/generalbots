//! Per-agent model switches (#3260).
//!
//! A subscription agent (Claude Code, Codex, Antigravity) offers a list of
//! models. The person switches on the ones the chat menu should offer; the
//! list is stored per user and per agent in
//! `user_llm_accounts.metadata.enabled_models`.
//!
//! This module is the contract the HTTP layer and the chat turn share, and it
//! is deliberately free of database, VM and HTTP code:
//!
//! - [`validate`] / [`effective`] — what a `PUT` may store and what a `GET`
//!   shows (with nothing stored only the CLI default is on);
//! - [`choose`] — the chat turn's check: a model that is switched off is
//!   refused with [`ChoiceError::SwitchedOff`], never replaced by another
//!   provider;
//! - [`snapshot`] / [`rows`] / [`menu`] — everything the Settings panel and
//!   the chat picker paint, from one read;
//! - [`read_toggles`] / [`write_toggles`] over [`ToggleStore`] — persistence
//!   and the authorization boundary ([`Owner`] comes from the authenticated
//!   person, never from a request body).

use std::fmt;

use serde::Serialize;
use uuid::Uuid;

/// One model an agent offers, as the panels need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
}

impl ModelOption {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into() }
    }
}

/// One row of the Settings panel's model list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub default: bool,
}

/// The result of a read or a write, in the shape the Settings panel paints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub provider: String,
    pub label: String,
    /// The id that runs the CLI without `--model`.
    pub default_id: String,
    pub enabled_count: usize,
    pub total: usize,
    pub models: Vec<Row>,
}

/// Why a `PUT` payload cannot be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToggleError {
    /// The payload names a model the agent does not offer.
    UnknownModel(String),
    /// The store refused the write; the cause is logged where it happened.
    Store(String),
}

impl ToggleError {
    /// The machine-readable kind, for callers that map statuses.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::UnknownModel(_) => "unknown_model",
            Self::Store(_) => "store_failed",
        }
    }

    /// The English fallback sentence.
    pub fn message(&self) -> String {
        match self {
            Self::UnknownModel(model) => format!("unknown model: {model}"),
            Self::Store(_) => "the model switches could not be saved".to_string(),
        }
    }
}

impl fmt::Display for ToggleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

/// Why a chat turn cannot answer with the model it asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// The agent offers the model but the person switched it off.
    SwitchedOff { model: String, label: String },
    /// The agent does not offer the model.
    Unavailable { model: String, label: String },
    /// The agent's CLI takes no `--model` at all.
    NoChoice { model: String, label: String },
}

impl ChoiceError {
    /// The typed reason: the caller adds `agent` and maps it to a refusal code.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SwitchedOff { .. } => "switched_off",
            Self::Unavailable { .. } => "unavailable",
            Self::NoChoice { .. } => "no_choice",
        }
    }

    pub fn model(&self) -> &str {
        match self {
            Self::SwitchedOff { model, .. }
            | Self::Unavailable { model, .. }
            | Self::NoChoice { model, .. } => model,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::SwitchedOff { label, .. }
            | Self::Unavailable { label, .. }
            | Self::NoChoice { label, .. } => label,
        }
    }

    /// True when the only fix is switching the model on in Settings.
    pub fn is_switched_off(&self) -> bool {
        matches!(self, Self::SwitchedOff { .. })
    }
}

impl fmt::Display for ChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SwitchedOff { model, label } => write!(
                f,
                "The model \u{201c}{model}\u{201d} is switched off for {label}. Switch it on in Settings or choose another model."
            ),
            Self::Unavailable { model, label } => write!(
                f,
                "The model \u{201c}{model}\u{201d} is not available for {label}. Choose another model in the chat menu."
            ),
            Self::NoChoice { label, .. } => {
                write!(f, "{label} does not offer a choice of model.")
            }
        }
    }
}

/// The ids a `PUT` may store: every id must be in the list; the result keeps
/// the list's order and drops duplicates.
pub fn validate(requested: &[String], known: &[ModelOption]) -> Result<Vec<String>, ToggleError> {
    if let Some(unknown) = requested.iter().find(|id| !known.iter().any(|m| &m.id == *id)) {
        return Err(ToggleError::UnknownModel(unknown.clone()));
    }
    Ok(known
        .iter()
        .filter(|m| requested.contains(&m.id))
        .map(|m| m.id.clone())
        .collect())
}

/// The ids in effect: what was stored, else only the CLI default.
pub fn effective(stored: Option<Vec<String>>, default_id: &str) -> Vec<String> {
    stored.unwrap_or_else(|| vec![default_id.to_string()])
}

/// The chat turn's check. An id the list no longer knows but the person kept
/// on (a live model while the VM sleeps) keeps running, exactly as the menu
/// keeps showing it.
pub fn choose(
    model: &str,
    provider_label: &str,
    known: &[ModelOption],
    enabled: &[String],
) -> Result<String, ChoiceError> {
    if enabled.iter().any(|id| id == model) {
        return Ok(model.to_string());
    }
    if known.iter().any(|m| m.id == model) {
        return Err(ChoiceError::SwitchedOff {
            model: model.to_string(),
            label: provider_label.to_string(),
        });
    }
    Err(ChoiceError::Unavailable {
        model: model.to_string(),
        label: provider_label.to_string(),
    })
}

/// The Settings panel's rows.
pub fn rows(known: &[ModelOption], enabled: &[String], default_id: &str) -> Vec<Row> {
    known
        .iter()
        .map(|m| Row {
            id: m.id.clone(),
            label: m.label.clone(),
            enabled: enabled.contains(&m.id),
            default: m.id == default_id,
        })
        .collect()
}

/// The chat menu: the enabled ids in list order, then ids the list does not
/// know (kept with their own id as the label).
pub fn menu(known: &[ModelOption], enabled: &[String]) -> Vec<ModelOption> {
    let mut ordered: Vec<ModelOption> = known
        .iter()
        .filter(|m| enabled.contains(&m.id))
        .cloned()
        .collect();
    ordered.extend(
        enabled
            .iter()
            .filter(|id| !known.iter().any(|m| &m.id == *id))
            .map(|id| ModelOption::new(id.clone(), id.clone())),
    );
    ordered
}

/// Everything a read paints, in one body.
pub fn snapshot(
    provider: &str,
    label: &str,
    default_id: &str,
    known: &[ModelOption],
    enabled: &[String],
) -> Snapshot {
    let models = rows(known, enabled, default_id);
    Snapshot {
        provider: provider.to_string(),
        label: label.to_string(),
        default_id: default_id.to_string(),
        // Counted from the rows, so "N of T" can never exceed T when a kept
        // live-only id is on but the list no longer names it.
        enabled_count: models.iter().filter(|row| row.enabled).count(),
        total: models.len(),
        models,
    }
}

/// Where a person's switches live. The database implements it; the tests use
/// an in-memory map, so the contract is proven without a live server.
pub trait ToggleStore {
    fn load(&self, user_id: Uuid, provider: &str) -> Result<Option<Vec<String>>, String>;
    fn save(&self, user_id: Uuid, provider: &str, enabled: &[String]) -> Result<(), String>;
}

/// The only identity a toggle operation may use: the authenticated person.
/// It is built from the auth middleware's user id, never from a request body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner(Uuid);

impl Owner {
    pub fn from_authenticated(user_id: Uuid) -> Self {
        Self(user_id)
    }

    pub fn id(self) -> Uuid {
        self.0
    }
}

/// Reads the person's switches; an unreadable store behaves like no saved
/// list (only the default is on) and is logged.
pub fn read_toggles(
    store: &dyn ToggleStore,
    owner: Owner,
    provider: &str,
    default_id: &str,
) -> Vec<String> {
    let stored = match store.load(owner.id(), provider) {
        Ok(stored) => stored,
        Err(error) => {
            log::warn!("[agent_models] cannot read switches for {provider}: {error}");
            None
        }
    };
    effective(stored, default_id)
}

/// Validates, stores and reads back so the response is exactly what a reload
/// shows. Writing the same payload twice leaves the same state.
pub fn write_toggles(
    store: &dyn ToggleStore,
    owner: Owner,
    provider: &str,
    requested: &[String],
    known: &[ModelOption],
) -> Result<Vec<String>, ToggleError> {
    let enabled = validate(requested, known)?;
    store
        .save(owner.id(), provider, &enabled)
        .map_err(ToggleError::Store)?;
    store
        .load(owner.id(), provider)
        .map_err(ToggleError::Store)
        .map(|stored| stored.unwrap_or(enabled))
}

#[cfg(test)]
#[path = "agent_models_tests.rs"]
mod agent_models_tests;
