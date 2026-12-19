//! Rust model of the approvals content editor for #3975.

use serde_json::{json, Value};

#[derive(Clone)]
pub struct Record {
    pub id: String,
    pub doc_id: String,
    pub title: String,
    pub status: String,
    pub version_hash: String,
}

pub fn default_record() -> Record {
    Record {
        id: "X".to_string(),
        doc_id: "doc-X".to_string(),
        title: "Contract X".to_string(),
        status: "in_review".to_string(),
        version_hash: "hash-X".to_string(),
    }
}

#[derive(Clone)]
pub enum DocResult {
    Content(String),
    Error(String),
}

#[derive(Clone)]
pub enum RevisionResult {
    Content(String),
    Error(String),
}

#[derive(Clone)]
pub enum ApprovalResult {
    Same,
    OtherHash(String),
}

#[derive(Clone)]
pub enum UpdateResult {
    Invalidated,
    Error(String),
}

#[derive(Clone)]
struct EditorState {
    id: String,
    base_hash: String,
    original: String,
    available: bool,
    busy: bool,
    opener: String,
    token: u64,
}

pub struct UpdateCall {
    pub id: String,
    pub body: Value,
}

pub struct ApprovalsEditModel {
    record: Record,
    creation_draft: String,
    doc_result: DocResult,
    revision_result: RevisionResult,
    approval_result: ApprovalResult,
    update_result: UpdateResult,
    defer_document: bool,
    selected_id: String,
    editor: Option<EditorState>,
    pending_load: Option<u64>,
    token: u64,
    dialog_hidden: bool,
    content_value: String,
    content_disabled: bool,
    save_disabled: bool,
    status_text: String,
    impact_text: String,
    source_text: String,
    revision_text: String,
    active_element: String,
    update_calls: Vec<UpdateCall>,
    get_approval_calls: usize,
    refreshes: usize,
    app_status_message: Option<String>,
}

impl ApprovalsEditModel {
    pub fn new(
        record: Record,
        creation_draft: &str,
        doc_result: DocResult,
        revision_result: RevisionResult,
        approval_result: ApprovalResult,
        update_result: UpdateResult,
        defer_document: bool,
    ) -> Self {
        Self {
            selected_id: record.id.clone(),
            record,
            creation_draft: creation_draft.to_string(),
            doc_result,
            revision_result,
            approval_result,
            update_result,
            defer_document,
            editor: None,
            pending_load: None,
            token: 0,
            dialog_hidden: true,
            content_value: String::new(),
            content_disabled: true,
            save_disabled: true,
            status_text: String::new(),
            impact_text: String::new(),
            source_text: String::new(),
            revision_text: String::new(),
            active_element: "editButton".to_string(),
            update_calls: Vec::new(),
            get_approval_calls: 0,
            refreshes: 0,
            app_status_message: None,
        }
    }

    pub fn dialog_hidden(&self) -> bool {
        self.dialog_hidden
    }

    pub fn content_value(&self) -> &str {
        &self.content_value
    }

    pub fn content_disabled(&self) -> bool {
        self.content_disabled
    }

    pub fn save_disabled(&self) -> bool {
        self.save_disabled
    }

    pub fn status_text(&self) -> &str {
        &self.status_text
    }

    pub fn impact_text(&self) -> &str {
        &self.impact_text
    }

    pub fn source_text(&self) -> &str {
        &self.source_text
    }

    pub fn revision_text(&self) -> &str {
        &self.revision_text
    }

    pub fn creation_draft(&self) -> &str {
        &self.creation_draft
    }

    pub fn editor_state_id(&self) -> Option<&str> {
        self.editor.as_ref().map(|editor| editor.id.as_str())
    }

    pub fn editor_state_base_hash(&self) -> Option<&str> {
        self.editor
            .as_ref()
            .map(|editor| editor.base_hash.as_str())
    }

    pub fn update_calls(&self) -> &[UpdateCall] {
        &self.update_calls
    }

    pub fn get_approval_calls(&self) -> usize {
        self.get_approval_calls
    }

    pub fn refreshes(&self) -> usize {
        self.refreshes
    }

    pub fn app_status_message(&self) -> Option<&str> {
        self.app_status_message.as_deref()
    }

    pub fn active_element(&self) -> &str {
        &self.active_element
    }

    pub fn set_content(&mut self, value: &str) {
        self.content_value = value.to_string();
    }

    pub fn set_selected_id(&mut self, id: &str) {
        self.selected_id = id.to_string();
    }

    fn short_hash(hash: &str) -> String {
        if hash.is_empty() {
            "—".to_string()
        } else {
            hash.chars().take(12).collect()
        }
    }

    fn set_busy(&mut self, busy: bool) {
        let available = match &self.editor {
            Some(editor) => editor.available,
            None => false,
        };
        self.save_disabled = busy || !available;
        self.content_disabled = busy || !available;
    }

    fn obsolete(&self, load_token: u64) -> bool {
        match &self.editor {
            Some(editor) => editor.token != load_token,
            None => true,
        }
    }

    fn apply(&mut self, content: &str, source_hint: &str, load_token: u64) {
        if self.obsolete(load_token) {
            return;
        }
        let mismatch = match &self.editor {
            Some(editor) => editor.id != self.selected_id,
            None => false,
        };
        if mismatch {
            self.close();
            return;
        }
        if let Some(editor) = &mut self.editor {
            editor.original = content.to_string();
            editor.available = true;
            editor.busy = false;
        }
        self.content_value = content.to_string();
        self.content_disabled = false;
        self.source_text = source_hint.to_string();
        self.status_text.clear();
        self.set_busy(false);
        self.active_element = "apprEditContent".to_string();
    }

