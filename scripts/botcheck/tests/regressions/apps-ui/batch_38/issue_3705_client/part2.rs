use super::*;

#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: usize,
    pub space: usize,
    pub row: i64,
    pub col: i64,
    pub status: String,
}

#[derive(Clone, Debug, Default)]
pub struct EngineKnown {
    pub id: String,
    pub actor: String,
    pub clock: i64,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct EngineRecord {
    pub changes: Vec<(String, Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default)]
pub struct EngineStacks {
    pub undo: Vec<EngineRecord>,
    pub redo: Vec<EngineRecord>,
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub key: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReplayItem {
    pub key: String,
    pub value: Option<String>,
    pub clock: i64,
}

#[derive(Clone, Debug)]
pub struct Engine {
    pub actor_id: String,
    pub clock: i64,
    pub known: BTreeMap<String, EngineKnown>,
    pub stacks: BTreeMap<String, EngineStacks>,
    pub anchors: BTreeMap<usize, Anchor>,
    pub next_anchor: usize,
    pub online: bool,
    pub queue: Vec<QueueItem>,
    pub superseded: usize,
    pub max_depth: usize,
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
            max_depth: 100,
        }
    }

    pub fn tick(&mut self) -> i64 {
        self.clock += 1;
        self.clock
    }

    pub fn observe_clock(&mut self, value: i64) {
        if value > self.clock {
            self.clock = value;
        }
    }

    pub fn stacks_for(&mut self, actor: &str) -> &mut EngineStacks {
        let id = if actor.is_empty() {
            self.actor_id.clone()
        } else {
            actor.to_string()
        };
        self.stacks.entry(id).or_default()
    }

    pub fn observe_remote(
        &mut self,
        key: &str,
        actor: &str,
        clock: i64,
        value: Option<String>,
    ) -> Option<EngineKnown> {
        if key.is_empty() {
            return None;
        }
        let incoming = EngineKnown {
            id: format!("{actor}:{clock}"),
            actor: actor.to_string(),
            clock,
            value,
        };
        self.observe_clock(clock);
        let current = self.known.get(key).cloned();
        let replaces = match &current {
            None => true,
            Some(current) => {
                let left = (incoming.clock, incoming.actor.as_str(), incoming.id.as_str());
                let right = (current.clock, current.actor.as_str(), current.id.as_str());
                left > right
            }
        };
        if replaces {
            self.known.insert(key.to_string(), incoming.clone());
            Some(incoming)
        } else {
            current
        }
    }

    pub fn note_local(
        &mut self,
        key: &str,
        before: Option<String>,
        after: Option<String>,
    ) {
        self.note_bulk(vec![(key.to_string(), before, after)]);
    }

    pub fn note_bulk(&mut self, changes: Vec<(String, Option<String>, Option<String>)>) {
        if changes.is_empty() {
            return;
        }
        let actor = self.actor_id.clone();
        let mut record = EngineRecord::default();
        for (key, before, after) in changes {
            if key.is_empty() {
                continue;
            }
            record.changes.push((key.clone(), before, after.clone()));
            let clock = self.tick();
            self.known.insert(
                key.clone(),
                EngineKnown {
                    id: format!("{actor}:{clock}"),
                    actor: actor.clone(),
                    clock,
                    value: after.clone(),
                },
            );
            if !self.online {
                self.enqueue(&key, after);
            }
        }
        if record.changes.is_empty() {
            return;
        }
        let max_depth = self.max_depth;
        let stacks = self.stacks.entry(actor).or_default();
        stacks.undo.push(record);
        while stacks.undo.len() > max_depth {
            stacks.undo.remove(0);
        }
        stacks.redo.clear();
    }

    pub fn enqueue(&mut self, key: &str, value: Option<String>) {
        if key.is_empty() {
            return;
        }
        for item in &mut self.queue {
            if item.key == key {
                item.value = value;
                self.superseded += 1;
                return;
            }
        }
        self.queue.push(QueueItem {
            key: key.to_string(),
            value,
        });
    }

    pub fn queue_size(&self) -> usize {
        self.queue.len()
    }

    pub fn set_online(&mut self, flag: bool) {
        self.online = flag;
    }

