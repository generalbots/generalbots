use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct RecentEntry {
    pub origin: String,
    pub file_id: String,
    pub conversation: String,
    pub path: String,
    pub name: String,
    pub source: String,
    pub location: String,
    pub files: Vec<String>,
    pub version: String,
    pub available: bool,
    pub updated: bool,
    pub zoom: f64,
    pub fit: bool,
    pub scroll_top: i32,
}

#[derive(Clone, Debug)]
pub struct PreviewState {
    pub conversation: String,
    pub path: String,
    pub files: Vec<String>,
    pub index: i32,
    pub zoom: f64,
    pub fit: bool,
    pub restore_scroll: i32,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            conversation: String::new(),
            path: String::new(),
            files: Vec::new(),
            index: -1,
            zoom: 1.0,
            fit: true,
            restore_scroll: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreparedOptions {
    pub zoom: f64,
    pub fit: bool,
    pub scroll_top: i32,
}

impl Default for PreparedOptions {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            fit: true,
            scroll_top: 0,
        }
    }
}

fn djb2_base36(value: &str) -> String {
    let mut hash: u32 = 5381;
    for ch in value.encode_utf16() {
        hash = hash.wrapping_shl(5).wrapping_add(hash).wrapping_add(ch as u32);
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if hash == 0 {
        return "0".to_string();
    }
    let mut number = hash;
    let mut out = Vec::new();
    while number > 0 {
        out.push(DIGITS[(number % 36) as usize] as char);
        number /= 36;
    }
    out.reverse();
    out.into_iter().collect()
}

impl PreparedOptions {
    pub fn from_options(zoom: Option<f64>, fit: Option<bool>, scroll_top: Option<i32>) -> Self {
        let zoom_value = match zoom {
            Some(value) if value > 0.0 => value,
            _ => 1.0,
        };
        let fit_value = match fit {
            Some(value) => value,
            None => true,
        };
        let scroll = match scroll_top {
            Some(value) if value > 0 => value,
            _ => 0,
        };
        Self {
            zoom: zoom_value,
            fit: fit_value,
            scroll_top: scroll,
        }
    }
}

pub struct PreviewRecents {
    pub storage: BTreeMap<String, String>,
    pub session_user: String,
    pub session_workspace: String,
    pub active_scope: Option<String>,
    pub entries: Vec<RecentEntry>,
    pub state: PreviewState,
    pub body_scroll_top: i32,
    pub groups: BTreeMap<String, Vec<String>>,
    pub fetch_urls: Vec<String>,
    pub status: String,
    pub list_text: String,
    pub panel_hidden: bool,
    pub toggle_expanded: bool,
    pub focus: String,
    pub panel_trigger: String,
    pub wm_closed: usize,
    pub wm_active_window: String,
}

impl PreviewRecents {
    pub fn new(conversation: &str, path: &str) -> Self {
        let mut groups = BTreeMap::new();
        groups.insert(
            "conv-a".to_string(),
            vec!["output/a1.png".to_string(), "output/report.png".to_string()],
        );
        groups.insert("conv-b".to_string(), vec!["docs/report.png".to_string()]);
        Self {
            storage: BTreeMap::new(),
            session_user: "user-a".to_string(),
            session_workspace: "workspace-a".to_string(),
            active_scope: None,
            entries: Vec::new(),
            state: PreviewState {
                conversation: conversation.to_string(),
                path: path.to_string(),
                ..PreviewState::default()
            },
            body_scroll_top: 0,
            groups,
            fetch_urls: Vec::new(),
            status: String::new(),
            list_text: String::new(),
            panel_hidden: true,
            toggle_expanded: false,
            focus: "none".to_string(),
            panel_trigger: "toggle".to_string(),
            wm_closed: 0,
            wm_active_window: "preview".to_string(),
        }
    }

    pub fn scope_key(&self) -> String {
        let source = format!("{}|{}", self.session_user, self.session_workspace);
        format!("gb-preview-recent:v1:{}", djb2_base36(&source))
    }

    pub fn ensure_scope(&mut self) {
        let key = self.scope_key();
        if self.active_scope.as_deref() == Some(key.as_str()) {
            return;
        }
        self.active_scope = Some(key.clone());
        self.entries.clear();
        let raw = match self.storage.get(&key) {
            Some(value) => value.clone(),
            None => return,
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => return,
        };
        if let Some(list) = parsed.as_array() {
            for item in list.iter().take(8) {
                if let Some(entry) = entry_from_json(item) {
                    if !entry.origin.is_empty() && !entry.file_id.is_empty() {
                        self.entries.push(entry);
                    }
                }
            }
        }
    }

    fn save(&mut self) {
        let key = self.scope_key();
        let list: Vec<Value> = self.entries.iter().map(entry_to_json).collect();
        self.storage
            .insert(key, Value::Array(list).to_string());
    }

    fn origin_of(conversation: &str) -> String {
        if conversation.is_empty() {
            "drive".to_string()
        } else {
            format!("chat:{conversation}")
        }
    }

    fn base_name(path: &str) -> String {
        let clean = path.trim_end_matches('/');
        match clean.rsplit('/').next() {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => "file".to_string(),
        }
    }

    fn parent_path(path: &str) -> String {
        let clean = path.trim_start_matches('/');
        match clean.rfind('/') {
            Some(index) if index > 0 => clean[..index].to_string(),
            _ => "/".to_string(),
        }
    }

    fn identity(&self) -> Option<(String, String)> {
        if self.state.path.is_empty() {
            return None;
        }
        let origin = Self::origin_of(&self.state.conversation);
        let file_id = format!("{origin}::{}", self.state.path);
        Some((origin, file_id))
    }

    fn find_index(&self, origin: &str, file_id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.origin == origin && entry.file_id == file_id)
    }

    pub fn capture_view(&mut self) {
        self.ensure_scope();
        let (origin, file_id) = match self.identity() {
            Some(value) => value,
            None => return,
        };
        if let Some(index) = self.find_index(&origin, &file_id) {
            if let Some(entry) = self.entries.get_mut(index) {
                entry.zoom = self.state.zoom;
                entry.fit = self.state.fit;
                entry.scroll_top = self.body_scroll_top;
            }
            self.save();
        }
    }

    fn record(&mut self, signature: &str) {
        self.ensure_scope();
        let (origin, file_id) = match self.identity() {
            Some(value) => value,
            None => return,
        };
        let previous = self
            .find_index(&origin, &file_id)
            .and_then(|index| self.entries.get(index).cloned());
        let updated = match &previous {
            Some(entry) => {
                !entry.version.is_empty()
                    && !signature.is_empty()
                    && entry.version != signature
            }
            None => false,
        };
        let source = if self.state.conversation.is_empty() {
            "drive".to_string()
        } else {
            "chat".to_string()
        };
        let entry = RecentEntry {
            origin: origin.clone(),
            file_id: file_id.clone(),
            conversation: self.state.conversation.clone(),
            path: self.state.path.clone(),
            name: Self::base_name(&self.state.path),
            source,
            location: Self::parent_path(&self.state.path),
            files: self.state.files.iter().take(200).cloned().collect(),
            version: signature.to_string(),
            available: true,
            updated,
            zoom: self.state.zoom,
            fit: self.state.fit,
            scroll_top: self.body_scroll_top,
        };
        let mut next = vec![entry];
        next.extend(self.entries.iter().filter(|item| {
            item.origin != origin || item.file_id != file_id
        }).cloned());
        next.truncate(8);
        self.entries = next;
        self.save();
        self.render_list();
    }

    fn reset_state(
        &mut self,
        conversation: &str,
        path: &str,
        files: Option<&[String]>,
        opts: PreparedOptions,
    ) {
        self.capture_view();
        let supplied = match files {
            Some(list) => list.to_vec(),
            None => Vec::new(),
        };
        let mut list = if !supplied.is_empty() {
            supplied
        } else {
            let discovered = match self.groups.get(conversation) {
                Some(items) => items.clone(),
                None => Vec::new(),
            };
            if !discovered.is_empty() {
                discovered
            } else if !path.is_empty() {
                vec![path.to_string()]
            } else {
                Vec::new()
            }
        };
        let mut final_path = path.to_string();
        if !path.is_empty() && !list.iter().any(|item| item == path) {
            list.insert(0, path.to_string());
        }
        if path.is_empty() && !list.is_empty() {
            final_path = list[0].clone();
        }
        let index = list
            .iter()
            .position(|item| item == &final_path)
            .map_or(-1, |value| value as i32);
        self.state.conversation = conversation.to_string();
        self.state.path = final_path.clone();
        self.state.files = list;
        self.state.index = index;
        self.state.zoom = opts.zoom;
        self.state.fit = opts.fit;
        self.state.restore_scroll = opts.scroll_top;
        self.fetch_urls.push(format!(
            "/api/agent/vm/file?conversation={conversation}&path={final_path}"
        ));
    }

}

