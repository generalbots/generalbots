use std::collections::BTreeMap;
pub use super::notepad_export_types::*;
#[derive(Clone, Debug)]
struct Snapshot {
    note: String,
    full: String,
    excerpt: String,
    start: usize,
    end: usize,
    scroll_top: i64,
    has_selection: bool,
}
pub struct NotepadExport {
    pub store: BTreeMap<String, String>,
    pub writes: Vec<(String, String)>,
    pub fail_writes: bool,
    pub ta_value: String,
    pub sel_start: usize,
    pub sel_end: usize,
    pub scroll_top: i64,
    pub ta_focused: bool,
    pub panel_hidden: bool,
    pub export_status: String,
    pub summary: String,
    pub name_input: String,
    pub selection_checked: bool,
    pub selection_disabled: bool,
    pub entire_checked: bool,
    pub manual_hidden: bool,
    pub manual_value: String,
    pub manual_focused: bool,
    pub save_status: String,
    pub retry_hidden: bool,
    pub anchors: Vec<Anchor>,
    pub blobs: Vec<Blob>,
    pub created_urls: Vec<CreatedUrl>,
    pub revoked_urls: Vec<String>,
    timers: Vec<String>,
    pub network_calls: u32,
    no_object_url: bool,
    prompt_name: Option<String>,
    current_note: String,
    snapshot: Option<Snapshot>,
    last_suggested: String,
}
impl NotepadExport {
    pub fn boot(options: NotepadOptions) -> Self {
        let mut index = BTreeMap::new();
        index.insert(ARTICLE.to_string(), NOTE_TEXT.to_string());
        index.insert(OTHER_NOTE.to_string(), "Conteúdo da outra nota".to_string());
        let index_text = match serde_json::to_string(&index) {
            Ok(text) => text,
            Err(_) => "{}".to_string(),
        };
        let mut store = BTreeMap::new();
        store.insert(INDEX_KEY.to_string(), index_text);
        store.insert(LAST_KEY.to_string(), ARTICLE.to_string());
        store.insert(CARET_KEY.to_string(), "{}".to_string());
        Self {
            store,
            writes: Vec::new(),
            fail_writes: false,
            ta_value: NOTE_TEXT.to_string(),
            sel_start: 0,
            sel_end: 0,
            scroll_top: 0,
            ta_focused: false,
            panel_hidden: true,
            export_status: String::new(),
            summary: String::new(),
            name_input: String::new(),
            selection_checked: false,
            selection_disabled: false,
            entire_checked: true,
            manual_hidden: true,
            manual_value: String::new(),
            manual_focused: false,
            save_status: String::new(),
            retry_hidden: true,
            anchors: Vec::new(),
            blobs: Vec::new(),
            created_urls: Vec::new(),
            revoked_urls: Vec::new(),
            timers: Vec::new(),
            network_calls: 0,
            no_object_url: options.no_object_url,
            prompt_name: options.prompt_name,
            current_note: ARTICLE.to_string(),
            snapshot: None,
            last_suggested: String::new(),
        }
    }
    pub fn set_fail_writes(&mut self, value: bool) {
        self.fail_writes = value;
    }
    fn load_index(&self) -> BTreeMap<String, String> {
        let raw = match self.store.get(INDEX_KEY) {
            Some(text) => text.clone(),
            None => return BTreeMap::new(),
        };
        match serde_json::from_str::<BTreeMap<String, String>>(&raw) {
            Ok(index) => index,
            Err(_) => BTreeMap::new(),
        }
    }
    fn save_index(&mut self, index: &BTreeMap<String, String>) -> bool {
        if self.fail_writes {
            return false;
        }
        let text = match serde_json::to_string(index) {
            Ok(value) => value,
            Err(_) => return false,
        };
        self.writes.push((INDEX_KEY.to_string(), text.clone()));
        self.store.insert(INDEX_KEY.to_string(), text);
        true
    }
    pub fn input_changed(&mut self, value: &str) {
        self.ta_value = value.to_string();
        let mut index = self.load_index();
        if self.current_note.is_empty() {
            return;
        }
        index.insert(self.current_note.clone(), self.ta_value.clone());
        if !self.save_index(&index) {
            self.save_status = "Not saved — storage full".to_string();
            self.retry_hidden = false;
            return;
        }
        self.retry_hidden = true;
        self.save_status = "Editing…".to_string();
    }
    pub fn create_note(&mut self) {
        let name = match &self.prompt_name {
            Some(value) => value.clone(),
            None => "note".to_string(),
        };
        if name.is_empty() {
            return;
        }
        let index = self.load_index();
        if index.contains_key(&name) {
            self.save_status = "A note with this name already exists.".to_string();
            self.retry_hidden = true;
        }
    }
    pub fn switch_note(&mut self, name: &str) {
        self.current_note = name.to_string();
        let index = self.load_index();
        self.ta_value = match index.get(name) {
            Some(text) => text.clone(),
            None => String::new(),
        };
        let length = self.ta_value.len();
        self.sel_start = length;
        self.sel_end = length;
        self.ta_focused = true;
    }
    fn slug(value: &str) -> String {
        let stripped = strip_diacritics(value);
        let mut sanitized = String::new();
        for character in stripped.chars() {
            let invalid = matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            ) || (character as u32) <= 0x1f;
            if invalid {
                sanitized.push('-');
            } else {
                sanitized.push(character);
            }
        }
        let mut joined = sanitized
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-");
        while joined.contains("--") {
            joined = joined.replace("--", "-");
        }
        let trimmed = joined.trim_matches(|character| matches!(character, ' ' | '.' | '-'));
        let mut lower = trimmed.to_lowercase();
        if lower.chars().count() > 80 {
            lower = lower.chars().take(80).collect();
            let cut = lower.trim_end_matches(|character| matches!(character, ' ' | '.' | '-'));
            lower = cut.to_string();
        }
        if lower.is_empty() {
            "note".to_string()
        } else {
            lower
        }
    }
    fn suggested_filename(note: &str, scope: &str) -> String {
        let mut base = Self::slug(if note.is_empty() { "note" } else { note });
        if scope == "selection" {
            base.push_str("-selection");
        }
        format!("{base}.txt")
    }
    fn portable_filename(raw: &str, scope: &str, note: &str) -> String {
        let mut value = raw.trim().to_string();
        if value.is_empty() {
            value = Self::suggested_filename(note, scope);
        }
        let mut clean = String::new();
        for character in value.chars() {
            let invalid = matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            ) || (character as u32) <= 0x1f;
            if invalid {
                clean.push('-');
            } else {
                clean.push(character);
            }
        }
        let trimmed = clean.trim_matches(|character| matches!(character, ' ' | '.' | '-'));
        let mut value = trimmed.to_string();
        if !value.to_lowercase().ends_with(".txt") {
            value.push_str(".txt");
        }
        let lower = value.to_lowercase();
        let base_length = if lower.ends_with(".txt") {
            value.len().saturating_sub(4)
        } else {
            value.len()
        };
        if base_length == 0 {
            value = Self::suggested_filename(note, scope);
        }
        value
    }
    fn scope_label(scope: &str) -> &'static str {
        if scope == "selection" {
            "Texto selecionado"
        } else {
            "Nota inteira"
        }
    }
    fn update_summary(&mut self) {
        let snapshot = match &self.snapshot {
            Some(value) => value.clone(),
            None => return,
        };
        let scope = if self.selection_checked {
            "selection"
        } else {
            "entire"
        };
        self.selection_disabled = !snapshot.has_selection;
        let trimmed = self.name_input.trim();
        let filename = if trimmed.is_empty() {
            Self::suggested_filename(&snapshot.note, scope)
        } else {
            trimmed.to_string()
        };
        self.summary = format!(
            "Será exportado {} como {filename}",
            Self::scope_label(scope)
        );
    }
    pub fn open_export(&mut self) {
        let full = self.ta_value.clone();
        let length = full.len();
        let mut start = self.sel_start.min(length);
        let mut end = self.sel_end.min(length);
        while start > 0 && !full.is_char_boundary(start) {
            start -= 1;
        }
        while end > 0 && !full.is_char_boundary(end) {
            end -= 1;
        }
        if end < start {
            std::mem::swap(&mut start, &mut end);
        }
        let excerpt = match full.get(start..end) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        let snapshot = Snapshot {
            note: self.current_note.clone(),
            full,
            excerpt,
            start,
            end,
            scroll_top: self.scroll_top,
            has_selection: end > start,
        };
        let has_selection = snapshot.has_selection;
        let note = snapshot.note.clone();
        self.snapshot = Some(snapshot);
        self.manual_hidden = true;
        self.manual_value.clear();
        self.export_status.clear();
        self.entire_checked = true;
        self.selection_checked = false;
        self.selection_disabled = !has_selection;
        self.last_suggested = Self::suggested_filename(&note, "entire");
        self.name_input = self.last_suggested.clone();
        self.panel_hidden = false;
        self.update_summary();
    }
    pub fn choose_scope(&mut self, scope: &str) {
        if scope == "selection" {
            self.selection_disabled = false;
            self.selection_checked = true;
            self.entire_checked = false;
            self.on_scope_change("selection");
        } else {
            self.entire_checked = true;
            self.selection_checked = false;
            self.on_scope_change("entire");
        }
    }
    fn on_scope_change(&mut self, scope: &str) {
        let snapshot = match &self.snapshot {
            Some(value) => value.clone(),
            None => return,
        };
        if scope == "selection" && !snapshot.has_selection {
            self.export_status =
                "Selecione um texto antes de exportar uma seleção.".to_string();
            self.entire_checked = true;
            self.selection_checked = false;
            self.update_summary();
            return;
        }
        let next_suggestion = Self::suggested_filename(&snapshot.note, scope);
        let trimmed = self.name_input.trim();
        if trimmed.is_empty() || trimmed == self.last_suggested {
            self.name_input = next_suggestion.clone();
        }
        self.last_suggested = next_suggestion;
        self.export_status.clear();
        self.update_summary();
    }
    fn show_manual(&mut self, text: &str) {
        self.manual_value = text.to_string();
        self.manual_hidden = false;
        self.manual_focused = true;
        self.export_status =
            "O download direto não está disponível. Copie o texto exportado abaixo.".to_string();
    }
    pub fn download(&mut self) {
        let snapshot = match &self.snapshot {
            Some(value) => value.clone(),
            None => return,
        };
        let scope = if self.selection_checked {
            "selection"
        } else {
            "entire"
        };
        if scope == "selection" && !snapshot.has_selection {
            self.export_status =
                "Selecione um texto antes de exportar uma seleção.".to_string();
            return;
        }
        let text = if scope == "selection" {
            snapshot.excerpt.clone()
        } else {
            snapshot.full.clone()
        };
        let filename = Self::portable_filename(&self.name_input, scope, &snapshot.note);
        self.name_input = filename.clone();
        if self.no_object_url {
            self.show_manual(&text);
            return;
        }
        let blob = Blob {
            text,
            mime: "text/plain;charset=utf-8".to_string(),
        };
        let url = format!("blob:notepad/{}", self.created_urls.len() + 1);
        self.blobs.push(blob.clone());
        self.created_urls.push(CreatedUrl {
            url: url.clone(),
            blob,
        });
        self.anchors.push(Anchor {
            href: url.clone(),
            download: filename.clone(),
            rel: "noopener".to_string(),
        });
        self.timers.push(url);
        self.export_status = format!("Exportado {filename}");
        self.update_summary();
    }
    pub fn run_last_timer(&mut self) {
        if let Some(url) = self.timers.pop() {
            self.revoked_urls.push(url);
        }
    }
    pub fn cancel(&mut self) {
        let snapshot = self.snapshot.take();
        self.panel_hidden = true;
        self.export_status.clear();
        self.manual_hidden = true;
        self.manual_value.clear();
        if let Some(snapshot) = snapshot {
            if self.current_note == snapshot.note && self.ta_value == snapshot.full {
                let length = self.ta_value.len();
                let mut start = snapshot.start.min(length);
                let mut end = snapshot.end.min(length);
                while start > 0 && !self.ta_value.is_char_boundary(start) {
                    start -= 1;
                }
                while end > 0 && !self.ta_value.is_char_boundary(end) {
                    end -= 1;
                }
                self.sel_start = start;
                self.sel_end = end;
                self.scroll_top = snapshot.scroll_top;
            }
            self.ta_focused = true;
        }
    }
    pub fn last_blob_text(&self) -> Option<String> {
        self.created_urls.last().map(|created| created.blob.text.clone())
    }
    pub fn created_count(&self) -> usize {
        self.created_urls.len()
    }
}
fn strip_diacritics(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
            'ç' | 'Ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ñ' | 'Ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ý' | 'ÿ' | 'Ý' => 'y',
            other => other,
        })
        .collect()
}
