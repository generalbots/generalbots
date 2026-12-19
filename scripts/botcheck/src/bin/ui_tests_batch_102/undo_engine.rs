//! Rust model of botui/ui/suite/js/collab-undo.js + collab-anchors.js.

use std::collections::BTreeMap;

const MAX_DEPTH: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Op {
    pub id: String,
    pub actor: String,
    pub clock: u64,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub before: String,
    pub after: String,
}

impl Change {
    pub fn new(key: &str, before: &str, after: &str) -> Self {
        Self {
            key: key.to_string(),
            before: before.to_string(),
            after: after.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub author: String,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stacks {
    pub undo: Vec<Record>,
    pub redo: Vec<Record>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub id: u64,
    pub space: i64,
    pub row: i64,
    pub col: i64,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorPoint {
    pub space: i64,
    pub row: i64,
    pub col: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueItem {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOpInput {
    pub key: String,
    pub actor: String,
    pub clock: u64,
    pub value: String,
}

impl RemoteOpInput {
    pub fn new(key: &str, actor: &str, clock: u64, value: &str) -> Self {
        Self {
            key: key.to_string(),
            actor: actor.to_string(),
            clock,
            value: value.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HarnessEnv {
    pub cells: BTreeMap<String, String>,
    pub writes: Vec<(String, String)>,
    pub throw_persist: bool,
    pub attempts: usize,
}

impl HarnessEnv {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_persist_throw() -> Self {
        Self {
            throw_persist: true,
            ..Self::default()
        }
    }

    pub fn read(&self, key: &str) -> String {
        match self.cells.get(key) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    pub fn apply(&mut self, key: &str, value: &str) {
        self.cells.insert(key.to_string(), value.to_string());
    }

    pub(super) fn persist(&mut self, key: &str, value: &str) -> bool {
        self.attempts += 1;
        if self.throw_persist {
            return false;
        }
        self.writes.push((key.to_string(), value.to_string()));
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResult {
    pub ok: bool,
    pub reason: String,
    pub applied: Vec<(String, String)>,
    pub skipped: Vec<String>,
    pub retained: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayItem {
    pub key: String,
    pub value: String,
    pub clock: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconcilePlan {
    pub replay: Vec<ReplayItem>,
    pub dropped: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlushResult {
    pub synced: usize,
    pub failed: usize,
    pub dropped: usize,
}

#[derive(Clone, Debug)]
pub struct Engine {
    pub actor_id: String,
    pub clock: u64,
    pub known: BTreeMap<String, Op>,
    pub stacks: BTreeMap<String, Stacks>,
    pub anchors: BTreeMap<u64, Anchor>,
    pub next_anchor: u64,
    pub online: bool,
    pub queue: Vec<QueueItem>,
    pub superseded: usize,
    pub storage: BTreeMap<String, String>,
}

impl Engine {
    pub fn new(actor: &str) -> Self {
        Self {
            actor_id: actor.to_string(),
            clock: 0,
            known: BTreeMap::new(),
            stacks: BTreeMap::new(),
            anchors: BTreeMap::new(),
            next_anchor: 1,
            online: true,
            queue: Vec::new(),
            superseded: 0,
            storage: BTreeMap::new(),
        }
    }

    pub fn reset(&mut self) {
        self.clock = 0;
        self.known.clear();
        self.stacks.clear();
        self.anchors.clear();
        self.next_anchor = 1;
        self.online = true;
        self.queue.clear();
        self.superseded = 0;
    }

    pub(super) fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub(super) fn observe_clock(&mut self, value: u64) -> u64 {
        if value > self.clock {
            self.clock = value;
        }
        self.clock
    }

    fn stacks_for(&mut self, actor: &str) -> &mut Stacks {
        self.stacks.entry(actor.to_string()).or_default()
    }

    pub fn register(&self, key: &str) -> Option<&Op> {
        self.known.get(key)
    }

    pub fn owns(&self, key: &str) -> bool {
        match self.known.get(key) {
            Some(op) => op.actor == self.actor_id,
            None => false,
        }
    }

    fn dominates(a: &Op, b: &Op) -> bool {
        let left = (a.clock, a.actor.as_str(), a.id.as_str());
        let right = (b.clock, b.actor.as_str(), b.id.as_str());
        left > right
    }

    pub fn observe_remote(&mut self, key: &str, op: &RemoteOpInput) -> Option<Op> {
        if key.is_empty() {
            return None;
        }
        let incoming = Op {
            id: format!("{}:{}", op.actor, op.clock),
            actor: op.actor.clone(),
            clock: op.clock,
            value: op.value.clone(),
        };
        self.observe_clock(incoming.clock);
        let current = self.known.get(key).cloned();
        match current {
            Some(existing) if !Self::dominates(&incoming, &existing) => Some(existing),
            _ => {
                self.known.insert(key.to_string(), incoming.clone());
                Some(incoming)
            }
        }
    }

    pub fn note_local(&mut self, key: &str, before: &str, after: &str) -> Option<Record> {
        self.note_bulk(&[Change::new(key, before, after)])
    }

    pub fn note_bulk(&mut self, changes: &[Change]) -> Option<Record> {
        if changes.is_empty() {
            return None;
        }
        let mut record = Record {
            author: self.actor_id.clone(),
            changes: Vec::new(),
        };
        for change in changes {
            if change.key.is_empty() {
                continue;
            }
            record.changes.push(change.clone());
            let clock = self.tick();
            let op = Op {
                id: format!("{}:{}", self.actor_id, clock),
                actor: self.actor_id.clone(),
                clock,
                value: change.after.clone(),
            };
            self.known.insert(change.key.clone(), op);
            if !self.online {
                self.enqueue(&change.key, &change.after);
            }
        }
        if record.changes.is_empty() {
            return None;
        }
        let actor = self.actor_id.clone();
        let stacks = self.stacks_for(&actor);
        stacks.undo.push(record.clone());
        while stacks.undo.len() > MAX_DEPTH {
            stacks.undo.remove(0);
        }
        stacks.redo.clear();
        Some(record)
    }

    pub fn matches(&self, env: &HarnessEnv, key: &str, expected: &str) -> bool {
        env.read(key) == expected
    }

    pub fn persist(&mut self, env: &mut HarnessEnv, key: &str, value: &str) {
        if !self.online {
            self.enqueue(key, value);
            return;
        }
        if !env.persist(key, value) {
            self.enqueue(key, value);
        }
    }

    pub fn step(&mut self, env: &mut HarnessEnv, redo: bool) -> StepResult {
        let actor = self.actor_id.clone();
        let popped = {
            let stacks = self.stacks_for(&actor);
            if redo {
                stacks.redo.pop()
            } else {
                stacks.undo.pop()
            }
        };
        let record = match popped {
            Some(record) => record,
            None => {
                return StepResult {
                    ok: false,
                    reason: "empty".to_string(),
                    applied: Vec::new(),
                    skipped: Vec::new(),
                    retained: false,
                }
            }
        };
        let mut applied = Vec::new();
        let mut skipped = Vec::new();
        for change in &record.changes {
            let expected = if redo { &change.before } else { &change.after };
            let next = if redo { &change.after } else { &change.before };
            if !self.owns(&change.key) || !self.matches(env, &change.key, expected) {
                skipped.push(change.key.clone());
                continue;
            }
            let clock = self.tick();
            let op = Op {
                id: format!("{}:{}", self.actor_id, clock),
                actor: self.actor_id.clone(),
                clock,
                value: next.to_string(),
            };
            self.known.insert(change.key.clone(), op);
            env.apply(&change.key, next);
            self.persist(env, &change.key, next);
            applied.push((change.key.clone(), next.to_string()));
        }
        if applied.is_empty() {
            let stacks = self.stacks_for(&actor);
            if redo {
                stacks.redo.push(record);
            } else {
                stacks.undo.push(record);
            }
            return StepResult {
                ok: false,
                reason: "overwritten".to_string(),
                applied,
                skipped,
                retained: true,
            };
        }
        let stacks = self.stacks_for(&actor);
        if redo {
            stacks.undo.push(record);
        } else {
            stacks.redo.push(record);
        }
        StepResult {
            ok: true,
            reason: String::new(),
            applied,
            skipped,
            retained: false,
        }
    }

    pub fn undo(&mut self, env: &mut HarnessEnv) -> StepResult {
        self.step(env, false)
    }

    pub fn redo(&mut self, env: &mut HarnessEnv) -> StepResult {
        self.step(env, true)
    }

    pub fn undo_depth(&self, actor: Option<&str>) -> usize {
        let id = match actor {
            Some(name) => name,
            None => self.actor_id.as_str(),
        };
        match self.stacks.get(id) {
            Some(stacks) => stacks.undo.len(),
            None => 0,
        }
    }

}
