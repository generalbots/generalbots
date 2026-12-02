//! Named persistent agents: the process-local roster registry (#3089).
//!
//! The durable frames in `agent_log` are the source of truth; this registry is
//! the hot copy a request reads. It is bounded (#2541): an evicted scope is
//! rehydrated from the frames, so the cache can neither grow without limit nor
//! lose an agent for good.
//!
//! Wiring contract for the HTTP layer (which lives outside this module):
//! create / update → [`RosterRegistry::upsert`] + `agent_log::persist_agent`
//! delete          → [`RosterRegistry::remove`] + `agent_log::persist_agent`
//!                   (delete) + `rooms::purge_agent` on every open room
//! boot / room     → `agent_log::load_roster` + [`RosterRegistry::hydrate`]

use std::sync::{Mutex, MutexGuard, OnceLock};

use uuid::Uuid;

use crate::core::bot::bounded::{self, BoundedMap};

use super::roster::{self, NamedAgent};

/// One bot roster.
#[derive(Debug, Default, Clone)]
struct Scope {
    agents: Vec<NamedAgent>,
}

/// Process-local hot copy of every roster.
pub struct RosterRegistry {
    scopes: Mutex<BoundedMap<Uuid, Scope>>,
}

impl Default for RosterRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RosterRegistry {
    /// Builds a registry with the documented bounds.
    #[must_use]
    pub fn new() -> Self {
        Self {
            scopes: Mutex::new(BoundedMap::new(
                bounded::cap_from_env("GB_AGENT_ROSTER_CAP", 512),
                bounded::ttl_from_env("GB_AGENT_ROSTER_TTL_MS", 24 * 60 * 60 * 1000),
            )),
        }
    }

