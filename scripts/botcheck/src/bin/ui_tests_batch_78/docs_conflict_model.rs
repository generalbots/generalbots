pub const DOC_ID: &str = "doc-4127";
pub const CONFLICT_TEXT: &str = "Another editor saved first — your draft is still kept";
pub const SAVED_TEXT: &str = "All changes saved";

#[derive(Clone, Debug)]
struct Conflict {
    kind: String,
    resolved: bool,
    resolution: String,
}

#[derive(Clone, Debug, Default)]
pub struct GuardState {
    pub base_version: Option<i64>,
    pub base_content: String,
    conflicts: Vec<Conflict>,
    pub last_merged: bool,
}

impl GuardState {
    pub fn pending(&self) -> usize {
        self.conflicts.iter().filter(|item| !item.resolved).count()
    }

    pub fn status(&self) -> String {
        if self.pending() > 0 {
            return "Conflict — both versions kept; review the document".to_string();
        }
        if self.last_merged {
            return "Merged changes from another editor".to_string();
        }
        String::new()
    }

    fn record_overwritten(&mut self) {
        self.conflicts.push(Conflict {
            kind: "overwritten".to_string(),
            resolved: false,
            resolution: String::new(),
        });
        self.last_merged = false;
    }

    fn settle(&mut self) -> usize {
        let mut settled = 0usize;
        for conflict in &mut self.conflicts {
            if conflict.resolved {
                continue;
            }
            if conflict.kind != "overwritten" {
                continue;
            }
            conflict.resolved = true;
            conflict.resolution = "local".to_string();
            settled += 1;
        }
        if settled > 0 {
            self.last_merged = false;
        }
        settled
    }
}

#[derive(Clone, Debug)]
pub struct SaveBody {
    pub id: String,
    pub content: String,
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct FetchRecord {
    pub url: String,
    pub body: SaveBody,
}

#[derive(Clone, Debug)]
struct PendingSave {
    content: String,
    expected_version: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct DocsSaveModel {
    pub guard: GuardState,
    pub article_server_version: i64,
    pub article_server_base: bool,
    pub article_html: String,
    pub status_text: String,
    pub status_color: String,
    pub status_has_conflict: bool,
    pub receipt_hidden: bool,
    pub receipt_lines: Vec<String>,
    pub drafts: Vec<(String, String)>,
    pub fetches: Vec<FetchRecord>,
    pub styles_injected: bool,
    pending: Option<PendingSave>,
}

impl DocsSaveModel {
    pub fn boot() -> Self {
        Self {
            guard: GuardState::default(),
            article_server_version: 1,
            article_server_base: true,
            article_html: "<p>owner base</p>".to_string(),
            status_text: "Saving...".to_string(),
            status_color: "ok".to_string(),
            status_has_conflict: false,
            receipt_hidden: true,
            receipt_lines: Vec::new(),
            drafts: Vec::new(),
            fetches: Vec::new(),
            styles_injected: false,
            pending: None,
        }
    }

    pub fn inject_editor_styles(&mut self) {
        self.styles_injected = true;
    }

    pub fn receipt_text(&self) -> String {
        self.receipt_lines.join("\n")
    }

    pub fn bar_text(&self) -> String {
        self.status_text.clone()
    }

    fn clear_receipt(&mut self) {
        self.receipt_lines.clear();
        self.receipt_hidden = true;
    }

    fn expected_version(&self) -> Option<i64> {
        match self.guard.base_version {
            Some(version) => Some(version),
            None => {
                if self.article_server_base {
                    Some(self.article_server_version)
                } else {
                    None
                }
            }
        }
    }

    pub fn schedule_save(&mut self, content: &str) {
        let expected = self.expected_version();
        self.pending = Some(PendingSave {
            content: content.to_string(),
            expected_version: expected,
        });
        self.article_html = content.to_string();
        self.status_text = "Saving...".to_string();
        self.status_color = "ok".to_string();
        self.status_has_conflict = false;
        self.clear_receipt();
    }

    pub fn flush_with_saved(&mut self, previous_version: i64, new_version: i64) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.fetches.push(FetchRecord {
            url: "/api/docs/save".to_string(),
            body: SaveBody {
                id: DOC_ID.to_string(),
                content: pending.content.clone(),
                expected_version: pending.expected_version,
            },
        });
        let mismatch = match pending.expected_version {
            Some(expected) => expected != previous_version,
            None => false,
        };
        if mismatch {
            self.guard.record_overwritten();
        }
        self.guard.base_version = Some(new_version);
        self.guard.base_content = pending.content.clone();
        self.article_server_version = new_version;
        self.article_server_base = true;

        if mismatch {
            let key = format!("docs:{DOC_ID}");
            self.drafts.push((key, pending.content));
            self.status_text = CONFLICT_TEXT.to_string();
            self.status_color = "err".to_string();
            self.status_has_conflict = true;
            self.clear_receipt();
            return;
        }

        self.drafts
            .push(("clear".to_string(), format!("docs:{DOC_ID}")));
        self.receipt_hidden = false;
        self.receipt_lines = vec![
            "Saved".to_string(),
            "Written in place: /docs/report.docx".to_string(),
        ];
        self.guard.settle();
        let merge_status = self.guard.status();
        if merge_status.is_empty() {
            self.status_text = SAVED_TEXT.to_string();
            self.status_color = "ok".to_string();
        } else {
            self.status_text = merge_status;
            self.status_color = "err".to_string();
        }
        self.status_has_conflict = false;
    }
}
