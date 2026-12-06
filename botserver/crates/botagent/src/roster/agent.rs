//! Named agent (roster entry) model for one person (#3089).
//!
//! A named agent is a persistent, addressable assistant: the person gives it a
//! name (the `@handle` other people and group chats address), a role, its own
//! instructions and an enabled flag. Everything here is pure data: validation,
//! normalization and the create/update patch shapes. Ownership is carried on
//! the agent itself (`user_id`), so a roster that folds another person's frame
//! is refused instead of merged.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use super::error::RosterError;

/// Agents one person may keep in the roster.
pub const MAX_AGENTS: usize = 64;
/// Longest agent name (the `@handle`).
pub const MAX_NAME_LEN: usize = 48;
/// Longest role or job title.
pub const MAX_ROLE_LEN: usize = 120;
/// Longest own-instructions text.
pub const MAX_INSTRUCTIONS_LEN: usize = 8_192;
/// Reserved handle of the human participant of a group chat.
pub const USER_HANDLE: &str = "user";

/// Unix time in milliseconds; `0` when the clock reads before the epoch.
#[must_use]
pub fn now_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// One named agent of one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedAgent {
    /// Stable id; minted on create so history stays attributable.
    pub id: Uuid,
    /// Owner. The only person that can read or edit this agent.
    pub user_id: Uuid,
    /// The `@name` handle, normalized to lower case and unique per roster.
    pub name: String,
    /// Role or job title, shown as the attribution of every reply.
    pub role: String,
    /// Own instructions: how this agent answers.
    #[serde(default)]
    pub instructions: String,
    /// Disabled agents stay in the roster but do not answer.
    pub enabled: bool,
    /// Creation time, unix milliseconds.
    pub created_ms: i64,
    /// Last edit, unix milliseconds.
    pub updated_ms: i64,
}

impl NamedAgent {
    /// The normalized handle of this agent.
    #[must_use]
    pub fn handle(&self) -> String {
        normalize_handle(&self.name)
    }

    /// Validates every field and normalizes the text ones in place.
    pub fn validate(&mut self) -> Result<(), RosterError> {
        self.name = validate_name(&self.name)?;
        self.role = self.role.trim().to_string();
        if self.role.chars().count() > MAX_ROLE_LEN {
            return Err(RosterError::FieldTooLong {
                field: "role",
                max: MAX_ROLE_LEN,
            });
        }
        self.instructions = self.instructions.trim().to_string();
        if self.instructions.chars().count() > MAX_INSTRUCTIONS_LEN {
            return Err(RosterError::FieldTooLong {
                field: "instructions",
                max: MAX_INSTRUCTIONS_LEN,
            });
        }
        Ok(())
    }
}

/// What a create request carries. The server mints id, owner and times.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentDraft {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub instructions: String,
    /// Missing means enabled: a freshly created agent answers.
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl AgentDraft {
    /// Builds the owned agent; `now_ms` is passed so tests are deterministic.
    pub fn into_agent(self, owner: Uuid, now_ms: i64) -> Result<NamedAgent, RosterError> {
        let mut agent = NamedAgent {
            id: Uuid::new_v4(),
            user_id: owner,
            name: self.name,
            role: self.role,
            instructions: self.instructions,
            enabled: self.enabled.unwrap_or(true),
            created_ms: now_ms,
            updated_ms: now_ms,
        };
        agent.validate()?;
        Ok(agent)
    }
}

/// What an update request may change. `None` keeps the current value, so a
/// patch never has to resend fields it does not touch.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl AgentPatch {
    /// Applies the patch to `agent` and returns the validated result.
    pub fn apply(self, mut agent: NamedAgent, now_ms: i64) -> Result<NamedAgent, RosterError> {
        if let Some(name) = self.name {
            agent.name = name;
        }
        if let Some(role) = self.role {
            agent.role = role;
        }
        if let Some(instructions) = self.instructions {
            agent.instructions = instructions;
        }
        if let Some(enabled) = self.enabled {
            agent.enabled = enabled;
        }
        agent.validate()?;
        agent.updated_ms = now_ms.max(agent.created_ms);
        Ok(agent)
    }
}

/// Normalizes a handle the way chat compares it: trimmed and lower case.
#[must_use]
pub fn normalize_handle(name: &str) -> String {
    name.trim().to_lowercase()
}

fn is_handle_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.'
}

/// Validates and normalizes the `@name` handle.
///
/// The handle uses exactly the character set a chat mention accepts, so a name
/// that cannot be typed after `@` can never be created.
pub fn validate_name(name: &str) -> Result<String, RosterError> {
    let handle = normalize_handle(name);
    if handle.is_empty() {
        return Err(RosterError::InvalidName {
            reason: "the name is empty",
        });
    }
    if handle == USER_HANDLE {
        return Err(RosterError::InvalidName {
            reason: "@user is reserved for the human participant",
        });
    }
    if handle.chars().count() > MAX_NAME_LEN {
        return Err(RosterError::FieldTooLong {
            field: "name",
            max: MAX_NAME_LEN,
        });
    }
    let starts_well = handle
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphanumeric());
    let shaped = handle.chars().all(is_handle_char);
    if !starts_well || !shaped {
        return Err(RosterError::InvalidName {
            reason: "use letters, digits, '-', '_' or '.', starting with a letter or digit",
        });
    }
    Ok(handle)
}
