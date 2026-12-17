use super::*;

impl AlbumStore {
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