    pub fn reconcile(&self) -> (Vec<ReplayItem>, usize) {
        let mut state = self.known.clone();
        let mut max_clock = self.clock;
        for item in state.values() {
            if item.clock > max_clock {
                max_clock = item.clock;
            }
        }
        let mut replay = Vec::new();
        for item in &self.queue {
            let winner = state.get(&item.key);
            let clock = max_clock.max(winner.map(|known| known.clock).unwrap_or(0)) + 1;
            replay.push(ReplayItem {
                key: item.key.clone(),
                value: item.value.clone(),
                clock,
            });
            state.insert(
                item.key.clone(),
                EngineKnown {
                    id: format!("{}:{clock}", self.actor_id),
                    actor: self.actor_id.clone(),
                    clock,
                    value: item.value.clone(),
                },
            );
            max_clock = clock;
        }
        (replay, self.superseded)
    }

    pub fn undo_depth(&mut self, actor: &str) -> usize {
        self.stacks_for(actor).undo.len()
    }

    pub fn history_pop(&mut self, actor: &str, ack: bool) {
        let stacks = self.stacks_for(actor);
        let record = stacks.undo.pop();
        if let Some(record) = record {
            if ack {
                stacks.redo.push(record);
            }
        }
    }

    pub fn create_anchor(&mut self, space: usize, row: i64, col: i64) -> usize {
        let id = self.next_anchor;
        self.next_anchor += 1;
        self.anchors.insert(
            id,
            Anchor {
                id,
                space,
                row,
                col,
                status: "live".to_string(),
            },
        );
        id
    }

    pub fn resolve_anchor(&self, id: usize) -> Option<(usize, i64, i64)> {
        self.anchors.get(&id).and_then(|anchor| {
            if anchor.status == "live" {
                Some((anchor.space, anchor.row, anchor.col))
            } else {
                None
            }
        })
    }

    pub fn insert_rows(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.row >= at {
                anchor.row += count;
            }
        }
    }

    pub fn delete_rows(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        let end = at + count;
        for anchor in self.anchors.values_mut() {
            if anchor.space != space || anchor.status != "live" {
                continue;
            }
            if anchor.row >= at && anchor.row < end {
                anchor.status = "orphaned".to_string();
            } else if anchor.row >= end {
                anchor.row -= count;
            }
        }
    }

    pub fn insert_columns(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.col >= at {
                anchor.col += count;
            }
        }
    }

    pub fn delete_columns(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        let end = at + count;
        for anchor in self.anchors.values_mut() {
            if anchor.space != space || anchor.status != "live" {
                continue;
            }
            if anchor.col >= at && anchor.col < end {
                anchor.status = "orphaned".to_string();
            } else if anchor.col >= end {
                anchor.col -= count;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SheetVersion {
    pub cursors: BTreeMap<String, i64>,
    pub applied: BTreeMap<String, BTreeMap<String, i64>>,
    pub stale_docs: BTreeSet<String>,
}

fn doc_key(doc_id: &str) -> String {
    if doc_id.is_empty() {
        "current".to_string()
    } else {
        doc_id.to_string()
    }
}

impl SheetVersion {
    pub fn cursor(&self, doc_id: &str) -> i64 {
        self.cursors.get(&doc_key(doc_id)).copied().unwrap_or(0)
    }

    pub fn observe(&mut self, doc_id: &str, seq: i64) {
        let key = doc_key(doc_id);
        let at = self.cursors.get(&key).copied().unwrap_or(0);
        if seq > at {
            self.cursors.insert(key, seq);
        }
    }

    pub fn reset(&mut self, doc_id: &str, seq: i64) {
        let key = doc_key(doc_id);
        self.cursors.insert(key.clone(), seq);
        self.applied.remove(&key);
        self.stale_docs.remove(&key);
    }

    pub fn has_cursor(&self, doc_id: &str) -> bool {
        self.cursors.contains_key(&doc_key(doc_id))
    }

    pub fn mark_stale(&mut self, doc_id: &str) {
        self.stale_docs.insert(doc_key(doc_id));
    }

    pub fn is_stale(&self, doc_id: &str) -> bool {
        self.stale_docs.contains(&doc_key(doc_id))
    }

    pub fn clear_stale(&mut self, doc_id: &str) {
        self.stale_docs.remove(&doc_key(doc_id));
    }

    pub fn seen_seq(&self, doc_id: &str, key: &str) -> i64 {
        self.applied
            .get(&doc_key(doc_id))
            .and_then(|map| map.get(key))
            .copied()
            .unwrap_or(0)
    }

    pub fn mark_applied(&mut self, doc_id: &str, key: &str, seq: i64) {
        let doc = doc_key(doc_id);
        let map = self.applied.entry(doc).or_default();
        let current = map.get(key).copied().unwrap_or(0);
        if seq > current {
            map.insert(key.to_string(), seq);
        }
    }
}

