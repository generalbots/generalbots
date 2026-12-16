use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub path: String,
    pub name: String,
}

impl FileRef {
    pub fn new(path: &str, name: &str) -> Self {
        Self {
            path: path.to_string(),
            name: name.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub refs: Vec<FileRef>,
    pub anchor: String,
}

impl Selection {
    pub fn has_path(&self, path: &str) -> bool {
        self.refs.iter().any(|item| item.path == path)
    }

    pub fn has_name(&self, name: &str) -> bool {
        self.refs.iter().any(|item| item.name == name)
    }

    pub fn add(&mut self, file: &FileRef) -> bool {
        if file.path.is_empty() {
            return false;
        }
        if self.has_path(&file.path) {
            self.anchor = file.path.clone();
            return false;
        }
        self.refs.push(file.clone());
        self.anchor = file.path.clone();
        true
    }

    pub fn add_all(&mut self, files: &[FileRef]) -> usize {
        let mut added = 0;
        let mut last: Option<String> = None;
        for file in files {
            if file.path.is_empty() || self.has_path(&file.path) {
                continue;
            }
            self.refs.push(file.clone());
            last = Some(file.path.clone());
            added += 1;
        }
        if let Some(value) = last {
            self.anchor = value;
        }
        added
    }

    pub fn remove(&mut self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        let before = self.refs.len();
        self.refs.retain(|item| item.path != path);
        let removed = self.refs.len() != before;
        if removed {
            self.anchor = path.to_string();
        }
        removed
    }

    pub fn toggle(&mut self, file: &FileRef) -> bool {
        if self.has_path(&file.path) {
            self.remove(&file.path);
            false
        } else {
            self.add(file);
            true
        }
    }

    pub fn range(&mut self, files: &[FileRef], target: &str) -> usize {
        let ids: Vec<String> = files.iter().map(|item| item.path.clone()).collect();
        let to = match ids.iter().position(|id| id == target) {
            Some(index) => index,
            None => return 0,
        };
        let from = match ids.iter().position(|id| id == &self.anchor) {
            Some(index) => index,
            None => {
                if self.add(&files[to]) {
                    return 1;
                }
                return 0;
            }
        };
        let start = from.min(to);
        let end = from.max(to);
        let mut added = 0;
        for file in &files[start..=end] {
            if self.add(file) {
                added += 1;
            }
        }
        self.anchor = target.to_string();
        added
    }

    pub fn clear(&mut self) -> bool {
        if self.refs.is_empty() {
            return false;
        }
        self.refs.clear();
        self.anchor.clear();
        true
    }

    pub fn ids(&self) -> Vec<String> {
        self.refs.iter().map(|item| item.path.clone()).collect()
    }

    pub fn size(&self) -> usize {
        self.refs.len()
    }

    pub fn list(&self) -> Vec<FileRef> {
        self.refs.clone()
    }
}

#[derive(Clone, Debug)]
pub struct CellState {
    pub file: FileRef,
    pub tile_first: bool,
    pub checkbox_present: bool,
    pub checkbox_parent_wrap: bool,
    pub checkbox_checked: bool,
    pub aria_label: String,
    pub hidden: bool,
}

pub struct Gallery {
    pub images: Vec<FileRef>,
    pub rendered: usize,
    pub selecting: bool,
    pub checks: BTreeMap<String, bool>,
    pub cells: Vec<CellState>,
    pub bar_hidden: bool,
    pub count_text: String,
    pub status_text: String,
    pub review_disabled: bool,
    pub clear_disabled: bool,
    pub toggle_expanded: bool,
    pub opened_count: usize,
    pub selection: Selection,
}

impl Gallery {
    pub fn new(images: Vec<FileRef>) -> Self {
        Self {
            rendered: images.len(),
            images,
            selecting: false,
            checks: BTreeMap::new(),
            cells: Vec::new(),
            bar_hidden: true,
            count_text: String::new(),
            status_text: String::new(),
            review_disabled: true,
            clear_disabled: true,
            toggle_expanded: false,
            opened_count: 0,
            selection: Selection::default(),
        }
    }

    pub fn set_images(&mut self, files: Vec<FileRef>) {
        self.rendered = files.len();
        self.images = files;
    }

    pub fn count_label(&self) -> String {
        let count = self.selection.size();
        if count == 0 {
            "No photos selected.".to_string()
        } else if count == 1 {
            "1 photo selected".to_string()
        } else {
            format!("{count} photos selected")
        }
    }

    pub fn sync(&mut self) {
        let count = self.selection.size();
        self.bar_hidden = !self.selecting;
        self.toggle_expanded = self.selecting;
        self.count_text = self.count_label();
        self.review_disabled = count == 0;
        self.clear_disabled = count == 0;
        for (id, checked) in &mut self.checks {
            *checked = self.selection.has_path(id);
        }
    }

    pub fn decorate(&mut self, file: &FileRef) -> CellState {
        let checked = self.selection.has_path(&file.path);
        self.checks.insert(file.path.clone(), checked);
        CellState {
            file: file.clone(),
            tile_first: true,
            checkbox_present: true,
            checkbox_parent_wrap: true,
            checkbox_checked: checked,
            aria_label: format!("Select {}", file.name),
            hidden: !self.selecting,
        }
    }

    pub fn set_selecting(&mut self, value: bool) {
        self.selecting = value;
        self.sync();
        if !value {
            self.status_text.clear();
        }
    }

    pub fn select_visible(&mut self) {
        let visible: Vec<FileRef> = self
            .images
            .iter()
            .take(self.rendered)
            .cloned()
            .collect();
        self.selection.add_all(&visible);
        self.set_selecting(true);
    }

    pub fn select_all(&mut self) {
        let all = self.images.clone();
        self.selection.add_all(&all);
        self.set_selecting(true);
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.status_text = "No photos selected.".to_string();
        self.sync();
    }

    pub fn cancel(&mut self) {
        self.selection.clear();
        self.set_selecting(false);
        self.status_text.clear();
    }

    pub fn reset_checks(&mut self) {
        self.checks.clear();
    }

    pub fn handle_tile_click(&mut self, file: &FileRef) -> bool {
        if !self.selecting {
            self.opened_count += 1;
            return false;
        }
        self.selection.toggle(file);
        self.sync();
        true
    }

    pub fn range(&mut self, target: &str) -> usize {
        let all = self.images.clone();
        let added = self.selection.range(&all, target);
        if added > 0 {
            self.sync();
        }
        added
    }

    pub fn render_cells(&mut self) {
        self.cells.clear();
        self.checks.clear();
        let files = self.images.clone();
        for file in &files {
            self.cells.push(self.decorate(file));
        }
    }

    pub fn cell_checked(&self, index: usize) -> bool {
        self.cells.get(index).map_or(false, |cell| cell.checkbox_checked)
    }
}

#[derive(Clone, Debug)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub members: Vec<FileRef>,
}

#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub album_id: String,
    pub member: FileRef,
    pub index: usize,
}

