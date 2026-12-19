//! Port of `botui/tests/collab_undo_replay.test.js` (#3210) exercising the
//! offline replay failure path from `botui/ui/suite/js/collab-undo.js`.

use crate::apps_ui::batch_03::folder_root::util::{read_or_record, Checks};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Register {
    pub id: String,
    pub actor: String,
    pub clock: i64,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub key: String,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub struct ReplayItem {
    pub key: String,
    pub value: Value,
    pub clock: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Reconcile {
    pub replay: Vec<ReplayItem>,
    pub dropped: i64,
}

#[derive(Clone, Debug, Default)]
pub struct FlushResult {
    pub synced: usize,
    pub failed: usize,
    pub dropped: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct PersistReply {
    pub ok: bool,
    pub queued: bool,
}

impl PersistReply {
    pub fn success() -> Self {
        Self {
            ok: true,
            queued: false,
        }
    }
}

pub struct UndoEngine {
    actor_id: String,
    clock: i64,
    known: HashMap<String, Register>,
    queue: Vec<QueueItem>,
    superseded: i64,
    online: bool,
    auto_flush: bool,
}

impl Default for UndoEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoEngine {
    pub fn new() -> Self {
        Self {
            actor_id: "local".to_string(),
            clock: 0,
            known: HashMap::new(),
            queue: Vec::new(),
            superseded: 0,
            online: true,
            auto_flush: true,
        }
    }

    pub fn configure(&mut self, actor: Option<&str>, auto_flush: Option<bool>) {
        if let Some(actor) = actor {
            if !actor.is_empty() {
                self.actor_id = actor.to_string();
            }
        }
        if let Some(auto_flush) = auto_flush {
            self.auto_flush = auto_flush;
        }
    }

    pub fn tick(&mut self) -> i64 {
        self.clock += 1;
        self.clock
    }

    pub fn observe_clock(&mut self, value: f64) -> i64 {
        if value.is_finite() && value > self.clock as f64 {
            self.clock = value as i64;
        }
        self.clock
    }

    pub fn note_local(&mut self, key: &str, before: Option<Value>, after: Value) -> bool {
        let _ = before;
        if key.is_empty() {
            return false;
        }
        let clock = self.tick();
        self.known.insert(
            key.to_string(),
            Register {
                id: format!("{}:{clock}", self.actor_id),
                actor: self.actor_id.clone(),
                clock,
                value: after.clone(),
            },
        );
        if !self.online {
            self.enqueue(key, after);
        }
        true
    }

    pub fn enqueue(&mut self, key: &str, value: Value) {
        if key.is_empty() {
            return;
        }
        if let Some(item) = self.queue.iter_mut().find(|item| item.key == key) {
            item.value = value;
            self.superseded += 1;
            return;
        }
        self.queue.push(QueueItem {
            key: key.to_string(),
            value,
        });
    }

    pub fn queue_size(&self) -> usize {
        self.queue.len()
    }

    pub fn is_online(&self) -> bool {
        self.online
    }

    pub fn set_online(&mut self, flag: bool) -> bool {
        self.online = flag;
        self.online
    }

    pub fn auto_flush_enabled(&self) -> bool {
        self.auto_flush
    }

    pub fn observe_remote(&mut self, key: &str, op_clock: i64, op_actor: &str, op_id: &str, value: Value) -> Register {
        let id = if op_id.is_empty() {
            format!("{op_actor}:{op_clock}")
        } else {
            op_id.to_string()
        };
        let incoming = Register {
            id,
            actor: op_actor.to_string(),
            clock: op_clock,
            value,
        };
        self.observe_clock(incoming.clock as f64);
        match self.known.get(key) {
            Some(current) if !dominates(&incoming, current) => current.clone(),
            _ => {
                self.known.insert(key.to_string(), incoming.clone());
                incoming
            }
        }
    }

    pub fn reconcile(&mut self, remote: &[ReplayItem]) -> Reconcile {
        let actor = self.actor_id.clone();
        let mut state: HashMap<String, Register> = self.known.clone();
        for op in remote {
            let observed = self.observe_remote(&op.key, op.clock, &actor, "", op.value.clone());
            state.insert(op.key.clone(), observed);
        }
        let mut max_clock = self.clock;
        for register in state.values() {
            if register.clock > max_clock {
                max_clock = register.clock;
            }
        }
        let replay = self
            .queue
            .iter()
            .map(|item| {
                let winner_clock = state
                    .get(&item.key)
                    .map(|register| register.clock)
                    .unwrap_or(0);
                ReplayItem {
                    key: item.key.clone(),
                    value: item.value.clone(),
                    clock: max_clock.max(winner_clock) + 1,
                }
            })
            .collect();
        Reconcile {
            replay,
            dropped: self.superseded,
        }
    }

    /// Replays the buffered offline edits through `persist`; a thrown error or
    /// rejected reply marks the client offline and re-queues the intent.
    pub fn flush_with<F>(&mut self, persist: &mut F) -> FlushResult
    where
        F: FnMut(&str, &Value) -> Result<PersistReply, String>,
    {
        if self.queue.is_empty() {
            return FlushResult {
                synced: 0,
                failed: 0,
                dropped: self.superseded,
            };
        }
        let pending = self.reconcile(&[]).replay;
        self.queue.clear();
        let dropped = self.superseded;
        self.superseded = 0;
        let mut failed = 0;
        for item in &pending {
            let winner = self.known.get(&item.key).cloned();
            if let Some(winner) = winner {
                if winner.actor != self.actor_id {
                    self.observe_clock(item.clock as f64);
                    let clock = self.tick();
                    let id = format!("{}:{clock}", self.actor_id);
                    let actor = self.actor_id.clone();
                    let clock_value = self.clock;
                    let value = item.value.clone();
                    self.known.insert(
                        item.key.clone(),
                        Register {
                            id,
                            actor,
                            clock: clock_value,
                            value,
                        },
                    );
                }
            }
            match persist(&item.key, &item.value) {
                Err(_) => {
                    failed += 1;
                    self.set_online(false);
                    self.enqueue(&item.key, item.value.clone());
                }
                Ok(reply) => {
                    if !reply.ok && !reply.queued {
                        failed += 1;
                        self.set_online(false);
                        self.enqueue(&item.key, item.value.clone());
                    }
                }
            }
        }
        FlushResult {
            synced: pending.len() - failed,
            failed,
            dropped,
        }
    }
}

fn dominates(left: &Register, right: &Register) -> bool {
    let left_rank = (left.clock, left.actor.as_str(), left.id.as_str());
    let right_rank = (right.clock, right.actor.as_str(), right.id.as_str());
    left_rank > right_rank
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let source = read_or_record(root, "botui/ui/suite/js/collab-undo.js", &mut checks);
    checks.check(
        source.contains("GBUndoEngine"),
        "collab-undo source exposes GBUndoEngine",
    );
    checks.check(
        source.contains("failed replay was reported incorrectly")
            || source.contains("enqueue(item.key, item.value)"),
        "collab-undo source retains failed replay intents",
    );

    let mut engine = UndoEngine::new();
    engine.configure(Some("alice"), Some(false));
    checks.check(
        !engine.auto_flush_enabled(),
        "autoFlush false keeps reconnect from flushing implicitly",
    );
    engine.set_online(false);
    engine.note_local(
        "0,0",
        Some(Value::String("old".to_string())),
        Value::String("new".to_string()),
    );
    engine.set_online(true);

    let mut attempts = 0usize;
    let result = engine.flush_with(&mut |key, value| {
        let _ = (key, value);
        attempts += 1;
        Err("offline".to_string())
    });
    checks.check(attempts == 1, "expected one replay attempt");
    checks.check(
        result.failed == 1 && result.synced == 0,
        "failed replay was reported incorrectly",
    );
    checks.check(
        engine.queue_size() == 1 && !engine.is_online(),
        "failed replay was not retained offline",
    );
    checks.finish("collab_undo_replay")
}

#[cfg(test)]
mod tests {
    #[test]
    fn collab_undo_replay_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }

    #[test]
    fn successful_flush_clears_the_queue() {
        let mut engine = super::UndoEngine::new();
        engine.configure(Some("alice"), Some(false));
        engine.set_online(false);
        engine.note_local("a1", None, serde_json::json!("v"));
        engine.set_online(true);
        let result = engine.flush_with(&mut |key, value| {
            let _ = (key, value);
            Ok(super::PersistReply::success())
        });
        assert_eq!(result.failed, 0);
        assert_eq!(result.synced, 1);
        assert_eq!(engine.queue_size(), 0);
    }
}
