//! Owner-scoped roster state and its CRUD service (#3089).
//!
//! [`Roster`] is the folded state of one person's named agents; it only ever
//! holds agents whose `user_id` is its owner, so a read can never reach another
//! person's agent. [`RosterRepo`] is the durable half (the Postgres
//! implementation lives in [`super::repo`]); [`MemoryRosterRepo`] keeps the same
//! contract in process memory for tests and for a host without a database.
//!
//! Every mutation is load → fold → validate → append one frame. The append is
//! the only write, so history is append-only and a replayed frame is a
//! duplicate the store drops.

use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

use super::agent::{now_ms, AgentDraft, AgentPatch, NamedAgent, MAX_AGENTS};
use super::error::RosterError;
use super::frames::{RosterFrame, RosterLog, RosterOp};

/// The named agents of one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roster {
    owner: Uuid,
    agents: Vec<NamedAgent>,
}

impl Roster {
    /// An empty roster for `owner`.
    #[must_use]
    pub fn new(owner: Uuid) -> Self {
        Self {
            owner,
            agents: Vec::new(),
        }
    }

    /// The person this roster belongs to.
    #[must_use]
    pub fn owner(&self) -> Uuid {
        self.owner
    }

    /// Every agent, in delivery order (creation time, then handle).
    #[must_use]
    pub fn list(&self) -> &[NamedAgent] {
        &self.agents
    }

    /// The agents that can answer, in delivery order.
    #[must_use]
    pub fn enabled(&self) -> Vec<NamedAgent> {
        self.agents
            .iter()
            .filter(|agent| agent.enabled)
            .cloned()
            .collect()
    }

    /// One agent by id.
    #[must_use]
    pub fn get(&self, id: Uuid) -> Option<&NamedAgent> {
        self.agents.iter().find(|agent| agent.id == id)
    }

    /// One agent by its normalized `@handle`.
    #[must_use]
    pub fn find(&self, handle: &str) -> Option<&NamedAgent> {
        let wanted = handle.trim().to_lowercase();
        self.agents
            .iter()
            .find(|agent| agent.name.eq_ignore_ascii_case(&wanted))
    }

    /// Applies one durable frame. A frame owned by somebody else is refused
    /// before it can touch this roster.
    pub fn apply(&mut self, op: RosterOp, agent: NamedAgent) -> Result<(), RosterError> {
        if agent.user_id != self.owner {
            return Err(RosterError::OwnerMismatch);
        }
        match op {
            RosterOp::Upsert => {
                if self
                    .agents
                    .iter()
                    .any(|other| other.id != agent.id && other.name == agent.name)
                {
                    return Err(RosterError::DuplicateName {
                        handle: agent.name.clone(),
                    });
                }
                match self.agents.iter_mut().find(|other| other.id == agent.id) {
                    Some(slot) => *slot = agent,
                    None => self.agents.push(agent),
                }
                self.sort();
                Ok(())
            }
            RosterOp::Delete => {
                self.agents.retain(|other| other.id != agent.id);
                Ok(())
            }
        }
    }

    /// Creates an agent and returns it.
    pub fn create(&mut self, draft: AgentDraft) -> Result<NamedAgent, RosterError> {
        if self.agents.len() >= MAX_AGENTS {
            return Err(RosterError::RosterFull { max: MAX_AGENTS });
        }
        let agent = draft.into_agent(self.owner, now_ms())?;
        if self.find(&agent.name).is_some() {
            return Err(RosterError::DuplicateName {
                handle: agent.name.clone(),
            });
        }
        self.agents.push(agent.clone());
        self.sort();
        Ok(agent)
    }

    /// Edits one agent and returns the new value.
    pub fn update(&mut self, id: Uuid, patch: AgentPatch) -> Result<NamedAgent, RosterError> {
        let current = self
            .agents
            .iter()
            .find(|agent| agent.id == id)
            .cloned()
            .ok_or_else(|| RosterError::UnknownAgentId { id: id.to_string() })?;
        let updated = patch.apply(current, now_ms())?;
        if self
            .agents
            .iter()
            .any(|other| other.id != id && other.name == updated.name)
        {
            return Err(RosterError::DuplicateName {
                handle: updated.name.clone(),
            });
        }
        if let Some(slot) = self.agents.iter_mut().find(|agent| agent.id == id) {
            *slot = updated.clone();
        }
        self.sort();
        Ok(updated)
    }

