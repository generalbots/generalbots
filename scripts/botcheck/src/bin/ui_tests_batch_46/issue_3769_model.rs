use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const OLD_BODY: &str = "<p>Server body</p>";
pub const DEFAULT_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const BASE_NOW: u64 = 1_700_000_000_000;

#[derive(Clone, Debug, Default)]
pub struct MemoryStorage {
    pub data: BTreeMap<String, String>,
    pub reject_writes: bool,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shared() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self::new()))
    }

    pub fn get_item(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    pub fn set_item(&mut self, key: &str, value: &str) -> bool {
        if self.reject_writes {
            return false;
        }
        self.data.insert(key.to_string(), value.to_string());
        true
    }

    pub fn remove_item(&mut self, key: &str) {
        self.data.remove(key);
    }
}

#[derive(Clone, Debug)]
pub enum DraftState {
    Missing,
    Ok(Value),
    OtherUser,
    Legacy,
    Expired,
    Corrupt,
    Newer,
}

#[derive(Clone, Debug, Default)]
pub struct Banner {
    pub visible: bool,
    pub text: String,
    pub buttons: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Fetch {
    pub url: String,
    pub body: Value,
}

#[derive(Clone, Debug, Default)]
pub struct DocWrite {
    pub content: String,
    pub title: Option<String>,
    pub base_title: Option<String>,
}

pub struct Editor {
    pub local: Rc<RefCell<MemoryStorage>>,
    pub captured_scope: String,
    pub now: u64,
    pub ttl: u64,
    pub online: bool,
    pub fetch_ok: bool,
    pub guard_mismatch: bool,
    pub title_value: String,
    pub status_text: String,
    pub view_id: String,
    pub view_title: String,
    pub row_doc_id: String,
    pub row_text: String,
    pub article_doc_id: String,
    pub article_html: String,
    pub fetches: Vec<Fetch>,
    pub docs_writes: BTreeMap<String, DocWrite>,
    pub banner: Banner,
    pub banner_action: Option<String>,
    pub banner_owned_by: Option<String>,
    pub prompts: BTreeMap<String, String>,
    pub restoring: BTreeMap<String, String>,
}

impl Editor {
    pub fn boot(
        local: Rc<RefCell<MemoryStorage>>,
        scope: &str,
        old_title: &str,
        doc_id: &str,
        online: bool,
        fetch_ok: bool,
        now: u64,
    ) -> Self {
        Self {
            local,
            captured_scope: scope.to_string(),
            now,
            ttl: DEFAULT_TTL_MS,
            online,
            fetch_ok,
            guard_mismatch: false,
            title_value: old_title.to_string(),
            status_text: String::new(),
            view_id: doc_id.to_string(),
            view_title: old_title.to_string(),
            row_doc_id: doc_id.to_string(),
            row_text: old_title.to_string(),
            article_doc_id: doc_id.to_string(),
            article_html: OLD_BODY.to_string(),
            fetches: Vec::new(),
            docs_writes: BTreeMap::new(),
            banner: Banner::default(),
            banner_action: None,
            banner_owned_by: None,
            prompts: BTreeMap::new(),
            restoring: BTreeMap::new(),
        }
    }

    pub fn draft_key(key: &str) -> String {
        format!("gb-offline-draft:{key}")
    }

    pub fn banner_visible(&self) -> bool {
        self.banner.visible
    }

    pub fn banner_text(&self) -> &str {
        &self.banner.text
    }

    pub fn banner_buttons(&self) -> &[String] {
        &self.banner.buttons
    }

    pub(crate) fn show_banner(&mut self, text: &str, action: Option<&str>) {
        self.banner.visible = true;
        self.banner.text = text.to_string();
        self.banner.buttons = match action {
            Some(label) => vec![label.to_string()],
            None => Vec::new(),
        };
        if action == Some("Restore") {
            self.banner_action = Some("restore".to_string());
        }
    }

    pub(crate) fn hide_banner(&mut self) {
        self.banner.visible = false;
    }

    fn remove_key(&mut self, key: &str) {
        self.local.borrow_mut().remove_item(key);
    }