fn entry_to_json(entry: &RecentEntry) -> Value {
    json!({
        "origin": entry.origin,
        "fileId": entry.file_id,
        "conversation": entry.conversation,
        "path": entry.path,
        "name": entry.name,
        "source": entry.source,
        "location": entry.location,
        "files": entry.files,
        "version": entry.version,
        "available": entry.available,
        "updated": entry.updated,
        "timestamp": 1,
        "zoom": entry.zoom,
        "fit": entry.fit,
        "scrollTop": entry.scroll_top
    })
}

fn entry_from_json(value: &Value) -> Option<RecentEntry> {
    let origin = value.get("origin")?.as_str()?.to_string();
    let file_id = value.get("fileId")?.as_str()?.to_string();
    let conversation = value.get("conversation")?.as_str()?.to_string();
    let path = value.get("path")?.as_str()?.to_string();
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("file")
        .to_string();
    let source = value
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("chat")
        .to_string();
    let location = value
        .get("location")
        .and_then(Value::as_str)
        .unwrap_or("/")
        .to_string();
    let files = value
        .get("files")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let version = value
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let available = value.get("available").and_then(Value::as_bool).unwrap_or(true);
    let updated = value.get("updated").and_then(Value::as_bool).unwrap_or(false);
    let zoom = value.get("zoom").and_then(Value::as_f64).unwrap_or(1.0);
    let fit = value.get("fit").and_then(Value::as_bool).unwrap_or(true);
    let scroll_top = value
        .get("scrollTop")
        .and_then(Value::as_i64)
        .unwrap_or(0) as i32;
    Some(RecentEntry {
        origin,
        file_id,
        conversation,
        path,
        name,
        source,
        location,
        files,
        version,
        available,
        updated,
        zoom,
        fit,
        scroll_top,
    })
}

#[path = "preview_recents_model_part2.rs"]
mod preview_recents_model_part2;
