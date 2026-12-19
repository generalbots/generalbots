//! Bookmark storage/marker simulation for the docs-nav port (#2485).

use super::docs_nav_core::{deterministic_uuid, doc_key};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkItem {
    pub id: String,
    pub name: String,
    pub offset: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkMarker {
    pub id: String,
    pub name: String,
    pub editable: bool,
    pub class: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkXref {
    pub target_id: String,
    pub href: String,
    pub text: String,
    pub attr: String,
}

#[derive(Clone, Debug, Default)]
pub struct DocMarkers {
    pub markers: Vec<BookmarkMarker>,
    pub xrefs: Vec<BookmarkXref>,
}

pub struct BookmarkWorld {
    pub store: BTreeMap<String, String>,
    pub doc_id: Option<String>,
    pub items: BTreeMap<String, Vec<BookmarkItem>>,
    pub docs: BTreeMap<String, DocMarkers>,
    pub tr_keys: Vec<String>,
    pub uuid_counter: u64,
    pub saves: usize,
}

impl BookmarkWorld {
    pub fn new() -> Self {
        BookmarkWorld {
            store: BTreeMap::new(),
            doc_id: None,
            items: BTreeMap::new(),
            docs: BTreeMap::new(),
            tr_keys: Vec::new(),
            uuid_counter: 0,
            saves: 0,
        }
    }

    pub fn effective_doc_id(&self) -> String {
        match &self.doc_id {
            Some(value) if !value.is_empty() => value.clone(),
            _ => "current".to_string(),
        }
    }

    pub fn set_doc_id(&mut self, id: Option<&str>) {
        self.doc_id = id.map(|value| value.to_string());
    }

    fn persist_items(&mut self, doc_id: &str) {
        let rows: Vec<Value> = match self.items.get(doc_id) {
            Some(items) => items
                .iter()
                .map(|item| json!({"id": item.id, "name": item.name, "offset": item.offset}))
                .collect(),
            None => Vec::new(),
        };
        let key = doc_key(Some(doc_id), "bookmarks");
        self.store.insert(key, Value::Array(rows).to_string());
    }

    pub fn add_bookmark(&mut self, name: &str, offset: Option<i64>) -> Option<String> {
        let doc = self.effective_doc_id();
        let at = match offset {
            Some(value) => value,
            None => 7,
        };
        self.uuid_counter += 1;
        let id = format!("bm-{}", deterministic_uuid(self.uuid_counter));
        let entries = self.items.entry(doc.clone()).or_insert_with(Vec::new);
        entries.push(BookmarkItem { id: id.clone(), name: name.to_string(), offset: at });
        self.persist_items(&doc);
        let markers = self.docs.entry(doc).or_insert_with(DocMarkers::default);
        markers.markers.push(BookmarkMarker {
            id: id.clone(),
            name: name.to_string(),
            editable: false,
            class: "gb-bookmark-marker".to_string(),
        });
        self.tr_keys.push("docs-bm-created".to_string());
        self.saves += 1;
        Some(id)
    }

    pub fn delete_bookmark(&mut self, id: &str) {
        let doc = self.effective_doc_id();
        if let Some(entries) = self.items.get_mut(&doc) {
            entries.retain(|item| item.id != id);
        }
        self.persist_items(&doc);
        if let Some(markers) = self.docs.get_mut(&doc) {
            markers.markers.retain(|marker| marker.id != id);
        }
        self.tr_keys.push("docs-bm-deleted".to_string());
        self.saves += 1;
    }

    pub fn marker(&self, id: &str) -> Option<BookmarkMarker> {
        let doc = self.effective_doc_id();
        match self.docs.get(&doc) {
            Some(state) => state.markers.iter().find(|marker| marker.id == id).cloned(),
            None => None,
        }
    }

    pub fn goto_bookmark(&self, id: &str) -> bool {
        self.marker(id).is_some()
    }

    pub fn insert_bookmark_ref(&mut self, id: &str) -> bool {
        let doc = self.effective_doc_id();
        let item = match self.items.get(&doc) {
            Some(items) => items.iter().find(|item| item.id == id).cloned(),
            None => None,
        };
        let name = match item {
            Some(value) if self.marker(id).is_some() => value.name,
            _ => return false,
        };
        let state = self.docs.entry(doc).or_insert_with(DocMarkers::default);
        state.xrefs.push(BookmarkXref {
            target_id: id.to_string(),
            href: format!("#{id}"),
            text: name,
            attr: id.to_string(),
        });
        self.saves += 1;
        self.tr_keys.push("docs-bm-xref-inserted".to_string());
        true
    }

    pub fn xrefs(&self) -> Vec<BookmarkXref> {
        let doc = self.effective_doc_id();
        match self.docs.get(&doc) {
            Some(state) => state.xrefs.clone(),
            None => Vec::new(),
        }
    }

    pub fn marker_count(&self) -> usize {
        let doc = self.effective_doc_id();
        match self.docs.get(&doc) {
            Some(state) => state.markers.len(),
            None => 0,
        }
    }

    pub fn bookmark_pane_count(&self) -> usize {
        let doc = self.effective_doc_id();
        match self.items.get(&doc) {
            Some(items) => items.len(),
            None => 0,
        }
    }
}