pub struct AlbumStore {
    pub storage: BTreeMap<String, String>,
    pub user: String,
    pub albums: Vec<Album>,
    pub active_id: String,
    pub undo: Vec<UndoEntry>,
    pub status_key: String,
    pub status_fallback: String,
    pub status_error: bool,
    pub next_id: usize,
    pub review_open: bool,
}

impl AlbumStore {
    pub fn new(storage: BTreeMap<String, String>, user: &str) -> Self {
        let mut store = Self {
            storage,
            user: user.to_string(),
            albums: Vec::new(),
            active_id: String::new(),
            undo: Vec::new(),
            status_key: String::new(),
            status_fallback: String::new(),
            status_error: false,
            next_id: 1,
            review_open: false,
        };
        store.load();
        store
    }

    pub fn storage_key(&self) -> String {
        format!("gb-photos-albums:{}", self.user)
    }

    fn load(&mut self) {
        self.albums.clear();
        self.active_id.clear();
        self.undo.clear();
        let key = self.storage_key();
        let raw = match self.storage.get(&key) {
            Some(value) => value.clone(),
            None => return,
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => return,
        };
        let list = parsed
            .get("albums")
            .and_then(Value::as_array)
            .cloned()
            .or_else(|| parsed.as_array().cloned())
            .unwrap_or_default();
        for item in list {
            if let Some(album) = album_from_json(&item) {
                self.albums.push(album);
            }
        }
    }

    fn write_all(&mut self) -> bool {
        let payload = json!({
            "albums": self.albums.iter().map(album_to_json).collect::<Vec<_>>(),
            "updatedAt": "2026-12-16T00:00:00Z"
        });
        self.storage
            .insert(self.storage_key(), payload.to_string());
        true
    }

    fn set_status(&mut self, key: &str, fallback: &str, error: bool) {
        self.status_key = key.to_string();
        self.status_fallback = fallback.to_string();
        self.status_error = error;
    }

    pub fn create_album(&mut self, name: &str, refs: Vec<FileRef>) -> Option<Album> {
        let clean = name.trim().to_string();
        if clean.is_empty() {
            self.set_status(
                "photos-album-name-required",
                "Enter a name for the album.",
                true,
            );
            return None;
        }
        let mut members: Vec<FileRef> = Vec::new();
        for item in refs {
            if !item.path.is_empty() && !members.iter().any(|seen| seen.path == item.path) {
                members.push(item);
            }
        }
        if members.is_empty() {
            self.set_status("photos-selection-empty", "No photos selected.", true);
            return None;
        }
        let id = format!("album-{}", self.next_id);
        self.next_id += 1;
        let album = Album {
            id,
            name: clean.clone(),
            members,
        };
        self.albums.insert(0, album.clone());
        self.write_all();
        self.set_status("photos-album-saved", "Album saved.", false);
        Some(album)
    }