    /// Removes one agent and returns the removed value.
    pub fn delete(&mut self, id: Uuid) -> Result<NamedAgent, RosterError> {
        let index = self
            .agents
            .iter()
            .position(|agent| agent.id == id)
            .ok_or_else(|| RosterError::UnknownAgentId { id: id.to_string() })?;
        Ok(self.agents.remove(index))
    }

    fn sort(&mut self) {
        self.agents.sort_by(|left, right| {
            (left.created_ms, &left.name).cmp(&(right.created_ms, &right.name))
        });
    }
}

/// Durable half of the roster: an append-only log per owner.
pub trait RosterRepo: Send + Sync {
    /// Every frame recorded for `owner`, ordered by sequence.
    fn load(&self, owner: Uuid) -> Result<RosterLog, RosterError>;
    /// Appends one frame for `owner`.
    fn append(&self, owner: Uuid, frame: RosterFrame) -> Result<(), RosterError>;
}

/// In-process implementation of [`RosterRepo`], one log per owner.
#[derive(Default)]
pub struct MemoryRosterRepo {
    logs: Mutex<HashMap<Uuid, RosterLog>>,
}

impl MemoryRosterRepo {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<Uuid, RosterLog>>, RosterError> {
        self.logs.lock().map_err(|error| RosterError::Storage {
            detail: format!("roster log lock poisoned: {error}"),
        })
    }
}

impl RosterRepo for MemoryRosterRepo {
    fn load(&self, owner: Uuid) -> Result<RosterLog, RosterError> {
        let logs = self.lock()?;
        Ok(logs.get(&owner).cloned().unwrap_or_default())
    }

    fn append(&self, owner: Uuid, frame: RosterFrame) -> Result<(), RosterError> {
        let mut logs = self.lock()?;
        logs.entry(owner).or_default().push(frame);
        Ok(())
    }
}

/// CRUD over a [`RosterRepo`]. Every operation resolves the owner from the
/// caller, never from the request body.
pub struct RosterService<R: RosterRepo> {
    repo: R,
}

impl<R: RosterRepo> RosterService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// The folded roster of `owner`.
    pub fn roster(&self, owner: Uuid) -> Result<Roster, RosterError> {
        self.repo.load(owner)?.fold(owner)
    }

    /// Every agent of `owner`, in delivery order.
    pub fn list(&self, owner: Uuid) -> Result<Vec<NamedAgent>, RosterError> {
        Ok(self.roster(owner)?.list().to_vec())
    }

    /// One agent of `owner`; `None` when the id belongs to nobody.
    pub fn get(&self, owner: Uuid, id: Uuid) -> Result<Option<NamedAgent>, RosterError> {
        Ok(self.roster(owner)?.get(id).cloned())
    }

    /// Creates one agent of `owner`.
    pub fn create(&self, owner: Uuid, draft: AgentDraft) -> Result<NamedAgent, RosterError> {
        let log = self.repo.load(owner)?;
        let mut roster = log.fold(owner)?;
        let agent = roster.create(draft)?;
        self.repo
            .append(owner, RosterFrame::upsert(log.next_seq(), &agent))?;
        Ok(agent)
    }

    /// Edits one agent of `owner`.
    pub fn update(
        &self,
        owner: Uuid,
        id: Uuid,
        patch: AgentPatch,
    ) -> Result<NamedAgent, RosterError> {
        let log = self.repo.load(owner)?;
        let mut roster = log.fold(owner)?;
        let agent = roster.update(id, patch)?;
        self.repo
            .append(owner, RosterFrame::upsert(log.next_seq(), &agent))?;
        Ok(agent)
    }

    /// Removes one agent of `owner`.
    pub fn delete(&self, owner: Uuid, id: Uuid) -> Result<NamedAgent, RosterError> {
        let log = self.repo.load(owner)?;
        let mut roster = log.fold(owner)?;
        let agent = roster.delete(id)?;
        self.repo
            .append(owner, RosterFrame::delete(log.next_seq(), &agent))?;
        Ok(agent)
    }
}
