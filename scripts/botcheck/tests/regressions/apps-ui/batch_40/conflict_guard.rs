use super::conflict_merge::{merge, Conflict, MergeResult};
use std::collections::BTreeMap;

pub const MAX_RETRIES: usize = 2;

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub base_version: Option<u64>,
    pub base_content: String,
}

#[derive(Clone, Debug, Default)]
pub struct GuardState {
    pub base_version: Option<u64>,
    pub base_content: String,
    pub conflicts: Vec<Conflict>,
    pub remote_dirty: bool,
}

#[derive(Clone, Debug)]
pub struct Prepared {
    pub body: String,
    pub expected_version: Option<u64>,
    pub merged: bool,
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub version: u64,
    pub content: String,
}

#[derive(Clone, Debug, Default)]
pub struct Refusal {
    pub current_version: Option<u64>,
    pub current_content: Option<String>,
}

pub struct Guard {
    states: BTreeMap<String, GuardState>,
    seq: usize,
}

impl Guard {
    pub fn new() -> Self {
        Self {
            states: BTreeMap::new(),
            seq: 0,
        }
    }

    fn state(&mut self, doc_id: &str) -> &mut GuardState {
        let key = doc_id.to_string();
        self.states.entry(key).or_default()
    }

    pub fn mark_remote(&mut self, doc_id: &str) {
        self.state(doc_id).remote_dirty = true;
    }

    pub fn record_conflict(
        &mut self,
        doc_id: &str,
        kind: &str,
        base: &str,
        local: &str,
        remote: &str,
    ) -> Conflict {
        let key = doc_id.to_string();
        self.seq += 1;
        let conflict = Conflict {
            id: format!("cf-0-{}", self.seq),
            kind: if kind.is_empty() {
                "overlap".to_string()
            } else {
                kind.to_string()
            },
            base: base.to_string(),
            local: local.to_string(),
            remote: remote.to_string(),
            resolved: false,
        };
        self.state(&key).conflicts.push(conflict.clone());
        conflict
    }

    pub fn pending(&mut self, doc_id: &str) -> Vec<Conflict> {
        self.state(doc_id)
            .conflicts
            .iter()
            .filter(|item| !item.resolved)
            .cloned()
            .collect()
    }

    pub fn resolve(&mut self, doc_id: &str, conflict_id: &str, choice: &str) -> Option<String> {
        if choice != "local" && choice != "remote" && choice != "both" {
            return None;
        }
        let state = self.state(doc_id);
        let found = match state.conflicts.iter_mut().find(|item| item.id == conflict_id) {
            Some(item) => item,
            None => return None,
        };
        found.resolved = true;
        if choice == "both" {
            return Some(format!(
                "<div data-gb-conflict=\"both\" data-gb-conflict-id=\"{}\"><div data-gb-conflict-side=\"local\">{}</div><div data-gb-conflict-side=\"remote\">{}</div></div>",
                found.id, found.local, found.remote
            ));
        }
        Some(if choice == "local" {
            found.local.clone()
        } else {
            found.remote.clone()
        })
    }

    pub fn merge(
        &mut self,
        doc_id: &str,
        base_html: &str,
        local_html: &str,
        remote_html: &str,
    ) -> MergeResult {
        let result = merge(base_html, local_html, remote_html, &mut |kind, base, local, remote| {
            self.record_conflict(doc_id, kind, base, local, remote)
        });
        result
    }

    pub fn reconcile(
        &mut self,
        doc_id: &str,
        entry: &mut Entry,
        local_body: &str,
        remote: Option<Doc>,
    ) -> Prepared {
        let target_base_version = self.state(doc_id).base_version;
        let target_base_content = self.state(doc_id).base_content.clone();
        if entry.base_version.is_none() {
            entry.base_version = target_base_version;
        }
        if entry.base_content.is_empty() {
            entry.base_content = target_base_content;
        }
        let preflight = {
            let target = self.state(doc_id);
            target.remote_dirty || entry.base_version.is_none()
        };
        if !preflight {
            return Prepared {
                body: local_body.to_string(),
                expected_version: entry.base_version,
                merged: false,
            };
        }
        self.state(doc_id).remote_dirty = false;
        let doc = match remote {
            Some(doc) => doc,
            None => {
                return Prepared {
                    body: local_body.to_string(),
                    expected_version: entry.base_version,
                    merged: false,
                }
            }
        };
        let remote_content = doc.content;
        let remote_version = doc.version;
        if entry.base_content.is_empty() {
            entry.base_version = Some(remote_version);
            entry.base_content = remote_content.clone();
            let target = self.state(doc_id);
            target.base_version = Some(remote_version);
            target.base_content = remote_content;
            return Prepared {
                body: local_body.to_string(),
                expected_version: Some(remote_version),
                merged: false,
            };
        }
        if entry.base_version == Some(remote_version) && remote_content == entry.base_content {
            return Prepared {
                body: local_body.to_string(),
                expected_version: Some(remote_version),
                merged: false,
            };
        }
        let result = self.merge(doc_id, &entry.base_content, local_body, &remote_content);
        entry.base_version = Some(remote_version);
        entry.base_content = remote_content.clone();
        let target = self.state(doc_id);
        target.base_version = Some(remote_version);
        target.base_content = remote_content;
        Prepared {
            body: result.html,
            expected_version: Some(remote_version),
            merged: result.merged,
        }
    }

    pub fn recover(
        &mut self,
        doc_id: &str,
        entry: &mut Entry,
        local_body: &str,
        refusal: &Refusal,
        loaded: Option<Doc>,
    ) -> Prepared {
        let remote_content = match &refusal.current_content {
            Some(content) => content.clone(),
            None => match &loaded {
                Some(doc) => doc.content.clone(),
                None => {
                    return Prepared {
                        body: local_body.to_string(),
                        expected_version: entry.base_version,
                        merged: false,
                    }
                }
            },
        };
        let remote_version = match refusal.current_version {
            Some(version) => version,
            None => match &loaded {
                Some(doc) => doc.version,
                None => entry.base_version.unwrap_or(1),
            },
        };
        let base = if entry.base_content.is_empty() {
            remote_content.clone()
        } else {
            entry.base_content.clone()
        };
        let result = self.merge(doc_id, &base, local_body, &remote_content);
        entry.base_version = Some(remote_version);
        entry.base_content = remote_content.clone();
        let target = self.state(doc_id);
        target.base_version = Some(remote_version);
        target.base_content = remote_content;
        Prepared {
            body: result.html,
            expected_version: Some(remote_version),
            merged: true,
        }
    }

    pub fn accept(
        &mut self,
        doc_id: &str,
        entry: &mut Entry,
        new_version: Option<u64>,
        body: &str,
    ) -> Option<u64> {
        let version = match new_version {
            Some(version) => Some(version),
            None => entry.base_version.map(|base| base + 1),
        };
        entry.base_version = version;
        entry.base_content = body.to_string();
        let target = self.state(doc_id);
        target.base_version = version;
        target.base_content = body.to_string();
        version
    }
}