    pub fn open(&mut self, id: &str) -> bool {
        if self.albums.iter().any(|album| album.id == id) {
            self.active_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> Option<Album> {
        self.albums
            .iter()
            .find(|album| album.id == self.active_id)
            .cloned()
    }

    pub fn rename_album(&mut self, id: &str, name: &str) -> bool {
        let clean = name.trim().to_string();
        if clean.is_empty() {
            self.set_status(
                "photos-album-name-required",
                "Enter a name for the album.",
                true,
            );
            return false;
        }
        let mut changed = false;
        for album in &mut self.albums {
            if album.id == id {
                album.name = clean.clone();
                changed = true;
            }
        }
        if changed {
            self.write_all();
            self.set_status("photos-album-renamed", "Album renamed.", false);
        }
        changed
    }

    pub fn remove_member(&mut self, album_id: &str, member_id: &str) -> bool {
        let mut removed: Option<(FileRef, usize)> = None;
        for album in &mut self.albums {
            if album.id != album_id {
                continue;
            }
            if let Some(index) = album.members.iter().position(|item| item.path == member_id) {
                let member = album.members.remove(index);
                removed = Some((member, index));
            }
            break;
        }
        match removed {
            Some((member, index)) => {
                self.undo = vec![UndoEntry {
                    album_id: album_id.to_string(),
                    member,
                    index,
                }];
                self.write_all();
                self.set_status("photos-album-member-removed", "Member removed.", false);
                true
            }
            None => false,
        }
    }

    pub fn has_undo(&self, album_id: &str) -> bool {
        match self.undo.last() {
            Some(entry) => album_id.is_empty() || entry.album_id == album_id,
            None => false,
        }
    }

    pub fn undo(&mut self) -> bool {
        let entry = match self.undo.pop() {
            Some(value) => value,
            None => return false,
        };
        let mut found = false;
        for album in &mut self.albums {
            if album.id == entry.album_id {
                let index = entry.index.min(album.members.len());
                album.members.insert(index, entry.member.clone());
                found = true;
                break;
            }
        }
        if found {
            self.write_all();
            self.undo.clear();
            self.set_status("photos-album-undone", "Member restored.", false);
        }
        found
    }

    pub fn missing(&self, album_id: &str, available: &[FileRef]) -> Vec<String> {
        let album = match self.albums.iter().find(|item| item.id == album_id) {
            Some(value) => value,
            None => return Vec::new(),
        };
        if available.is_empty() {
            return Vec::new();
        }
        album
            .members
            .iter()
            .filter(|member| !available.iter().any(|file| file.path == member.path))
            .map(|member| member.path.clone())
            .collect()
    }

    pub fn render_detail_rows(&self, available: &[FileRef]) -> Vec<DetailRow> {
        let album = match self.active() {
            Some(value) => value,
            None => return Vec::new(),
        };
        let missing = self.missing(&album.id, available);
        album
            .members
            .iter()
            .map(|member| {
                let is_missing = missing.iter().any(|id| id == &member.path);
                DetailRow {
                    member_id: member.path.clone(),
                    is_missing,
                    classes: if is_missing {
                        "photos-album-member is-missing".to_string()
                    } else {
                        "photos-album-member".to_string()
                    },
                    text: if is_missing {
                        format!("{} is no longer in your Drive.", member.name)
                    } else {
                        member.name.clone()
                    },
                    retry_text: "Remove".to_string(),
                    retry_class: "photos-retry".to_string(),
                }
            })
            .collect()
    }

    pub fn open_review(&mut self) -> bool {
        self.review_open = true;
        true
    }

    pub fn save_from_review(&mut self, name: &str, selection: &mut Selection) -> bool {
        let album = self.create_album(name, selection.list());
        if album.is_none() {
            return false;
        }
        selection.clear();
        self.review_open = false;
        true
    }
}

#[derive(Clone, Debug)]
pub struct DetailRow {
    pub member_id: String,
    pub is_missing: bool,
    pub classes: String,
    pub text: String,
    pub retry_text: String,
    pub retry_class: String,
}

fn album_to_json(album: &Album) -> Value {
    json!({
        "id": album.id,
        "name": album.name,
        "createdAt": "2026-12-16T00:00:00Z",
        "updatedAt": "2026-12-16T00:00:00Z",
        "members": album.members.iter().map(|member| json!({
            "id": member.path,
            "path": member.path,
            "name": member.name
        })).collect::<Vec<_>>()
    })
}

fn album_from_json(value: &Value) -> Option<Album> {
    let id = value.get("id")?.as_str()?.to_string();
    let name = value.get("name")?.as_str()?.to_string();
    let mut members = Vec::new();
    if let Some(list) = value.get("members").and_then(Value::as_array) {
        for item in list {
            let path = item.get("path").and_then(Value::as_str).unwrap_or("");
            let name = item.get("name").and_then(Value::as_str).unwrap_or(path);
            if !path.is_empty() {
                members.push(FileRef::new(path, name));
            }
        }
    }
    Some(Album { id, name, members })
}
