pub const DOC_ID: &str = "doc-4122";
pub const OLD_TITLE: &str = "Untitled Document";
pub const NEW_TITLE: &str = "qa duo 641";

#[derive(Clone, Debug)]
pub struct FetchRecord {
    pub url: String,
    pub title: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ShareRecord {
    pub resource_id: String,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct RowRecord {
    pub data_doc_id: String,
    pub text: String,
}

#[derive(Clone, Debug)]
struct PendingSave {
    doc_id: String,
    title: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DocsTitleModel {
    pub title_value: String,
    pub view_id: String,
    pub view_title: String,
    pub heading: String,
    pub article_doc_id: String,
    pub article_title: String,
    pub article_html: String,
    pub rows: Vec<RowRecord>,
    pub fetches: Vec<FetchRecord>,
    pub share: Option<ShareRecord>,
    pending: Option<PendingSave>,
}

impl DocsTitleModel {
    pub fn boot() -> Self {
        Self {
            title_value: OLD_TITLE.to_string(),
            view_id: DOC_ID.to_string(),
            view_title: OLD_TITLE.to_string(),
            heading: OLD_TITLE.to_string(),
            article_doc_id: DOC_ID.to_string(),
            article_title: OLD_TITLE.to_string(),
            article_html: "<p>Body</p>".to_string(),
            rows: vec![RowRecord {
                data_doc_id: DOC_ID.to_string(),
                text: OLD_TITLE.to_string(),
            }],
            fetches: Vec::new(),
            share: None,
            pending: None,
        }
    }

    pub fn set_title(&mut self, title: &str) {
        self.title_value = title.to_string();
    }

    pub fn schedule_save(&mut self, doc_id: &str, content: &str, title: Option<&str>) {
        self.article_html = content.to_string();
        self.pending = Some(PendingSave {
            doc_id: doc_id.to_string(),
            title: title.map(str::to_string),
        });
    }

    fn active(&self, doc_id: &str) -> bool {
        self.article_doc_id == doc_id
    }

    fn apply_title(&mut self, title: &str, doc_id: &str) {
        let name = title.trim();
        if name.is_empty() {
            return;
        }
        if !doc_id.is_empty() && !self.view_id.is_empty() && self.view_id != doc_id {
            return;
        }
        self.title_value = name.to_string();
        self.view_title = name.to_string();
        self.heading = name.to_string();
        self.article_title = name.to_string();
        let view_id = self.view_id.clone();
        for row in &mut self.rows {
            if row.data_doc_id == doc_id || row.data_doc_id == view_id {
                row.text = name.to_string();
            }
        }
    }

    pub fn flush_success(&mut self, doc_id: &str) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if pending.doc_id != doc_id {
            return;
        }
        let url = if pending.title.is_some() {
            "/api/docs/save"
        } else {
            "/api/docs/autosave"
        };
        self.fetches.push(FetchRecord {
            url: url.to_string(),
            title: pending.title.clone(),
        });
        if let Some(title) = pending.title {
            if self.active(doc_id) {
                self.apply_title(&title, doc_id);
            }
        }
    }

    pub fn flush_failure(&mut self, doc_id: &str) {
        if let Some(pending) = self.pending.take() {
            if pending.doc_id == doc_id {
                let url = if pending.title.is_some() {
                    "/api/docs/save"
                } else {
                    "/api/docs/autosave"
                };
                self.fetches.push(FetchRecord {
                    url: url.to_string(),
                    title: pending.title,
                });
            } else {
                self.pending = Some(pending);
            }
        }
    }

    pub fn current_title(&self) -> String {
        let saved = self.view_title.trim();
        if !saved.is_empty() {
            return saved.to_string();
        }
        let typed = self.title_value.trim();
        if !typed.is_empty() {
            return typed.to_string();
        }
        "Document".to_string()
    }

    pub fn open_share(&mut self) {
        let title = format!("Share {}", self.current_title());
        self.share = Some(ShareRecord {
            resource_id: self.view_id.clone(),
            title,
        });
    }

    pub fn switch_document(&mut self, id: &str, title: &str) {
        self.view_id = id.to_string();
        self.view_title = title.to_string();
        self.heading = title.to_string();
        self.article_doc_id = id.to_string();
        self.article_title = title.to_string();
    }
}
