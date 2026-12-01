//! Named persistent agents: the roster model (#3089).
//!
//! A named agent is a first-class object with its own role, model, memory and
//! skills — not an ephemeral sub-agent of one run. This module owns the shape
//! of the object, its validation and the normalization of its `@name` handle;
//! `roster_registry` owns the process-local hot copy, `rooms` opens a group
//! room around resolved agents and `agent_log` owns the durable frames that
//! make the roster survive a restart.
//!
//! The name is the handle people type after `@`, so it uses exactly the
//! character set `mention::parse_mentions` accepts.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::bot::bounded;

/// Named agents one bot may keep in its roster.
pub const MAX_AGENTS: usize = 64;
/// Skills one agent may declare.
pub const MAX_SKILLS: usize = 16;
/// Longest skill label.
pub const MAX_SKILL_LEN: usize = 64;
/// Longest agent name (the `@name` handle).
pub const MAX_NAME_LEN: usize = 48;
/// Longest role or title.
pub const MAX_TITLE_LEN: usize = 120;
/// Longest model identifier.
pub const MAX_MODEL_LEN: usize = 120;
/// Longest own-memory text.
pub const MAX_MEMORY_LEN: usize = 8_192;
/// Longest avatar reference.
pub const MAX_AVATAR_LEN: usize = 128;

/// One named agent of a bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedAgent {
    /// Stable id (UUID text). Empty on create: the registry mints one.
    #[serde(default)]
    pub id: String,
    /// The `@name` handle, unique inside one bot roster.
    pub name: String,
    /// Role or job title, shown as the attribution of every turn.
    #[serde(default)]
    pub title: String,
    /// Own model; empty inherits the model configured for the bot.
    #[serde(default)]
    pub model: String,
    /// Own memory: private notes the agent answers from.
    #[serde(default)]
    pub memory: String,
    /// Own skills.
    #[serde(default)]
    pub skills: Vec<String>,
    /// Local avatar asset or emoji. A remote URL is refused.
    #[serde(default)]
    pub avatar: String,
    /// Creation time, unix milliseconds (UTC).
    pub created_ms: i64,
}

impl NamedAgent {
    /// An agent with a name and a role; everything else stays empty and is
    /// filled by the caller.
    #[must_use]
    pub fn new(name: &str, title: &str) -> Self {
        Self {
            id: String::new(),
            name: name.to_string(),
            title: title.to_string(),
            model: String::new(),
            memory: String::new(),
            skills: Vec::new(),
            avatar: String::new(),
            created_ms: i64::try_from(bounded::now_ms()).unwrap_or(i64::MAX),
        }
    }

    /// Sets the model this agent answers with.
    #[must_use]
    pub fn with_model(mut self, model: &str) -> Self {
        self.model = model.to_string();
        self
    }

    /// Sets the private memory of this agent.
    #[must_use]
    pub fn with_memory(mut self, memory: &str) -> Self {
        self.memory = memory.to_string();
        self
    }

    /// Sets the skills of this agent.
    #[must_use]
    pub fn with_skills(mut self, skills: &[&str]) -> Self {
        self.skills = skills.iter().map(|skill| (*skill).to_string()).collect();
        self
    }

    /// Sets the local avatar of this agent.
    #[must_use]
    pub fn with_avatar(mut self, avatar: &str) -> Self {
        self.avatar = avatar.to_string();
        self
    }

    /// The normalized handle of this agent.
    #[must_use]
    pub fn normalized_name(&self) -> String {
        normalize_name(&self.name)
    }
}

/// Normalizes an agent name the same way a mention handle is normalized.
#[must_use]
pub fn normalize_name(name: &str) -> String {
    name.trim().to_lowercase()
}

fn is_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.'
}

/// Rejects an agent that cannot be stored: the name is the handle people type
/// after `@`, so it must be usable in a mention, and every free-text field is
/// bounded so one agent cannot bloat the roster or the frames it writes.
pub fn validate(agent: &NamedAgent) -> Result<(), String> {
    let name = agent.name.trim();
    if name.is_empty() {
        return Err("an agent needs a name".to_string());
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(format!(
            "an agent name holds at most {MAX_NAME_LEN} characters"
        ));
    }
    if !matches!(name.chars().next(), Some(first) if first.is_ascii_alphanumeric())
        || !name.chars().all(is_name_char)
    {
        return Err("an agent name uses letters, digits, '-', '_' or '.'".to_string());
    }
    let title = agent.title.trim();
    if title.is_empty() {
        return Err("an agent needs a role or title".to_string());
    }
    if title.chars().count() > MAX_TITLE_LEN {
        return Err(format!(
            "an agent title holds at most {MAX_TITLE_LEN} characters"
        ));
    }
    if agent.model.trim().chars().count() > MAX_MODEL_LEN {
        return Err(format!(
            "an agent model holds at most {MAX_MODEL_LEN} characters"
        ));
    }
    if agent.memory.chars().count() > MAX_MEMORY_LEN {
        return Err(format!(
            "an agent memory holds at most {MAX_MEMORY_LEN} characters"
        ));
    }
    if agent.skills.len() > MAX_SKILLS {
        return Err(format!("an agent declares at most {MAX_SKILLS} skills"));
    }
    for skill in &agent.skills {
        let skill = skill.trim();
        if skill.is_empty() {
            return Err("an agent skill cannot be empty".to_string());
        }
        if skill.chars().count() > MAX_SKILL_LEN {
            return Err(format!(
                "an agent skill holds at most {MAX_SKILL_LEN} characters"
            ));
        }
    }
    let avatar = agent.avatar.trim();
    if avatar.chars().count() > MAX_AVATAR_LEN {
        return Err(format!(
            "an agent avatar holds at most {MAX_AVATAR_LEN} characters"
        ));
    }
    if avatar.starts_with("http://") || avatar.starts_with("https://") {
        return Err("an agent avatar is a local asset or an emoji, never a remote URL".to_string());
    }
    Ok(())
}

/// The stored form of an agent: trimmed fields, empty skills dropped.
pub fn stored(agent: &NamedAgent) -> NamedAgent {
    let mut stored = agent.clone();
    stored.name = agent.name.trim().to_string();
    stored.title = agent.title.trim().to_string();
    stored.model = agent.model.trim().to_string();
    stored.avatar = agent.avatar.trim().to_string();
    stored.skills = agent
        .skills
        .iter()
        .map(|skill| skill.trim().to_string())
        .filter(|skill| !skill.is_empty())
        .collect();
    stored
}

/// The canonical durable thread of one roster.
#[must_use]
pub fn roster_thread(bot_id: Uuid) -> String {
    format!("agent-roster:{bot_id}")
}

#[cfg(test)]
#[path = "roster_tests.rs"]
mod tests;
