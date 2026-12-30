use crate::Document;

/// Per-document undo/redo snapshot stacks (session-lifetime, capped).
///
/// The stacks are process-local by contract: a cold process starts empty and
/// reports 204 ("nothing to walk") until it loads or saves the document. The
/// `head_version` remembers the latest persisted revision the process knows
/// about, so a cursor move (undo/redo/restore) never weakens the optimistic
/// concurrency check against the stored sidecar.
#[derive(Default)]
pub struct DocHistory {
    current: Option<Document>,
    undo: std::collections::VecDeque<Document>,
    redo: std::collections::VecDeque<Document>,
    head_version: u64,
}

const DOC_HISTORY_CAP: usize = 20;

impl DocHistory {
    /// Called after a successful save/load: archives the previous version.
    pub fn capture(&mut self, doc: Document) {
        if doc.version > self.head_version {
            self.head_version = doc.version;
        }
        let unchanged = self
            .current
            .as_ref()
            .map(|c| c.id == doc.id && c.title == doc.title && c.content == doc.content)
            .unwrap_or(false);
        if unchanged {
            self.current = Some(doc);
            return;
        }
        if let Some(previous) = self.current.take() {
            if self.undo.len() == DOC_HISTORY_CAP {
                self.undo.pop_front();
            }
            self.undo.push_back(previous);
            self.redo.clear();
        }
        self.current = Some(doc);
    }
    pub fn undo(&mut self) -> Option<Document> {
        let previous = self.undo.pop_back()?;
        let restored = self.current.replace(previous.clone());
        if let Some(current) = restored {
            if self.redo.len() == DOC_HISTORY_CAP {
                self.redo.pop_front();
            }
            self.redo.push_back(current);
        }
        self.current.clone()
    }
    pub fn redo(&mut self) -> Option<Document> {
        let next = self.redo.pop_back()?;
        let restored = self.current.replace(next.clone());
        if let Some(current) = restored {
            if self.undo.len() == DOC_HISTORY_CAP {
                self.undo.pop_front();
            }
            self.undo.push_back(current);
        }
        self.current.clone()
    }
    /// Current snapshot without moving the stacks (used by a bare `restore`).
    pub fn current(&self) -> Option<Document> {
        self.current.clone()
    }
    /// Latest persisted revision observed by this process.
    pub fn head_version(&self) -> u64 {
        self.head_version
    }
    /// Move the cursor to the snapshot recorded at `version`, walking the
    /// stacks in the cheapest direction. Returns the restored snapshot.
    pub fn restore_version(&mut self, version: u64) -> Option<Document> {
        if self.current.as_ref().is_some_and(|doc| doc.version == version) {
            return self.current.clone();
        }
        if self.undo.iter().any(|doc| doc.version == version) {
            while self.current.as_ref().is_some_and(|doc| doc.version != version) {
                if self.undo().is_none() {
                    break;
                }
            }
            return self
                .current
                .as_ref()
                .filter(|doc| doc.version == version)
                .cloned();
        }
        if self.redo.iter().any(|doc| doc.version == version) {
            while self.current.as_ref().is_some_and(|doc| doc.version != version) {
                if self.redo().is_none() {
                    break;
                }
            }
            return self
                .current
                .as_ref()
                .filter(|doc| doc.version == version)
                .cloned();
        }
        None
    }
}