    pub fn state_of(&mut self, key: &str) -> DraftState {
        let full = Self::draft_key(key);
        let raw_opt = {
            let storage = self.local.borrow();
            storage.get_item(&full)
        };
        let raw = match raw_opt {
            Some(raw) => raw,
            None => return DraftState::Missing,
        };
        let record = match serde_json::from_str::<Value>(&raw) {
            Ok(value) => value,
            Err(_) => {
                self.remove_key(&full);
                return DraftState::Corrupt;
            }
        };
        if !record.is_object() || !record.get("c").map(Value::is_string).unwrap_or(false) {
            self.remove_key(&full);
            return DraftState::Corrupt;
        }
        let written = record.get("t").and_then(Value::as_u64).unwrap_or(0);
        let expiry = if written > 0 {
            written.saturating_add(self.ttl)
        } else {
            0
        };
        if expiry > 0 && self.now > expiry {
            self.remove_key(&full);
            return DraftState::Expired;
        }
        let scope = record.get("s").and_then(Value::as_str).unwrap_or("");
        if scope.is_empty() {
            return DraftState::Legacy;
        }
        if let Some(version) = record.get("v").and_then(Value::as_u64) {
            if version > 2 {
                return DraftState::Newer;
            }
        }
        if scope != self.captured_scope {
            return DraftState::OtherUser;
        }
        DraftState::Ok(record)
    }

    pub fn draft_save(
        &mut self,
        key: &str,
        content: &str,
        title: Option<&str>,
        base_title: Option<&str>,
    ) -> bool {
        if content.len() > 4 * 1024 * 1024 || self.captured_scope.is_empty() {
            return false;
        }
        let mut record = Map::new();
        record.insert("v".to_string(), json!(2));
        record.insert("t".to_string(), json!(self.now));
        record.insert("c".to_string(), json!(content));
        record.insert("s".to_string(), json!(self.captured_scope));
        if let Some(value) = title {
            record.insert("title".to_string(), json!(value));
        }
        if let Some(value) = base_title {
            record.insert("baseTitle".to_string(), json!(value));
        }
        let encoded = Value::Object(record).to_string();
        let stored = self
            .local
            .borrow_mut()
            .set_item(&Self::draft_key(key), &encoded);
        if stored {
            self.sweep_expired();
        }
        stored
    }

    pub fn draft_load(&mut self, key: &str) -> Option<Value> {
        match self.state_of(key) {
            DraftState::Ok(value) => Some(value),
            _ => None,
        }
    }

    fn sweep_expired(&mut self) {
        let keys: Vec<String> = self
            .local
            .borrow()
            .data
            .keys()
            .filter_map(|key| key.strip_prefix("gb-offline-draft:").map(str::to_string))
            .collect();
        let mut to_remove = Vec::new();
        for key in keys {
            match self.state_of(&key) {
                DraftState::Expired | DraftState::Corrupt => {
                    to_remove.push(Self::draft_key(&key));
                }
                _ => {}
            }
        }
        let mut storage = self.local.borrow_mut();
        for key in to_remove {
            storage.remove_item(&key);
        }
    }

    pub(crate) fn clear_draft(&mut self, key: &str) {
        self.local
            .borrow_mut()
            .remove_item(&Self::draft_key(key));
    }

    pub(crate) fn state_name(state: &DraftState) -> &'static str {
        match state {
            DraftState::Missing => "missing",
            DraftState::Ok(_) => "ok",
            DraftState::OtherUser => "other-user",
            DraftState::Legacy => "legacy",
            DraftState::Expired => "expired",
            DraftState::Corrupt => "corrupt",
            DraftState::Newer => "newer",
        }
    }

    pub(crate) fn unavailable_message(state: &DraftState) -> String {
        match state {
            DraftState::Expired => "Your local draft expired and was removed.".to_string(),
            DraftState::Legacy => "A local draft from an older version can't be restored safely.".to_string(),
            DraftState::Corrupt => "A local draft could not be read and was removed.".to_string(),
            DraftState::Newer => "A local draft was created by a newer version and can't be restored here.".to_string(),
            _ => String::new(),
        }
    }
}
