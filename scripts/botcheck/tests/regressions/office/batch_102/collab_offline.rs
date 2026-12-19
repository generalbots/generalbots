//! Offline queue/reconcile/flush half of the collab-undo model.

use super::undo_engine::{Engine, FlushResult, HarnessEnv, Op, QueueItem, ReconcilePlan, ReplayItem, RemoteOpInput};

impl Engine {
    pub fn set_online(&mut self, flag: bool) {
        self.online = flag;
    }

    pub fn enqueue(&mut self, key: &str, value: &str) {
        if key.is_empty() {
            return;
        }
        for index in 0..self.queue.len() {
            if self.queue[index].key == key {
                self.queue[index].value = value.to_string();
                self.superseded += 1;
                return;
            }
        }
        self.queue.push(QueueItem {
            key: key.to_string(),
            value: value.to_string(),
        });
    }

    pub fn queue_size(&self) -> usize {
        self.queue.len()
    }

    pub fn reconcile(&mut self, remote: &[RemoteOpInput]) -> ReconcilePlan {
        let mut state = self.known.clone();
        for op in remote {
            if op.key.is_empty() {
                continue;
            }
            if let Some(winner) = self.observe_remote(&op.key, op) {
                state.insert(op.key.clone(), winner);
            }
        }
        let mut max_clock = self.clock;
        for op in state.values() {
            if op.clock > max_clock {
                max_clock = op.clock;
            }
        }
        let mut replay = Vec::new();
        for item in &self.queue {
            let base = match state.get(&item.key) {
                Some(winner) => winner.clock,
                None => 0,
            };
            let clock = max_clock.max(base) + 1;
            replay.push(ReplayItem {
                key: item.key.clone(),
                value: item.value.clone(),
                clock,
            });
        }
        ReconcilePlan {
            replay,
            dropped: self.superseded,
        }
    }

    pub fn flush(&mut self, env: &mut HarnessEnv) -> FlushResult {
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
        for item in &pending {
            env.apply(&item.key, &item.value);
        }
        let mut failed = 0usize;
        for item in &pending {
            let winner = self.known.get(&item.key).cloned();
            if let Some(op) = winner {
                if op.actor != self.actor_id {
                    self.observe_clock(item.clock);
                    let clock = self.tick();
                    let op = Op {
                        id: format!("{}:{}", self.actor_id, clock),
                        actor: self.actor_id.clone(),
                        clock: self.clock,
                        value: item.value.clone(),
                    };
                    self.known.insert(item.key.clone(), op);
                }
            }
            if !env.persist(&item.key, &item.value) {
                failed += 1;
                self.online = false;
                self.enqueue(&item.key, &item.value);
            }
        }
        FlushResult {
            synced: pending.len() - failed,
            failed,
            dropped,
        }
    }
}
