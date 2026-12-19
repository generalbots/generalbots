use serde_json::Value;
use std::collections::{BTreeSet, HashMap, VecDeque};

pub const CELL_CACHE_MAX_ENTRIES: usize = 2048;
pub const CELL_CACHE_MAX_BYTES: usize = 1024 * 1024;

pub fn json_bytes(value: &Value) -> usize {
    match serde_json::to_string(value) {
        Ok(text) if !text.is_empty() => text.len() * 2,
        _ => 0,
    }
}

pub fn cell_byte_size(value: &Value) -> usize {
    if value.is_null() {
        return 16;
    }
    match value {
        Value::Object(map) => {
            let mut size = 32usize;
            for (key, part) in map {
                match part {
                    Value::String(text) => size += 4 + (key.len() + text.len()) * 2,
                    Value::Number(_) | Value::Bool(_) => size += 16,
                    Value::Object(_) | Value::Array(_) => {
                        size += 4 + key.len() * 2 + json_bytes(part);
                    }
                    Value::Null => {}
                }
            }
            size
        }
        Value::String(text) => 32 + text.len() * 2,
        Value::Number(_) | Value::Bool(_) => 32 + value.to_string().len() * 2,
        Value::Array(_) => 32 + json_bytes(value),
        Value::Null => 16,
    }
}

#[derive(Clone, Debug)]
pub struct CellCache {
    pub max_entries: usize,
    pub max_bytes: usize,
    pub bytes: usize,
    pub evictions: usize,
    order: VecDeque<(String, u64)>,
    generations: HashMap<String, u64>,
    counter: u64,
    entries: HashMap<String, Value>,
    weights: HashMap<String, usize>,
    pins: HashMap<String, usize>,
}

impl CellCache {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        let entries = if max_entries > 0 {
            max_entries
        } else {
            CELL_CACHE_MAX_ENTRIES
        };
        let bytes = if max_bytes > 0 {
            max_bytes
        } else {
            CELL_CACHE_MAX_BYTES
        };
        Self {
            max_entries: entries,
            max_bytes: bytes,
            bytes: 0,
            evictions: 0,
            order: VecDeque::new(),
            generations: HashMap::new(),
            counter: 0,
            entries: HashMap::new(),
            weights: HashMap::new(),
            pins: HashMap::new(),
        }
    }

    pub fn new_default() -> Self {
        Self::new(CELL_CACHE_MAX_ENTRIES, CELL_CACHE_MAX_BYTES)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn size(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        self.pins.contains_key(key)
    }

    pub fn dirty_size(&self) -> usize {
        self.pins.len()
    }

    fn push_order(&mut self, key: &str) {
        self.counter += 1;
        let generation = self.counter;
        self.generations.insert(key.to_string(), generation);
        self.order.push_back((key.to_string(), generation));
    }

    fn touch(&mut self, key: &str) {
        self.push_order(key);
    }

    fn store(&mut self, key: &str, value: Value) {
        if self.entries.contains_key(key) {
            let old_weight = self.weights.get(key).copied().unwrap_or(0);
            self.bytes = self.bytes.saturating_sub(old_weight);
            self.entries.remove(key);
        }
        let weight = cell_byte_size(&value);
        self.entries.insert(key.to_string(), value);
        self.weights.insert(key.to_string(), weight);
        self.bytes += weight;
        self.push_order(key);
    }

    fn remove(&mut self, key: &str) -> bool {
        if !self.entries.contains_key(key) {
            return false;
        }
        let weight = self.weights.get(key).copied().unwrap_or(0);
        self.bytes = self.bytes.saturating_sub(weight);
        self.weights.remove(key);
        self.pins.remove(key);
        self.generations.remove(key);
        self.entries.remove(key);
        self.evictions += 1;
        true
    }

    fn evict(&mut self, protected: Option<&BTreeSet<String>>) {
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            let mut skipped: Vec<(String, u64)> = Vec::new();
            let mut victim: Option<String> = None;
            while let Some((key, generation)) = self.order.pop_front() {
                if self.generations.get(&key).copied() != Some(generation) {
                    continue;
                }
                if !self.entries.contains_key(&key) {
                    continue;
                }
                if self.pins.contains_key(&key)
                    || protected.map_or(false, |set| set.contains(&key))
                {
                    skipped.push((key, generation));
                    continue;
                }
                victim = Some(key);
                break;
            }
            for entry in skipped.into_iter().rev() {
                self.order.push_front(entry);
            }
            match victim {
                Some(key) => {
                    self.remove(&key);
                }
                None => break,
            }
        }
    }

    pub fn get(&mut self, key: &str) -> Option<&Value> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.touch(key);
        self.entries.get(key)
    }

    pub fn peek(&self, key: &str) -> Option<&Value> {
        self.entries.get(key)
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.store(key, value);
        *self.pins.entry(key.to_string()).or_insert(0) += 1;
        self.evict(None);
    }

    pub fn apply_server(&mut self, key: &str, value: Value) {
        self.store(key, value);
        self.pins.remove(key);
        self.evict(None);
    }

    pub fn apply_server_batch(
        &mut self,
        entries: &std::collections::BTreeMap<String, Value>,
        keep_local: bool,
    ) {
        let live: BTreeSet<String> = entries.keys().cloned().collect();
        for (key, value) in entries {
            if keep_local && self.pins.contains_key(key) {
                continue;
            }
            self.store(key, value.clone());
            self.pins.remove(key);
        }
        self.evict(Some(&live));
    }

    pub fn pin(&mut self, key: &str) {
        *self.pins.entry(key.to_string()).or_insert(0) += 1;
    }

    pub fn unpin(&mut self, key: &str) {
        match self.pins.get(key).copied() {
            Some(count) if count <= 1 => {
                self.pins.remove(key);
            }
            Some(count) => {
                self.pins.insert(key.to_string(), count - 1);
            }
            None => {}
        }
    }

    pub fn delete(&mut self, key: &str) -> bool {
        self.remove(key)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
        self.evictions = 0;
        self.weights.clear();
        self.pins.clear();
        self.generations.clear();
        self.order.clear();
    }
}