    fn unavailable(&mut self, load_token: u64) {
        if self.obsolete(load_token) {
            return;
        }
        let mismatch = match &self.editor {
            Some(editor) => editor.id != self.selected_id,
            None => false,
        };
        if mismatch {
            self.close();
            return;
        }
        if let Some(editor) = &mut self.editor {
            editor.available = false;
            editor.busy = false;
        }
        self.content_value.clear();
        self.content_disabled = true;
        self.source_text.clear();
        self.status_text =
            "Editing is unavailable: no editable document content could be loaded for this request."
                .to_string();
        self.set_busy(false);
        self.active_element = "apprEditCancel".to_string();
    }

    fn load(&mut self, load_token: u64) {
        match self.doc_result.clone() {
            DocResult::Content(content) => self.apply(&content, "", load_token),
            DocResult::Error(_) => match self.revision_result.clone() {
                RevisionResult::Content(content) => self.apply(
                    &content,
                    "Showing the revision captured with this approval; the live document could not be read.",
                    load_token,
                ),
                RevisionResult::Error(_) => self.unavailable(load_token),
            },
        }
    }

    fn close(&mut self) {
        let opener = match self.editor.take() {
            Some(editor) => editor.opener,
            None => String::new(),
        };
        self.dialog_hidden = true;
        self.content_value.clear();
        self.content_disabled = true;
        self.save_disabled = true;
        self.source_text.clear();
        self.status_text.clear();
        if !opener.is_empty() {
            self.active_element = opener;
        }
    }

    pub fn open(&mut self) {
        if self.record.status == "published" || self.record.status == "invalidated" {
            return;
        }
        self.token += 1;
        let token = self.token;
        let base_hash = self.record.version_hash.clone();
        self.editor = Some(EditorState {
            id: self.record.id.clone(),
            base_hash: base_hash.clone(),
            original: String::new(),
            available: false,
            busy: false,
            opener: "editButton".to_string(),
            token,
        });
        self.revision_text = format!("Editing revision {}", Self::short_hash(&base_hash));
        self.impact_text = if self.record.status == "draft" {
            "Saving updates this draft's bound revision. The route is unchanged.".to_string()
        } else {
            "Saving invalidates this approval: the current review and signatures no longer apply. The route must be rebuilt before anyone decides again.".to_string()
        };
        self.content_value.clear();
        self.content_disabled = true;
        self.source_text.clear();
        self.status_text = "Loading the document content…".to_string();
        self.set_busy(false);
        self.dialog_hidden = false;
        if self.defer_document {
            self.pending_load = Some(token);
            return;
        }
        self.load(token);
    }

    pub fn complete_deferred_load(&mut self) {
        let Some(token) = self.pending_load.take() else {
            return;
        };
        match self.doc_result.clone() {
            DocResult::Content(content) => self.apply(&content, "", token),
            DocResult::Error(_) => self.load(token),
        }
    }

    pub fn cancel_click(&mut self) {
        let busy = match &self.editor {
            Some(editor) => editor.busy,
            None => false,
        };
        if busy {
            return;
        }
        self.close();
    }

    pub fn save_click(&mut self) {
        let Some(editor_snapshot) = self.editor.clone() else {
            return;
        };
        if editor_snapshot.busy || !editor_snapshot.available {
            return;
        }
        let text = self.content_value.clone();
        if text.trim().is_empty() {
            self.status_text = "Content cannot be empty.".to_string();
            self.active_element = "apprEditContent".to_string();
            return;
        }
        if text == editor_snapshot.original {
            self.status_text = "No changes to save.".to_string();
            self.active_element = "apprEditContent".to_string();
            return;
        }
        let id = editor_snapshot.id.clone();
        let base = editor_snapshot.base_hash.clone();
        let save_token = editor_snapshot.token;
        if let Some(editor) = &mut self.editor {
            editor.busy = true;
        }
        self.set_busy(true);
        self.status_text = "Saving content…".to_string();
        self.get_approval_calls += 1;
        let fresh_hash_matches = match &self.approval_result {
            ApprovalResult::Same => true,
            ApprovalResult::OtherHash(hash) => hash == &base,
        };
        if !fresh_hash_matches || self.selected_id != id {
            if let Some(editor) = &mut self.editor {
                editor.busy = false;
            }
            self.set_busy(false);
            self.status_text = "The approval changed while you were editing. Your text is preserved; cancel and reopen the editor before saving.".to_string();
            return;
        }
        if self.obsolete(save_token) {
            return;
        }
        self.update_calls.push(UpdateCall {
            id,
            body: json!({ "content": text }),
        });
        match self.update_result.clone() {
            UpdateResult::Invalidated => {
                self.close();
                self.app_status_message =
                    Some("Content changed — approval invalidated.".to_string());
                self.refreshes += 1;
            }
            UpdateResult::Error(message) => {
                if self.obsolete(save_token) {
                    return;
                }
                if let Some(editor) = &mut self.editor {
                    editor.busy = false;
                }
                self.set_busy(false);
                self.status_text = format!(
                    "The content was not saved: {message}. Your edit is preserved."
                );
                self.content_value = text;
                self.active_element = "apprEditContent".to_string();
            }
        }
    }
}
