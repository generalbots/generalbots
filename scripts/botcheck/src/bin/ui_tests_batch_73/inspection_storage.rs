use super::inspection_model::{
    draft_state, find_source, record, Draft, Mark, Observation, Removal, SaveResult, Source, State,
    INDEX_KEY, STAMP, STORAGE_PREFIX, VERSION,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct MemoryStorage {
    pub map: BTreeMap<String, String>,
    pub fail_on: Option<String>,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self {
            map: BTreeMap::new(),
            fail_on: None,
        }
    }

    pub fn fail_on(prefix: &str) -> Self {
        Self {
            map: BTreeMap::new(),
            fail_on: Some(prefix.to_string()),
        }
    }

    pub fn get_item(&self, key: &str) -> Option<String> {
        self.map.get(key).cloned()
    }

    pub fn set_item(&mut self, key: &str, value: &str) -> Result<(), String> {
        if let Some(fragment) = &self.fail_on {
            if key.contains(fragment) {
                return Err("quota".to_string());
            }
        }
        self.map.insert(key.to_string(), value.to_string());
        Ok(())
    }
}

pub fn set_source_review(draft: &mut Draft, source_id: &str, review: &str) -> Option<Source> {
    if review != "pending" && review != "reviewed" {
        return None;
    }
    if find_source(draft, source_id).is_none() {
        return None;
    }
    record(draft);
    let mut result = None;
    for source in &mut draft.sources {
        if source.id == source_id {
            source.review = review.to_string();
            result = Some(source.clone());
        }
    }
    draft.updated_at = STAMP.to_string();
    result
}

pub fn pending(draft: &Draft) -> Vec<Observation> {
    draft
        .observations
        .iter()
        .filter(|entry| entry.review != "confirmed")
        .cloned()
        .collect()
}

pub fn confirmed(draft: &Draft) -> Vec<Observation> {
    draft
        .observations
        .iter()
        .filter(|entry| entry.review == "confirmed")
        .cloned()
        .collect()
}

pub fn linked_observations(draft: &Draft, source_id: &str) -> Vec<Observation> {
    draft
        .observations
        .iter()
        .filter(|entry| entry.source_id == source_id)
        .cloned()
        .collect()
}

pub fn remove_source(draft: &mut Draft, source_id: &str) -> Option<Removal> {
    let source = find_source(draft, source_id)?.clone();
    let marks: Vec<Mark> = draft
        .marks
        .iter()
        .filter(|mark| mark.source_id == source.id)
        .cloned()
        .collect();
    let observations = linked_observations(draft, &source.id);
    record(draft);
    let mark_ids: Vec<String> = marks.iter().map(|mark| mark.id.clone()).collect();
    draft.sources.retain(|entry| entry.id != source.id);
    draft.marks.retain(|entry| !mark_ids.contains(&entry.id));
    draft
        .observations
        .retain(|entry| entry.source_id != source.id);
    draft.updated_at = STAMP.to_string();
    Some(Removal {
        warning_observations: observations.len(),
        warning_marks: marks.len(),
        source,
        marks,
        observations,
    })
}

pub fn undo(draft: &mut Draft) -> bool {
    let previous = match draft.history.pop() {
        Some(value) => value,
        None => return false,
    };
    draft.future.push(draft_state(draft));
    draft.sources = previous.sources;
    draft.marks = previous.marks;
    draft.observations = previous.observations;
    draft.sequence = previous.sequence;
    draft.updated_at = STAMP.to_string();
    true
}

pub fn redo(draft: &mut Draft) -> bool {
    let next = match draft.future.pop() {
        Some(value) => value,
        None => return false,
    };
    draft.history.push(draft_state(draft));
    draft.sources = next.sources;
    draft.marks = next.marks;
    draft.observations = next.observations;
    draft.sequence = next.sequence;
    draft.updated_at = STAMP.to_string();
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexItem {
    pub id: String,
    pub reference: String,
    pub updated_at: String,
}

fn persistable(draft: &Draft) -> Value {
    serde_json::json!({
        "version": VERSION,
        "id": draft.id,
        "reference": draft.reference,
        "title": draft.title,
        "created_at": draft.created_at,
        "updated_at": draft.updated_at,
        "sources": draft.sources,
        "marks": draft.marks,
        "observations": draft.observations,
        "sequence": draft.sequence,
        "analysis": draft.analysis
    })
}

fn read_index(storage: &MemoryStorage) -> Vec<IndexItem> {
    let text = match storage.get_item(INDEX_KEY) {
        Some(value) => value,
        None => "[]".to_string(),
    };
    match serde_json::from_str::<Vec<IndexItem>>(&text) {
        Ok(list) => list,
        Err(_) => Vec::new(),
    }
}

fn write_index(storage: &mut MemoryStorage, draft: &Draft) -> Result<(), String> {
    let mut list: Vec<IndexItem> = read_index(storage)
        .into_iter()
        .filter(|item| item.id != draft.id)
        .collect();
    list.insert(
        0,
        IndexItem {
            id: draft.id.clone(),
            reference: if draft.reference.is_empty() {
                draft.id.clone()
            } else {
                draft.reference.clone()
            },
            updated_at: draft.updated_at.clone(),
        },
    );
    list.truncate(20);
    let encoded = match serde_json::to_string(&list) {
        Ok(value) => value,
        Err(_) => return Err("encode".to_string()),
    };
    storage.set_item(INDEX_KEY, &encoded)
}

pub fn save_draft(storage: &mut MemoryStorage, draft: &Draft) -> SaveResult {
    let encoded = match serde_json::to_string(&persistable(draft)) {
        Ok(value) => value,
        Err(_) => {
            return SaveResult {
                ok: false,
                reason: "quota".to_string(),
            }
        }
    };
    if storage
        .set_item(&format!("{STORAGE_PREFIX}{}", draft.id), &encoded)
        .is_err()
    {
        return SaveResult {
            ok: false,
            reason: "quota".to_string(),
        };
    }
    if write_index(storage, draft).is_err() {
        return SaveResult {
            ok: false,
            reason: "quota".to_string(),
        };
    }
    SaveResult {
        ok: true,
        reason: String::new(),
    }
}

pub fn load_draft(storage: &MemoryStorage, id: &str) -> Option<Draft> {
    if id.is_empty() {
        return None;
    }
    let text = storage.get_item(&format!("{STORAGE_PREFIX}{id}"))?;
    let mut draft: Draft = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => return None,
    };
    if draft.version != VERSION {
        return None;
    }
    draft.history.clear();
    draft.future.clear();
    Some(draft)
}

pub fn list_drafts(storage: &MemoryStorage) -> Vec<IndexItem> {
    let mut items = read_index(storage);
    items.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
    items
}

pub fn latest_draft(storage: &MemoryStorage) -> Option<IndexItem> {
    list_drafts(storage).into_iter().next()
}

pub fn state_stub() -> Option<State> {
    None
}