    /// The process-wide registry.
    #[must_use]
    pub fn global() -> &'static RosterRegistry {
        static REGISTRY: OnceLock<RosterRegistry> = OnceLock::new();
        REGISTRY.get_or_init(RosterRegistry::new)
    }

    fn lock(&self) -> MutexGuard<'_, BoundedMap<Uuid, Scope>> {
        match self.scopes.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Stores one agent and returns the stored copy. The handle is unique
    /// inside a bot roster: a second agent with the same name is refused
    /// instead of shadowing the first one, and an update keeps the original
    /// `created_ms` so history stays attributable.
    pub fn upsert(&self, bot_id: Uuid, agent: &NamedAgent) -> Result<NamedAgent, String> {
        roster::validate(agent)?;
        let mut stored = roster::stored(agent);
        if stored.id.trim().is_empty() {
            stored.id = Uuid::new_v4().to_string();
        }
        let handle = stored.normalized_name();
        let mut scopes = self.lock();
        let scope = scopes.get_or_insert_default(bot_id);
        if let Some(index) = scope
            .agents
            .iter()
            .position(|entry| entry.normalized_name() == handle)
        {
            if scope.agents[index].id != stored.id {
                return Err(format!(
                    "an agent named {} is already in this roster",
                    stored.name
                ));
            }
            let mut updated = stored;
            updated.created_ms = scope.agents[index].created_ms;
            scope.agents[index] = updated.clone();
            return Ok(updated);
        }
        if scope.agents.iter().any(|entry| entry.id == stored.id) {
            return Err("this agent id is already in this roster".to_string());
        }
        if scope.agents.len() >= roster::MAX_AGENTS {
            return Err(format!(
                "a roster holds at most {} named agents",
                roster::MAX_AGENTS
            ));
        }
        scope.agents.push(stored.clone());
        Ok(stored)
    }

    /// One agent by id.
    pub fn get(&self, bot_id: Uuid, agent_id: &str) -> Option<NamedAgent> {
        let mut scopes = self.lock();
        let scope = scopes.get_mut(&bot_id)?;
        scope
            .agents
            .iter()
            .find(|agent| agent.id == agent_id)
            .cloned()
    }

    /// One agent by `@name` handle.
    pub fn find_by_name(&self, bot_id: Uuid, name: &str) -> Option<NamedAgent> {
        let handle = roster::normalize_name(name);
        let mut scopes = self.lock();
        let scope = scopes.get_mut(&bot_id)?;
        scope
            .agents
            .iter()
            .find(|agent| agent.normalized_name() == handle)
            .cloned()
    }

    /// Every agent of a bot, ordered by handle.
    pub fn list(&self, bot_id: Uuid) -> Vec<NamedAgent> {
        let mut scopes = self.lock();
        let Some(scope) = scopes.get_mut(&bot_id) else {
            return Vec::new();
        };
        scope
            .agents
            .sort_by(|left, right| left.normalized_name().cmp(&right.normalized_name()));
        scope.agents.clone()
    }

    /// Agents of a bot in the order the caller passed them (room membership).
    pub fn by_ids(&self, bot_id: Uuid, agent_ids: &[&str]) -> Vec<NamedAgent> {
        let agents = self.list(bot_id);
        agent_ids
            .iter()
            .filter_map(|id| agents.iter().find(|agent| agent.id == *id).cloned())
            .collect()
    }

    /// Removes one agent. The caller persists the delete frame and purges the
    /// agent from every open room; only the hot copy is dropped here.
    pub fn remove(&self, bot_id: Uuid, agent_id: &str) -> Option<NamedAgent> {
        let mut scopes = self.lock();
        let scope = scopes.get_mut(&bot_id)?;
        let index = scope.agents.iter().position(|agent| agent.id == agent_id)?;
        Some(scope.agents.remove(index))
    }

    /// How many agents a bot keeps in this process.
    pub fn len(&self, bot_id: Uuid) -> usize {
        let mut scopes = self.lock();
        scopes.get(&bot_id).map_or(0, |scope| scope.agents.len())
    }

    /// Replaces the hot copy of one roster, e.g. after a restart.
    pub fn hydrate(&self, bot_id: Uuid, agents: Vec<NamedAgent>) {
        let mut scopes = self.lock();
        let scope = scopes.get_or_insert_default(bot_id);
        scope.agents = agents;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(name: &str, title: &str) -> NamedAgent {
        NamedAgent::new(name, title)
    }

    #[test]
    fn handles_are_normalized_and_unique_per_bot() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let first = registry
            .upsert(bot, &agent("Ana", "Writer"))
            .expect("stored");
        assert_eq!(first.name, "Ana");
        assert!(!first.id.is_empty());
        assert!(registry.upsert(bot, &agent("ana", "Editor")).is_err());
        assert!(registry.upsert(other, &agent("ana", "Editor")).is_ok());
        assert_eq!(registry.len(bot), 1);
        assert_eq!(registry.len(other), 1);
    }

    #[test]
    fn an_update_keeps_the_id_and_the_creation_time() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let created = registry
            .upsert(bot, &agent("ana", "Writer"))
            .expect("stored");
        let updated = registry
            .upsert(bot, &created.clone().with_memory("prefers short answers"))
            .expect("updated");
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.created_ms, created.created_ms);
        assert_eq!(updated.memory, "prefers short answers");
        assert_eq!(registry.len(bot), 1);
        // The id is read twice below, so it is held out of `created` rather
        // than moved out of it by the first assert.
        let id = created.id.clone();
        assert_eq!(
            registry.find_by_name(bot, "ANA").map(|entry| entry.id),
            Some(id.clone())
        );
        let found = registry.get(bot, &id).map(|entry| entry.title);
        assert_eq!(found, Some("Writer".to_string()));
    }

    #[test]
    fn removal_returns_the_agent_once() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let stored = registry
            .upsert(bot, &agent("ana", "Writer"))
            .expect("stored");
        assert!(registry.remove(bot, &stored.id).is_some());
        assert!(registry.remove(bot, &stored.id).is_none());
        assert!(registry.get(bot, &stored.id).is_none());
        assert!(registry.list(bot).is_empty());
        assert_eq!(registry.len(bot), 0);
    }

    #[test]
    fn by_ids_follows_the_requested_order() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let ana = registry
            .upsert(bot, &agent("ana", "Writer"))
            .expect("stored");
        let bruno = registry
            .upsert(bot, &agent("bruno", "Reviewer"))
            .expect("stored");
        let ids: Vec<&str> = vec![bruno.id.as_str(), ana.id.as_str()];
        let picked = registry.by_ids(bot, &ids);
        assert_eq!(
            picked
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec!["bruno", "ana"]
        );
    }

    #[test]
    fn hydration_replaces_the_hot_copy() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let stored = registry
            .upsert(bot, &agent("ana", "Writer"))
            .expect("stored");
        registry.hydrate(bot, vec![stored.clone()]);
        assert_eq!(registry.list(bot), vec![stored]);
        registry.hydrate(bot, Vec::new());
        assert!(registry.list(bot).is_empty());
    }

    #[test]
    fn a_roster_is_bounded() {
        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        for index in 0..roster::MAX_AGENTS {
            let agent = agent(&format!("agent{index}"), "Writer");
            assert!(registry.upsert(bot, &agent).is_ok());
        }
        assert!(registry.upsert(bot, &agent("overflow", "Writer")).is_err());
    }
}
